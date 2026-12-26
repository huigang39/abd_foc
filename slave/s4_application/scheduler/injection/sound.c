#include "sound.h"
#include "drive.h"
#include "platform.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static float midi_pitch_to_hz(uint8_t pitch) {
    static const float base_hz[12] = {16.3515978f,
                                      17.3239144f,
                                      18.3540480f,
                                      19.4454365f,
                                      20.6017223f,
                                      21.8267645f,
                                      23.1246514f,
                                      24.4997147f,
                                      25.9565436f,
                                      27.5000000f,
                                      29.1352351f,
                                      30.8677063f};
    if (pitch < 12u)
        pitch = 12u;
    if (pitch > 118u)
        pitch = 118u;
    const unsigned semitone = pitch % 12u;
    const unsigned octave = (pitch / 12u) - 1u;
    const float hz = base_hz[semitone] * (float)(1u << octave);
    return fmaxf(20.0f, fminf(7900.0f, hz));
}

static void startup_sound_cancel(DriveState *state, bool reset_frame) {
    state->startup_sound.pending = false;
    state->startup_sound.active = false;
    state->startup_sound.capturing_offset = false;
    state->startup_sound.started = false;
    state->startup_sound.settled = false;
    state->startup_sound.done = true;
    for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
        state->startup_sound.voice_slots[s] = -1;
        state->startup_sound.voice_note_ids[s] = 0;
    }
    if (reset_frame) {
        const uint32_t sequence = state->sound.sequence + 1u;
        state->sound = (SoundFrame){.sequence = sequence};
        state->sound_synthesis = (SoundSynthesis){0};
    }
}

static bool startup_sound_step(DriveState *state, uint32_t now_us) {
    StartupSoundState *startup = &state->startup_sound;
    const DriveCommand *command = &state->command;
    const bool host_wants_control =
        command->valid &&
        (command->enable || command->calibrate || command->zero_torque || command->reset_fault);
    if (!startup->pending || startup->done) {
        startup->active = false;
        startup->capturing_offset = false;
        return false;
    }
    if (host_wants_control) {
        startup_sound_cancel(state, false);
        return false;
    }
    const uint32_t blocking =
        (state->faults | state->policy_faults) & ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
    if (blocking || state->calibrating || state->torque.zero.active || state->reset_pending ||
        !startup->data.stored || startup->data.note_count == 0u ||
        startup->data.duration_ms == 0u) {
        startup_sound_cancel(state, true);
        return true;
    }
    if (!state->sample.output.offset_ready) {
        startup->capturing_offset = true;
        startup->active = false;
        startup->settled = false;
        if (!startup->wait_start_us)
            startup->wait_start_us = now_us ? now_us : 1u;
        else if ((uint32_t)(now_us - startup->wait_start_us) > 2500000u)
            startup_sound_cancel(state, true);
        return true;
    }
    if (!startup->settled) {
        if (startup->capturing_offset || !startup->wait_start_us) {
            startup->capturing_offset = false;
            startup->wait_start_us = now_us ? now_us : 1u;
            return true;
        }
        if ((uint32_t)(now_us - startup->wait_start_us) < 80000u)
            return true;
        startup->settled = true;
        startup->started = false;
        startup->elapsed_us = 0;
        startup->release_elapsed_us = 0;
        for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
            startup->voice_slots[s] = -1;
            startup->voice_note_ids[s] = 0;
        }
    }

    const uint32_t task_period_us = state->config.task_period_us[TASK_SOUND];
    uint32_t dt_us = startup->started ? (uint32_t)(now_us - startup->last_step_us) : task_period_us;
    if (dt_us > 50000u)
        dt_us = 50000u;
    startup->last_step_us = now_us;
    startup->started = true;
    startup->active = true;
    startup->capturing_offset = false;
    startup->elapsed_us += dt_us;

    const StartupSoundData *data = &startup->data;
    const float current_limit_a = state->config.current.current_limit_a;
    const float max_startup_a = current_limit_a * 0.5f;
    if (!isfinite(max_startup_a) || max_startup_a <= 0.0f) {
        startup->pending = false;
        startup->active = false;
        startup->done = true;
        return false;
    }
    const float peak_a = fminf(max_startup_a, fmaxf(0.05f, (float)data->amplitude_ma * 1e-3f));
    SoundReference ref = {
        .polyphonic = true,
        .injection = data->harmonics ? 2u : 0u,
        .attack_s = (float)(data->attack_ms < 2u ? 2u : data->attack_ms) * 1e-3f,
        .decay_s = (float)(data->decay_ms < 2u ? 2u : data->decay_ms) * 1e-3f,
        .sustain = (float)data->sustain_u8 * (1.0f / 255.0f),
        .release_s = (float)(data->release_ms < 4u ? 4u : data->release_ms) * 1e-3f,
        .peak_a = peak_a,
    };

    const uint32_t cursor_ms = startup->elapsed_us / 1000u;
    if (cursor_ms < data->duration_ms) {
        int16_t picked[SOUND_VOICE_COUNT];
        uint8_t picked_roles[SOUND_VOICE_COUNT];
        unsigned picked_count = 0;

        int16_t candidates[STARTUP_SOUND_MAX_NOTES];
        unsigned cand_count = 0;
        for (unsigned i = 0; i < data->note_count; ++i) {
            const StartupSoundNote *n = &data->notes[i];
            if (n->start_ms > cursor_ms)
                break;
            if (cursor_ms < (uint32_t)n->start_ms + (uint32_t)n->duration_ms)
                candidates[cand_count++] = (int16_t)i;
        }
        for (unsigned i = 1; i < cand_count; ++i) {
            const int16_t key = candidates[i];
            const StartupSoundNote *kn = &data->notes[key];
            unsigned j = i;
            while (j > 0) {
                const StartupSoundNote *pn = &data->notes[candidates[j - 1u]];
                if (pn->pitch > kn->pitch ||
                    (pn->pitch == kn->pitch && pn->start_ms >= kn->start_ms))
                    break;
                candidates[j] = candidates[j - 1u];
                --j;
            }
            candidates[j] = key;
        }
        if (cand_count <= SOUND_VOICE_COUNT) {
            for (unsigned i = 0; i < cand_count; ++i) {
                picked[picked_count] = candidates[i];
                picked_roles[picked_count] = SOUND_ROLE_HARMONY;
                ++picked_count;
            }
        } else {
            picked[0] = candidates[0];
            picked_roles[0] = SOUND_ROLE_MELODY;
            picked[1] = candidates[cand_count - 1u];
            picked_roles[1] = SOUND_ROLE_BASS;
            picked_count = 2;
            bool used[STARTUP_SOUND_MAX_NOTES] = {false};
            used[0] = true;
            used[cand_count - 1u] = true;
            while (picked_count < SOUND_VOICE_COUNT) {
                unsigned best = 0;
                int best_vel = -1;
                for (unsigned i = 1; i + 1u < cand_count; ++i) {
                    if (used[i])
                        continue;
                    const int v = (int)data->notes[candidates[i]].velocity;
                    if (v > best_vel) {
                        best_vel = v;
                        best = i;
                    }
                }
                if (best_vel < 0)
                    break;
                used[best] = true;
                picked[picked_count] = candidates[best];
                picked_roles[picked_count] = SOUND_ROLE_HARMONY;
                ++picked_count;
            }
        }
        if (picked_count > 0)
            picked_roles[0] = SOUND_ROLE_MELODY;
        if (picked_count >= 2 && cand_count <= SOUND_VOICE_COUNT) {
            const uint8_t top_p = data->notes[picked[0]].pitch;
            const uint8_t low_p = data->notes[picked[picked_count - 1u]].pitch;
            if (low_p < 60u || (top_p >= low_p && (unsigned)(top_p - low_p) >= 7u))
                picked_roles[picked_count - 1u] = SOUND_ROLE_BASS;
        }

        for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
            const int16_t cur = startup->voice_slots[s];
            if (cur < 0)
                continue;
            bool still_active = false;
            for (unsigned k = 0; k < picked_count; ++k) {
                if (picked[k] == cur) {
                    still_active = true;
                    break;
                }
            }
            if (!still_active) {
                startup->voice_slots[s] = -1;
                startup->voice_note_ids[s] = 0;
            }
        }
        for (unsigned k = 0; k < picked_count; ++k) {
            const int16_t idx = picked[k];
            bool assigned = false;
            for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
                if (startup->voice_slots[s] == idx) {
                    assigned = true;
                    break;
                }
            }
            if (assigned)
                continue;
            for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
                if (startup->voice_slots[s] < 0) {
                    startup->voice_slots[s] = idx;
                    startup->next_note_id = (startup->next_note_id % 1000000u) + 1u;
                    startup->voice_note_ids[s] = startup->next_note_id;
                    break;
                }
            }
        }

        float weights[SOUND_VOICE_COUNT] = {0};
        uint8_t slot_roles[SOUND_VOICE_COUNT] = {0};
        float sum_sq = 0.0f;
        for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
            const int16_t idx = startup->voice_slots[s];
            if (idx < 0)
                continue;
            uint8_t role = SOUND_ROLE_HARMONY;
            for (unsigned k = 0; k < picked_count; ++k) {
                if (picked[k] == idx) {
                    role = picked_roles[k];
                    break;
                }
            }
            slot_roles[s] = role;
            const float role_w = role == SOUND_ROLE_MELODY ? 1.18f
                                 : role == SOUND_ROLE_BASS ? 1.02f
                                                           : 0.82f;
            const uint8_t vel = data->notes[idx].velocity < 20u ? 20u : data->notes[idx].velocity;
            const float w = role_w * sqrtf((float)vel * (1.0f / 127.0f));
            weights[s] = w;
            sum_sq += w * w;
        }
        const float rms_norm = fmaxf(1.0f, sqrtf(sum_sq));
        for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
            const int16_t idx = startup->voice_slots[s];
            if (idx < 0)
                continue;
            const StartupSoundNote *n = &data->notes[idx];
            ref.voices[s] = (SoundVoiceReference){
                .frequency_hz = midi_pitch_to_hz(n->pitch),
                .amplitude_a = peak_a * (weights[s] / rms_norm),
                .received_us = now_us,
                .duration_us = 100000u,
                .note_id = startup->voice_note_ids[s],
                .role = slot_roles[s],
            };
        }
        sound_prepare(&state->sound_synthesis,
                      &state->sound,
                      &ref,
                      now_us,
                      task_period_us,
                      state->config.sample_period_us * state->config.current_divider,
                      current_limit_a);
    } else {
        for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s) {
            startup->voice_slots[s] = -1;
            startup->voice_note_ids[s] = 0;
        }
        startup->release_elapsed_us += dt_us;
        const uint32_t tail_us = ((uint32_t)data->release_ms + 40u) * 1000u;
        if (startup->release_elapsed_us >= tail_us) {
            startup_sound_cancel(state, true);
        } else {
            sound_prepare(&state->sound_synthesis,
                          &state->sound,
                          &ref,
                          now_us,
                          task_period_us,
                          state->config.sample_period_us * state->config.current_divider,
                          current_limit_a);
        }
    }
    return true;
}

void sound_step(DriveState *state, uint32_t now_us) {
    if (state->sound_pcm_addr == 0u) {
        sound_pcm_stream_init();
        state->sound_pcm_addr = (uint32_t)(uintptr_t)&sound_pcm_stream;
    }
    state->sound_pcm_active = (sound_pcm_stream.magic == SOUND_PCM_MAGIC &&
                               (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u);
    if (startup_sound_step(state, now_us))
        return;
    const DriveCommand *command = &state->command;
    const uint32_t blocking = (state->faults | state->policy_faults) &
                              ~(command->sensorless ? (uint32_t)FAULT_ELECTRICAL_OFFSET : 0u);
    if (!command->valid || !command->enable || command->calibrate || command->cancel_zero ||
        state->calibrating || state->torque.zero.active || blocking ||
        control_mode_is_open_loop(command->mode) || command->mode == CONTROL_MODE_HM ||
        (!state->aligned && !command->sensorless) || !state->sample.output.offset_ready) {
        const uint32_t sequence = state->sound.sequence + 1u;
        state->sound = (SoundFrame){.sequence = sequence};
        state->sound_synthesis = (SoundSynthesis){0};
        const uint32_t irq = platform_irq_save();
        if (sound_pcm_stream.magic == SOUND_PCM_MAGIC &&
            (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u) {
            sound_pcm_stream.flags &= ~(uint32_t)SOUND_PCM_FLAG_ACTIVE;
            sound_pcm_stream.read_pos = sound_pcm_stream.write_pos;
            atomic_thread_fence(memory_order_release);
        }
        platform_irq_restore(irq);
        state->sound_pcm_active = false;
        return;
    }
    sound_prepare(&state->sound_synthesis,
                  &state->sound,
                  &command->sound,
                  now_us,
                  state->config.task_period_us[TASK_SOUND],
                  state->config.sample_period_us * state->config.current_divider,
                  state->config.current.current_limit_a);
}
