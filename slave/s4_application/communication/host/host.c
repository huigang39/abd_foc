#include "cia402.h"
#include "host.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static bool mode_supported(int8_t code, const DriveConfig *drive_config) {
    ControlMode mode;
    if (!control_mode_decode(code, &mode) ||
        !(drive_config->supported_modes & CONTROL_MODE_BIT(mode)))
        return false;
#include "composition/host_mode_validation.inc"
    return mode != CONTROL_MODE_PD || drive_config->pd_enabled;
}

static bool sensorless_active(const DriveConfig *drive_config, int8_t mode) {
    if (drive_config->angle_source != ANGLE_SENSORLESS || !drive_config->sensorless.source ||
        !(drive_config->fault_enabled_mask & FAULT_SENSORLESS_CONTROL))
        return false;
    if (mode == -124 || mode == 6)
        return false;
    return true;
}

static bool sensorless_hfi_calibration(const DriveConfig *drive_config) {
    return drive_config->angle_source == ANGLE_SENSORLESS &&
           drive_config->sensorless.source != 0u && drive_config->sensorless.startup == 1u &&
           (drive_config->fault_enabled_mask & FAULT_SENSORLESS_CONTROL) != 0u;
}

static uint32_t blocking_faults(int8_t code, uint32_t faults, bool sensorless) {
    ControlMode mode;
    if (control_mode_decode(code, &mode) &&
        (sensorless || control_mode_is_open_loop(mode) || mode == CONTROL_MODE_HM))
        faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
    return faults;
}

void host_init(HostState *host_state, volatile HostMailbox *mailbox) {
    memset(host_state, 0, sizeof(*host_state));
    host_fast_torque_init(&host_state->fast_torque);
    const HostMailbox empty = {0};
    *mailbox = empty;
    host_state->statusword = 0x40u;
    host_state->mode = 10;
    mailbox->version = HOST_MAILBOX_VERSION;
    mailbox->size = sizeof(*mailbox);
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->magic = 0x4a4c4e4bu;
}

bool host_stage_pdo_tuning(HostState *state,
                           uint32_t mask,
                           const float values[HOST_TUNING_SLOT_COUNT]) {
    if (!state || !values || !mask || (mask & ~HOST_TUNING_MASK_ALL) != 0u)
        return false;
    for (unsigned i = 0u; i < HOST_TUNING_SLOT_COUNT; ++i) {
        if ((mask & host_tuning_slot_bit(i)) != 0u && !isfinite(values[i]))
            return false;
    }
    for (unsigned i = 0u; i < HOST_TUNING_SLOT_COUNT; ++i) {
        const uint32_t bit = host_tuning_slot_bit(i);
        if ((mask & bit) != 0u) {
            state->pdo_tuning_values[i] = values[i];
            state->pdo_tuning_mask |= bit;
        }
    }
    return true;
}

static void accept(HostState *host_state,
                   volatile HostMailbox *mailbox,
                   uint32_t now,
                   const DriveConfig *drive_config,
                   const DriveOutput *previous) {
    const uint32_t commit = mailbox->commit;
    if (!host_commit_newer(commit, host_state->last_commit))
        return;
    atomic_thread_fence(memory_order_acquire);
    const uint32_t session = mailbox->session, lease = mailbox->lease_us,
                   request = mailbox->request;
    const uint16_t word = mailbox->controlword;
    const int8_t mode = mailbox->mode;
    const uint8_t raw_flags = mailbox->flags;
    const bool thermal = raw_flags >= 0x90u && raw_flags <= 0x93u;
    const uint8_t flags = thermal ? 128u : raw_flags;
    const bool review_commit = flags == 130u;
    const bool review_discard = flags == 131u;
    const bool review_hold = flags == 132u;
    const bool review_action = review_commit || review_discard || review_hold;
    const bool nonlinear = (flags & 8u) != 0;
    const bool friction = flags == 128u;
    const bool harmonic_reducer_torque_ripple = flags == 129u;
    const bool pd_override = !review_action && (flags & 4u) != 0u;
    const bool tuning_write = !review_action && (word & HOST_CONTROLWORD_TUNING_WRITE) != 0u;
    const uint8_t calibration_kind = harmonic_reducer_torque_ripple ? 5u
                                     : friction                     ? 4u
                                     : !nonlinear                   ? 0u
                                     : (flags & 16u)                ? 3u
                                     : (flags & 128u)               ? 2u
                                                                    : 1u;
    const bool sensorless_cal = friction && sensorless_hfi_calibration(drive_config);
    const bool sensorless = sensorless_active(drive_config, mode) || sensorless_cal;
    const uint32_t faults = blocking_faults(mode, previous->faults, sensorless);
    const uint32_t checksum = mailbox->reserved, sequence = mailbox->sequence;
    uint32_t raw_values[15];
    const volatile uint32_t *src_values = (const volatile uint32_t *)mailbox->values;
    for (unsigned i = 0; i < 15; ++i)
        raw_values[i] = src_values[i];
    float values[15];
    memcpy(values, raw_values, sizeof(values));
    atomic_thread_fence(memory_order_seq_cst);
    if (commit != mailbox->commit)
        return;
    HostMailbox snapshot = {.commit = commit,
                            .session = session,
                            .lease_us = lease,
                            .request = request,
                            .controlword = word,
                            .mode = mode,
                            .flags = raw_flags,
                            .sequence = sequence};
    memcpy(snapshot.values, raw_values, sizeof(snapshot.values));
    if (checksum != host_request_checksum(&snapshot))
        return;
    host_state->last_commit = commit;
    host_state->accepted_session = session;
    if (request == 0u && (host_state->owner == 0u || session == host_state->owner)) {
        host_state->owner = 0u;
        host_state->id_a = 0.0f;
        host_state->enable_requested = false;
        host_state->calibration_requested = false;
        host_state->calibration_hold = false;
        host_state->calibration_commit_pending = false;
        host_state->calibration_discard_pending = false;
        host_state->pdo_tuning_mask = 0u;
        host_state->statusword = faults ? 8u : 0x40u;
        host_state->feedback_status = 0;
        host_state->feedback_source = 0;
#include "composition/host_sound_pcm_stop.inc"
        return;
    }
    bool valid =
        session != 0u && request == 1u && lease >= 20000u && lease <= 1000000u &&
        mode_supported(mode, drive_config) &&
        (nonlinear ? drive_config->encoder_calibration_enabled && !(flags & 103u) &&
                         (flags & 144u) != 144u
         : harmonic_reducer_torque_ripple
             ? drive_config->harmonic_reducer_torque_ripple_identification_enabled
         : friction      ? drive_config->friction_identification_enabled
         : review_action ? (!(word & 8u) && ((review_discard && previous->calibrating) ||
                                             (!previous->gate_enabled && !previous->calibrating)))
                         : (flags & ~119u) == 0u);
    if ((friction || harmonic_reducer_torque_ripple) &&
        ((word & 8u) || (!previous->alignment_ready && !sensorless_cal) ||
         (previous->gate_enabled && !previous->calibrating) ||
         (host_state->calibration_requested && host_state->calibration_kind != calibration_kind)))
        valid = false;
    if (nonlinear &&
        ((word & 8u) || (previous->gate_enabled && !previous->calibrating) ||
         (host_state->calibration_requested && host_state->calibration_kind != calibration_kind)))
        valid = false;
    if ((flags & 32u) && (!drive_config->torque.zero_enabled || (flags & 69u) || (word & 8u) ||
                          (previous->gate_enabled && !previous->calibrating) ||
                          (previous->calibrating && !(host_state->previous_flags & 32u))))
        valid = false;
    if (!nonlinear && (flags & 16u) &&
        (!drive_config->output_zero_enabled || (flags & 101u) || (word & 8u) ||
         previous->gate_enabled || previous->calibrating))
        valid = false;
    if (pd_override && (mode != -128 || (flags & 64u) || values[4] < 0.0f || values[5] < 0.0f))
        valid = false;
    const uint32_t tuning_mask = tuning_write ? raw_values[12] : 0u;
    if (tuning_write && ((flags & 64u) || (tuning_mask & ~HOST_TUNING_MASK_ALL) != 0u ||
                         (!(tuning_mask & HOST_TUNING_TORQUE_LIMIT) && raw_values[13] != 0u) ||
                         ((tuning_mask & HOST_TUNING_TORQUE_LIMIT) && !isfinite(values[13])) ||
                         raw_values[14] != 0u))
        valid = false;
    if (!review_action && (flags & 1u) && !harmonic_reducer_torque_ripple &&
        !drive_config->calibration_enabled)
        valid = false;
    const bool sound_pcm_pdo = !tuning_write && flags == 0 && isfinite(values[11]) &&
                               values[11] >= SOUND_PCM_PDO_MAGIC_BASE &&
                               values[11] <= SOUND_PCM_PDO_MAGIC_BASE + 7.0f;
    if (sound_pcm_pdo) {
        for (unsigned i = 0u; i < 6u; ++i)
            valid = valid && isfinite(values[i]);
        valid = valid && isfinite(values[10]) && floorf(values[10]) == values[10] &&
                values[10] >= 0.0f && values[10] <= 16777215.0f &&
                floorf(values[11]) == values[11] &&
                (raw_values[12] & 0x1fu) <= SOUND_PCM_PDO_MAX_BYTES;
    } else {
        const unsigned float_count = tuning_write ? 12u : 15u;
        for (unsigned i = 0; i < float_count; ++i)
            valid = valid && isfinite(values[i]);
    }
    const bool sound_voice =
        !sound_pcm_pdo && values[11] >= 14000000.0f && values[11] <= 14016383.0f;
    const bool sound_settings = !sound_pcm_pdo && values[11] == 14070000.0f;
    const bool sound_chord =
        !sound_pcm_pdo && values[11] >= 14080000.0f && values[11] <= 14080511.0f;
    const bool sound_drum =
        !sound_pcm_pdo && values[11] >= 14081000.0f && values[11] <= 14081007.0f;
    const bool sound = !tuning_write && flags == 0 &&
                       (sound_pcm_pdo || sound_voice || sound_settings || sound_chord ||
                        sound_drum || (values[11] >= 13977066.0f && values[11] <= 13977073.0f));
    if (sound && !sound_pcm_pdo) {
        valid = valid && floorf(values[11]) == values[11] && values[10] >= 0 &&
                values[10] <= 16777215 && floorf(values[10]) == values[10];
        if (sound_settings)
            valid = valid && values[12] >= 0 && values[12] <= 16777215 &&
                    floorf(values[12]) == values[12] && values[13] >= 0 && values[13] <= 1 &&
                    values[14] >= 0 && values[14] <= 1000.0f;
        else if (sound_drum)
            valid = valid && values[12] >= 0 && values[12] <= 16777215 &&
                    floorf(values[12]) == values[12] && values[13] >= 0 && values[13] <= 16777215 &&
                    floorf(values[13]) == values[13] && values[14] >= 0 && values[14] <= 1000.0f;
        else if (sound_chord) {
            const uint32_t chord_header = (uint32_t)(values[11] - 14080000.0f) & 0xffu;
            valid = valid && (chord_header >> 2) <= 50u && values[12] >= 0 &&
                    values[12] <= 16777215 && floorf(values[12]) == values[12] && values[13] >= 0 &&
                    values[13] <= 16777215 && floorf(values[13]) == values[13] && values[14] >= 0 &&
                    values[14] <= 16777215 && floorf(values[14]) == values[14];
        } else
            valid = valid && values[12] >= 0 && values[12] <= 8000 && values[13] >= 0 &&
                    values[13] <= 1000.0f && values[14] >= 0 && values[14] <= 100000 &&
                    floorf(values[14]) == values[14];
    }
    float minimum = 0.0f, maximum = 0.0f, iq = 0.0f;
    bool id_valid = false;
    const bool mode_allows_id = mode != -124 && mode != 6;
    if (mode_allows_id) {
        if (valid && isfinite(drive_config->current.current_limit_a) &&
            drive_config->current.current_limit_a >= 0.0f) {
            const float current_limit = drive_config->current.current_limit_a;
            values[3] = fmaxf(-current_limit, fminf(current_limit, values[3]));
            id_valid = true;
        }
    } else {
        id_valid = values[3] == 0.0f;
    }
    if (mode == -124) {
        valid = valid && id_valid;
        if (valid)
            values[2] = fmaxf(0.0f, fminf(100.0f, values[2]));
    } else {
        valid = valid && id_valid &&
                actuator_effort_limits_fast(&drive_config->torque_calibration,
                                            drive_config->current.current_limit_a,
                                            &minimum,
                                            &maximum);
        if (valid) {
            values[2] = fmaxf(minimum, fminf(maximum, values[2]));
            valid = actuator_effort_to_current_fast(&drive_config->torque_calibration,
                                                    values[2],
                                                    drive_config->current.current_limit_a,
                                                    &iq);
        }
    }
#include "composition/host_velocity_limit.inc"
    if (host_state->owner != 0u && host_state->owner != session)
        valid = false;
    const bool unowned_after_timeout =
        host_state->owner == 0u && host_state->timed_out && (word != 0u || flags != 0u);
    if (host_state->owner == 0u && (word != 0u || flags != 0u))
        valid = false;
    if (!valid) {
        if (!unowned_after_timeout) {
            host_state->command_bad = true;
            host_state->feedback_status = 3;
        } else {
            host_state->feedback_status = 4;
        }
        host_state->feedback_source = 0;
        return;
    }
    if (!host_state->owner) {
        host_state->sound = (SoundReference){0};
        host_state->tuning_request = 0;
        host_state->tuning_sequence = 0;
        host_state->tuning_status = 0;
        host_state->enable_requested = false;
        host_state->calibration_requested = false;
        host_state->calibration_hold = false;
        host_state->calibration_commit_pending = false;
        host_state->calibration_discard_pending = false;
        host_state->pdo_tuning_mask = 0u;
        host_state->previous_flags = 0;
        host_state->previous_review_flag = 0;
    }
    host_state->owner = session;
    host_state->last_command_us = now;
    host_state->lease_us = lease;
    host_state->timed_out = false;
    host_state->command_bad = false;
    host_state->feedback_status = 1;
    host_state->feedback_source = 2;
    if ((word & 0x10u) && (!(host_state->command_controlword & 0x10u) || mode != host_state->mode))
        ++host_state->setpoint_sequence;
    host_state->mode = mode;
    host_state->id_a = mode_allows_id ? values[3] : 0.0f;
    host_state->iq_a = iq;
    host_state->effort = values[2];
    host_state->position_rad = values[0];
    host_state->pd_kp = values[4];
    host_state->pd_kd = values[5];
    host_state->pd_override = pd_override;
    host_state->velocity_rad_s = values[1];
    host_state->command_commit = commit;
    host_state->command_session = session;
    host_state->command_controlword = word;
    if (tuning_write && tuning_mask != 0u) {
        float tuning_slots[HOST_TUNING_SLOT_COUNT];
        for (unsigned i = 0u; i < 8u; ++i)
            tuning_slots[i] = values[4u + i];
        tuning_slots[8] = values[13];
        (void)host_stage_pdo_tuning(host_state, tuning_mask, tuning_slots);
    }
    if (!sound) {
        if (!tuning_write) {
            host_state->sound = (SoundReference){0};
#include "composition/host_sound_pcm_stop.inc"
        }
    } else if (host_state->sound.sequence != (uint32_t)values[10]) {
        SoundReference *reference = &host_state->sound;
        if (sound_pcm_pdo) {
#include "composition/host_sound_pcm_push.inc"
        } else if (sound_settings) {
            const uint32_t packed = (uint32_t)values[12];
            reference->polyphonic = true;
            reference->attack_s = (float)(packed & 255u) * 0.001f;
            reference->decay_s = (float)((packed >> 8) & 255u) * 0.001f;
            reference->release_s = (float)((packed >> 16) & 255u) * 0.001f;
            reference->sustain = values[13];
            reference->peak_a =
                fmaxf(0.0f, fminf(drive_config->current.current_limit_a, values[14]));
        } else if (sound_drum) {
            const uint32_t inj = (uint32_t)(values[11] - 14081000.0f) & 7u;
            const uint32_t w0 = (uint32_t)values[12];
            const uint32_t w1 = (uint32_t)values[13];
            if (!reference->polyphonic)
                *reference = (SoundReference){.polyphonic = true,
                                              .attack_s = 0.008f,
                                              .decay_s = 0.05f,
                                              .sustain = 0.8f,
                                              .release_s = 0.06f,
                                              .peak_a = 0.0f};
            reference->injection = inj;
            const uint32_t next_seq = reference->drum.sequence + 1u;
            reference->drum = (SoundDrumReference){
                .sequence = next_seq ? next_seq : 1u,
                .received_us = now,
                .peak_a = fmaxf(0.0f, fminf(drive_config->current.current_limit_a, values[14])),
                .kick_amp6 = (uint8_t)(w0 & 0x3fu),
                .kick_kind = (uint8_t)((w0 >> 6) & 0x3u),
                .snare_amp6 = (uint8_t)((w0 >> 8) & 0x3fu),
                .snare_kind = (uint8_t)((w0 >> 14) & 0x3u),
                .hat_amp6 = (uint8_t)((w0 >> 16) & 0x3fu),
                .hat_kind = (uint8_t)((w0 >> 22) & 0x3u),
                .tom_amp6 = (uint8_t)(w1 & 0x3fu),
                .tom_kind = (uint8_t)((w1 >> 6) & 0x3u),
                .duck_pct = (uint8_t)(((w1 >> 8) & 0xffu) > 60u ? 60u : ((w1 >> 8) & 0xffu)),
            };
        } else if (sound_chord) {
            const uint32_t raw_header = (uint32_t)(values[11] - 14080000.0f);
            const uint32_t header = raw_header & 0xffu;
            const uint32_t split_bit = (raw_header >> 8) & 1u;
            const uint32_t duration_us = (header >> 2) * 2000u;
            const uint32_t w0 = (uint32_t)values[12];
            const uint32_t w1 = (uint32_t)values[13];
            const uint32_t w2 = (uint32_t)values[14];
            const uint32_t packed_voices[SOUND_VOICE_COUNT] = {w0 & 0x3ffffu,
                                                               (w0 >> 18) | ((w1 & 0xfffu) << 6),
                                                               (w1 >> 12) | ((w2 & 0x3fu) << 12),
                                                               w2 >> 6};
            if (!reference->polyphonic || !isfinite(reference->peak_a) ||
                reference->peak_a <= 0.0f) {
                for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
                    reference->voices[i] = (SoundVoiceReference){0};
            } else {
                reference->injection = (header & 3u) | (split_bit << 2);
                const float max_hz = 400000.0f / ((float)drive_config->sample_period_us *
                                                  (float)drive_config->current_divider);
                const float peak_a =
                    fmaxf(0.0f, fminf(drive_config->current.current_limit_a, reference->peak_a));
                for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i) {
                    const uint32_t pv = packed_voices[i];
                    const uint32_t pitch = pv & 0x7fu;
                    const uint32_t amp6 = (pv >> 7) & 0x3fu;
                    const uint32_t gen3 = (pv >> 13) & 0x7u;
                    const uint8_t role = (uint8_t)((pv >> 16) & 0x3u);
                    if (!amp6 || !duration_us || pitch < 12u || pitch > 118u) {
                        reference->voices[i] = (SoundVoiceReference){0};
                        continue;
                    }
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
                    const unsigned semitone = pitch % 12u;
                    const unsigned octave = (pitch / 12u) - 1u;
                    const float hz = base_hz[semitone] * (float)(1u << octave);
                    if (!isfinite(hz) || hz < 8.0f || hz > 8000.0f || hz > max_hz) {
                        reference->voices[i] = (SoundVoiceReference){0};
                        continue;
                    }
                    reference->voices[i] = (SoundVoiceReference){
                        .frequency_hz = hz,
                        .amplitude_a = peak_a * ((float)amp6 * (1.0f / 63.0f)),
                        .received_us = now,
                        .duration_us = duration_us,
                        .note_id = gen3 | (pitch << 3),
                        .role = role};
                }
            }
        } else if (sound_voice) {
            const uint32_t packed = (uint32_t)(values[11] - 14000000.0f);
            if (!reference->polyphonic)
                *reference = (SoundReference){.polyphonic = true,
                                              .attack_s = 0.008f,
                                              .decay_s = 0.05f,
                                              .sustain = 0.8f,
                                              .release_s = 0.06f,
                                              .peak_a = drive_config->current.current_limit_a};
            reference->injection = packed & 3u;
            const float max_hz = 400000.0f / ((float)drive_config->sample_period_us *
                                              (float)drive_config->current_divider);
            const float amp_a =
                fmaxf(0.0f, fminf(drive_config->current.current_limit_a, values[13]));
            const bool active_voice =
                amp_a > 0.0f && values[12] >= 8.0f && values[12] <= max_hz && values[14] > 0.0f;
            reference->voices[(packed >> 2) & 3u] =
                active_voice ? (SoundVoiceReference){.frequency_hz = values[12],
                                                     .amplitude_a = amp_a,
                                                     .received_us = now,
                                                     .duration_us = (uint32_t)values[14],
                                                     .note_id = packed >> 4,
                                                     .role = SOUND_ROLE_HARMONY}
                             : (SoundVoiceReference){0};
        } else {
            const float max_hz = 400000.0f / ((float)drive_config->sample_period_us *
                                              (float)drive_config->current_divider);
            const float amp_a =
                fmaxf(0.0f, fminf(drive_config->current.current_limit_a, values[13]));
            const bool active_tone =
                amp_a > 0.0f && values[12] >= 8.0f && values[12] <= max_hz && values[14] > 0.0f;
            *reference = (SoundReference){.frequency_hz = active_tone ? values[12] : 0.0f,
                                          .amplitude_a = active_tone ? amp_a : 0.0f,
                                          .received_us = now,
                                          .duration_us = active_tone ? (uint32_t)values[14] : 0u,
                                          .injection = (uint32_t)(values[11] - 13977066.0f)};
        }
        reference->sequence = (uint32_t)values[10];
    }
    if ((flags & 32u) && !(host_state->previous_flags & 32u))
        host_state->torque_zero_pending = true;
    if ((flags & 24u) == 16u && (host_state->previous_flags & 24u) != 16u)
        host_state->position_zero_pending = true;
    if (review_hold)
        host_state->calibration_hold = true;
    if (review_commit && host_state->previous_review_flag != 130u)
        host_state->calibration_commit_pending = true;
    if (review_discard && host_state->previous_review_flag != 131u)
        host_state->calibration_discard_pending = true;
    if ((flags & 64u) && !(flags & 3u) && !(word & 0x80u) && values[4] >= 1.0f &&
        values[4] <= 16777215.0f && floorf(values[4]) == values[4] &&
        (values[5] == 1.0f || values[5] == 2.0f) && values[6] >= 1.0f && values[6] <= 6.0f &&
        floorf(values[6]) == values[6]) {
        host_state->tuning_request = (uint32_t)values[4];
        host_state->tuning_operation = (uint32_t)values[5];
        host_state->tuning_group = (uint32_t)values[6];
        for (unsigned i = 0; i < 8; i++)
            host_state->tuning_input[i] = values[7 + i];
    }
    if ((flags & 2u) != 0u) {
        host_state->torque_zero_pending = false;
        host_state->position_zero_pending = false;
        host_state->calibration_requested = false;
        host_state->enable_requested = false;
        host_state->statusword = faults ? 8u : 0x40u;
    } else if ((word & 0x80u) != 0u) {
        host_state->torque_zero_pending = false;
        host_state->position_zero_pending = false;
        host_state->reset_pending = true;
        host_state->calibration_requested = false;
        host_state->enable_requested = false;
        host_state->statusword = 0x40u;
    } else if (faults != 0u) {
        host_state->statusword = 8u;
        host_state->enable_requested = false;

        if (faults == FAULT_ELECTRICAL_OFFSET && (flags & 9u) != 0u &&
            (host_state->previous_flags & 9u) == 0u && previous->offset_ready) {
            host_state->calibration_requested = true;
            host_state->calibration_kind = calibration_kind;
            host_state->friction_points = !thermal ? 0u
                                          : raw_flags == 0x90u
                                              ? FT_ALL
                                              : (uint8_t)(1u << (raw_flags - 0x91u));
            host_state->calibration_started = false;
        }
    } else {
        host_state->statusword = cia402_transition(
            host_state->statusword,
            word,
            previous->offset_ready &&
                (previous->alignment_ready || sensorless || mode == -124 || mode == 6) &&
                !host_state->calibration_requested && !previous->calibrating);
        host_state->enable_requested = host_state->statusword == 0x27u;
        if (((flags & 9u) != 0u || friction) && (host_state->previous_flags & 137u) == 0u &&
            !host_state->enable_requested && previous->offset_ready) {
            host_state->calibration_requested = true;
            host_state->calibration_kind = calibration_kind;
            host_state->friction_points = !thermal ? 0u
                                          : raw_flags == 0x90u
                                              ? FT_ALL
                                              : (uint8_t)(1u << (raw_flags - 0x91u));
            host_state->calibration_started = false;
        }
    }
    host_state->previous_review_flag = review_action ? flags : 0u;
    if (!review_action)
        host_state->previous_flags = flags;
}

static bool host_is_active(const HostState *host_state, const DriveOutput *previous) {
    return host_state->enable_requested || host_state->calibration_requested ||
           host_state->torque_zero_pending ||
           (previous && (previous->gate_enabled || previous->calibrating));
}

static uint32_t
host_effective_timeout(const HostState *host_state, const DriveConfig *config, bool active) {
    uint32_t timeout = host_state->lease_us;
    if (active && config->command_timeout_us && (!timeout || config->command_timeout_us < timeout))
        timeout = config->command_timeout_us;
    else if (!timeout)
        timeout = config->command_timeout_us;
    return timeout;
}

static uint32_t host_poll_grace_us(const HostState *host_state,
                                   const volatile HostMailbox *mailbox,
                                   const DriveConfig *config) {
    const uint32_t period = config->task_period_us[TASK_COMMUNICATION];
    if (!host_state->owner || !period || period > 20000u)
        return 0u;
    return host_commit_newer(mailbox->commit, host_state->last_commit) ? period : 0u;
}

static uint8_t expire_owner(HostState *host_state,
                            uint32_t now,
                            const DriveConfig *config,
                            const DriveOutput *previous,
                            uint32_t grace_us) {
    if (!host_state->owner)
        return 0u;
    const bool active = host_is_active(host_state, previous);
    const uint32_t timeout = host_effective_timeout(host_state, config, active);
    if (!timeout)
        return 0u;
    const uint32_t limit =
        grace_us && timeout <= UINT32_MAX - grace_us ? timeout + grace_us : timeout;
    if ((uint32_t)(now - host_state->last_command_us) <= limit)
        return 0u;
    const uint8_t expired_flags =
        (host_state->enable_requested || (previous && previous->gate_enabled) ? 1u : 0u) |
        (host_state->calibration_requested || (previous && previous->calibrating) ? 2u : 0u);
    host_state->timed_out = true;
    host_state->owner = 0;
    host_state->id_a = 0.0f;
    host_state->enable_requested = false;
    host_state->calibration_requested = false;
    host_state->torque_zero_pending = false;
    host_state->position_zero_pending = false;
    host_state->calibration_hold = false;
    host_state->calibration_commit_pending = false;
    host_state->calibration_discard_pending = false;
    host_state->pdo_tuning_mask = 0u;
    host_state->feedback_status = 4;
    host_state->feedback_source = 0;
    host_state->statusword = 0x40u;
#include "composition/host_sound_pcm_stop.inc"
    return expired_flags;
}

DriveCommand host_command(HostState *host_state,
                          volatile HostMailbox *mailbox,
                          uint32_t now,
                          const DriveConfig *drive_config,
                          const DriveOutput *previous) {
    const uint32_t grace_us = host_poll_grace_us(host_state, mailbox, drive_config);
    uint8_t expired_active = expire_owner(host_state, now, drive_config, previous, grace_us);
    if (!host_state->last_commit && !host_state->owner)
        host_state->mode = drive_config->default_pd_mode                                ? -128
                           : drive_config->default_velocity_mode                        ? 9
                           : (drive_config->supported_modes & (1u << CONTROL_MODE_ASC)) ? -124
                           : (drive_config->supported_modes & 1u)                       ? 10
                           : (drive_config->supported_modes & 2u)                       ? 9
                           : (drive_config->supported_modes & 4u)                       ? -128
                                                                                        : 0;
    if (!host_state->last_commit && !host_state->owner) {
        if (drive_config->default_mode &&
            mode_supported((int8_t)drive_config->default_mode, drive_config))
            host_state->mode = (int8_t)drive_config->default_mode;
        else if (!mode_supported(host_state->mode, drive_config))
            for (unsigned mode = 0; mode < CONTROL_MODE_COUNT; ++mode)
                if (mode_supported(control_mode_encode((ControlMode)mode), drive_config)) {
                    host_state->mode = control_mode_encode((ControlMode)mode);
                    break;
                }
    }
    accept(host_state, mailbox, now, drive_config, previous);
    if (grace_us && host_state->owner)
        expired_active |= expire_owner(host_state, now, drive_config, previous, 0u);
    const bool sensorless_cal_active = host_state->calibration_requested &&
                                       host_state->calibration_kind == 4u &&
                                       sensorless_hfi_calibration(drive_config);
    const bool sensorless =
        sensorless_active(drive_config, host_state->mode) || sensorless_cal_active;
    const uint32_t faults = blocking_faults(host_state->mode, previous->faults, sensorless);

    if (faults) {
        host_state->statusword = 8u;
        host_state->enable_requested = false;
    } else if (host_state->statusword == 8u) {
        host_state->statusword = 0x40u;
        host_state->enable_requested = false;
    }
    if (host_state->calibration_requested && previous->calibrating)
        host_state->calibration_started = true;
    if ((previous->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) ||
        (host_state->calibration_started && !previous->calibrating))
        host_state->calibration_requested = false;
    const bool live = host_state->owner != 0u && !host_state->timed_out && !host_state->command_bad;

    HostFastTorqueSlot fast;
    const bool fast_enabled = live && host_state->enable_requested && !faults &&
                              !host_state->calibration_requested && !previous->calibrating &&
                              host_state->mode == 10 && drive_config->torque.controller.enabled &&
                              drive_config->torque_calibration.count != 0;
    float fast_limit = drive_config->torque.controller.limit_nm > 0.0f
                           ? drive_config->torque.controller.limit_nm
                           : 10.0f;
    float fast_min = 0.0f, fast_max = 0.0f;
    if (fast_enabled && actuator_effort_limits_fast(&drive_config->torque_calibration,
                                                    drive_config->current.current_limit_a,
                                                    &fast_min,
                                                    &fast_max)) {
        const float hw_limit = fminf(fast_max, -fast_min);
        if (fast_limit > hw_limit)
            fast_limit = hw_limit;
    }
    if (host_fast_torque_read(&host_state->fast_torque,
                              host_state->owner,
                              host_state->last_commit,
                              fast_enabled,
                              fast_limit,
                              &fast)) {
        float iq = 0;
        if (actuator_effort_to_current_fast(&drive_config->torque_calibration,
                                            fast.torque_nm,
                                            drive_config->current.current_limit_a,
                                            &iq)) {
            host_state->effort = fast.torque_nm;
            host_state->iq_a = iq;
            host_state->command_commit = fast.commit;
            host_state->command_session = fast.session;
            host_state->last_command_us = now;
            host_fast_torque_accepted(&host_state->fast_torque, now);
        }
    }

    if (!live || !host_state->enable_requested) {
        host_state->sound = (SoundReference){0};
#include "composition/host_sound_pcm_stop.inc"
    }

    ControlMode mode = CONTROL_MODE_CST;
    (void)control_mode_decode(host_state->mode, &mode);
    DriveCommand command = {
        .valid = live,
        .sensorless = live && sensorless,
        .sound = live ? host_state->sound : (SoundReference){0},
        .zero_torque = live && host_state->torque_zero_pending,
        .zero_position = live && host_state->position_zero_pending,
        .calibration_hold = live && host_state->calibration_hold,
        .calibration_commit = live && host_state->calibration_commit_pending,
        .calibration_discard = live && host_state->calibration_discard_pending,
        .cancel_zero = !live || (host_state->previous_flags & 2u) != 0,
        .enable = host_state->enable_requested || (!live && (expired_active & 1u) != 0u),
        .calibrate = host_state->calibration_requested || (!live && (expired_active & 2u) != 0u),
        .friction_points = host_state->friction_points,
        .calibration_kind = host_state->calibration_requested ? host_state->calibration_kind : 0u,
        .reset_fault = live && host_state->reset_pending,
        .mode = mode,
        .controlword = host_state->command_controlword,
        .setpoint_sequence = host_state->setpoint_sequence,
        .id_a = host_state->id_a,
        .iq_a = host_state->iq_a,
        .position_rad = host_state->position_rad,
        .effort = host_state->effort,
        .pd_kp = host_state->pd_kp,
        .pd_kd = host_state->pd_kd,
        .pd_override = host_state->pd_override,
        .velocity_rad_s = host_state->velocity_rad_s,
        .issued_us = host_state->last_command_us};
    host_state->reset_pending = false;
    host_state->torque_zero_pending = false;
    host_state->position_zero_pending = false;
    host_state->calibration_commit_pending = false;
    host_state->calibration_discard_pending = false;
    if (faults) {
        command.enable = false;
        if (faults != FAULT_ELECTRICAL_OFFSET)
            command.calibrate = false;
    }
    return command;
}

static void reject_busy(HostState *host_state, volatile HostMailbox *mailbox) {
    const uint32_t commit = mailbox->commit, session = mailbox->session;
    atomic_thread_fence(memory_order_seq_cst);
    if (commit != mailbox->commit || !host_commit_newer(commit, host_state->last_commit))
        return;
    host_state->last_commit = commit;
    host_state->accepted_session = session;
    host_state->feedback_status = 3;
    host_state->feedback_source = 0;
}

DriveCommand host_group_command(const HostPort *ports,
                                uint32_t count,
                                uint32_t now,
                                const DriveConfig *config,
                                const DriveOutput *previous) {
    uint32_t owner = count;
    uint8_t expired_active = 0u;
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t grace_us = host_poll_grace_us(ports[i].state, ports[i].mailbox, config);
        expired_active |= expire_owner(ports[i].state, now, config, previous, grace_us);
        if (owner == count && ports[i].state->owner)
            owner = i;
    }
    if (owner != count ||
        (previous->gate_enabled && !(previous->short_circuit && previous->faults)) ||
        previous->calibrating) {
        for (uint32_t i = 0; i < count; ++i) {
            if (i != owner)
                reject_busy(ports[i].state, ports[i].mailbox);
        }
        if (owner == count)
            return (DriveCommand){.valid = false,
                                  .enable = (expired_active & 1u) != 0u,
                                  .calibrate = (expired_active & 2u) != 0u};
        return host_command(ports[owner].state, ports[owner].mailbox, now, config, previous);
    }
    DriveCommand command = {0};
    for (uint32_t i = 0; i < count; ++i) {
        if (owner != count) {
            reject_busy(ports[i].state, ports[i].mailbox);
            continue;
        }
        command = host_command(ports[i].state, ports[i].mailbox, now, config, previous);
        if (ports[i].state->owner)
            owner = i;
    }
    return command;
}

DriveCommand host_dual_command(HostState *primary_host,
                               volatile HostMailbox *primary_mailbox,
                               HostState *secondary_host,
                               volatile HostMailbox *secondary_mailbox,
                               uint32_t now,
                               const DriveConfig *config,
                               const DriveOutput *previous) {
    const HostPort ports[] = {{primary_host, primary_mailbox}, {secondary_host, secondary_mailbox}};
    return host_group_command(ports, sizeof ports / sizeof ports[0], now, config, previous);
}
