#include "current_controller.h"
#include "high_frequency_injection.h"
#include "host.h"
#include "sound.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

static uint32_t pack_voice(uint32_t pitch, uint32_t amp6, uint32_t gen3, uint32_t role2) {
    return (pitch & 0x7fu) | ((amp6 & 0x3fu) << 7) | ((gen3 & 0x7u) << 13) | ((role2 & 0x3u) << 16);
}

static DriveCommand send_mailbox(HostState *host,
                                 HostMailbox *box,
                                 const DriveConfig *cfg,
                                 const DriveOutput *out,
                                 uint32_t now_us) {
    box->commit += 2;
    box->session = 11;
    box->lease_us = 500000;
    box->request = 1;
    box->mode = 10;
    box->flags = 0;
    box->reserved = host_request_checksum(box);
    return host_command(host, box, now_us, cfg, out);
}

static void test_atomic_chord_decode(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 10.0f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.0004f,
                .inductance_q_h = 0.0004f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};

    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    box.values[10] = 1.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(8u | (40u << 8) | (60u << 16));
    box.values[13] = 0.75f;
    box.values[14] = 2.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 2000);
    assert(cmd.valid && cmd.enable);
    assert(cmd.sound.polyphonic);
    assert(fabsf(cmd.sound.peak_a - 2.0f) < 1e-5f);

    const uint32_t v0 = pack_voice(48, 40, 1, SOUND_ROLE_BASS);
    const uint32_t v1 = pack_voice(64, 32, 2, SOUND_ROLE_HARMONY);
    const uint32_t v2 = pack_voice(67, 32, 3, SOUND_ROLE_HARMONY);
    const uint32_t v3 = pack_voice(81, 56, 4, SOUND_ROLE_MELODY);
    const uint32_t w0 = v0 | ((v1 & 0x3fu) << 18);
    const uint32_t w1 = (v1 >> 6) | ((v2 & 0xfffu) << 12);
    const uint32_t w2 = (v2 >> 12) | (v3 << 6);

    box.values[10] = 2.0f;
    box.values[11] = 14080000.0f + (float)(2u | (40u << 2));
    box.values[12] = (float)w0;
    box.values[13] = (float)w1;
    box.values[14] = (float)w2;
    cmd = send_mailbox(&host, &box, &cfg, &out, 4000);
    assert(cmd.valid);
    assert(cmd.sound.injection == 2u);
    assert(cmd.sound.voices[0].duration_us == 80000u);
    assert(cmd.sound.voices[3].duration_us == 80000u);
    assert(cmd.sound.voices[0].role == SOUND_ROLE_BASS);
    assert(cmd.sound.voices[1].role == SOUND_ROLE_HARMONY);
    assert(cmd.sound.voices[3].role == SOUND_ROLE_MELODY);
    assert(fabsf(cmd.sound.voices[3].frequency_hz - 880.0f) < 0.05f);
    assert(fabsf(cmd.sound.voices[0].frequency_hz - 130.8128f) < 0.05f);
    assert(cmd.sound.voices[3].amplitude_a > cmd.sound.voices[1].amplitude_a);
}

static void test_dynamic_harmonics_eq_and_tail_pool(void) {
    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    SoundReference ref = {
        .polyphonic = true,
        .injection = 2u,
        .attack_s = 0.004f,
        .decay_s = 0.04f,
        .sustain = 0.8f,
        .release_s = 0.06f,
        .peak_a = 2.0f,
    };
    ref.voices[0] = (SoundVoiceReference){.frequency_hz = 130.81f,
                                          .amplitude_a = 1.0f,
                                          .received_us = 0,
                                          .duration_us = 100000u,
                                          .note_id = 1,
                                          .role = SOUND_ROLE_BASS};
    ref.voices[1] = (SoundVoiceReference){.frequency_hz = 1760.0f,
                                          .amplitude_a = 1.0f,
                                          .received_us = 0,
                                          .duration_us = 100000u,
                                          .note_id = 2,
                                          .role = SOUND_ROLE_MELODY};

    uint32_t now_us = 1000;
    for (unsigned step = 0; step < 10; ++step, now_us += 1000)
        sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, 5.0f);

    assert(frame.voices[0].second > 0.30f);
    assert(frame.voices[0].third > 0.20f);
    assert(frame.voices[0].fifth >= 0.079f);
    assert(frame.voices[1].second == 0.0f);
    assert(frame.voices[1].third == 0.0f);
    assert(frame.voices[1].fifth == 0.0f);
    assert(frame.voices[1].omega_rad_s > 10000.0f);

    ref.voices[0] = (SoundVoiceReference){.frequency_hz = 164.81f,
                                          .amplitude_a = 1.0f,
                                          .received_us = now_us,
                                          .duration_us = 100000u,
                                          .note_id = 11,
                                          .role = SOUND_ROLE_BASS};
    ref.voices[1] = (SoundVoiceReference){.frequency_hz = 1975.53f,
                                          .amplitude_a = 1.0f,
                                          .received_us = now_us,
                                          .duration_us = 100000u,
                                          .note_id = 12,
                                          .role = SOUND_ROLE_MELODY};
    sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, 5.0f);

    unsigned active_tails = 0;
    for (unsigned j = 0; j < SOUND_TAIL_COUNT; ++j) {
        if (frame.voices[SOUND_VOICE_COUNT + j].amplitude_a > 0.0f) {
            assert(frame.voices[SOUND_VOICE_COUNT + j].handoff_source < SOUND_VOICE_COUNT);
            ++active_tails;
        }
    }
    assert(active_tails == 2u);

    for (unsigned step = 0; step < 20; ++step) {
        now_us += 1000;
        sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, 5.0f);
    }
    unsigned still_ringing = 0;
    for (unsigned j = 0; j < SOUND_TAIL_COUNT; ++j) {
        if (frame.voices[SOUND_VOICE_COUNT + j].amplitude_a > 0.0f)
            ++still_ringing;
    }
    assert(still_ringing == 2u);
}

static void test_soft_limiter_loudness_and_inductance_feedforward(void) {
    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    const float limit_a = 1.0f;
    SoundReference ref = {
        .polyphonic = true,
        .injection = 0u,
        .attack_s = 0.002f,
        .decay_s = 0.04f,
        .sustain = 1.0f,
        .release_s = 0.04f,
        .peak_a = limit_a,
    };
    const float freqs[4] = {440.0f, 554.37f, 659.25f, 880.0f};
    for (unsigned i = 0; i < 4; ++i) {
        ref.voices[i] = (SoundVoiceReference){
            .frequency_hz = freqs[i],
            .amplitude_a = 0.6f,
            .received_us = 0,
            .duration_us = 100000u,
            .note_id = i + 1u,
            .role = i == 3 ? SOUND_ROLE_MELODY : SOUND_ROLE_HARMONY,
        };
    }

    uint32_t now_us = 1000;
    for (unsigned step = 0; step < 12; ++step, now_us += 1000)
        sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, limit_a);

    float amp_sum = 0.0f;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
        amp_sum += frame.voices[i].amplitude_a;
    assert(amp_sum > 1.25f * limit_a);

    HighFrequencyInjection hfi = {0};
    const float inductance_h = 0.0005f;
    const float voltage_limit_v = 24.0f;
    float max_abs_i = 0.0f, max_abs_v = 0.0f;
    for (unsigned k = 0; k < 400; ++k) {
        const uint32_t sample_us = now_us + (k % 20u) * 50u;
        if (k > 0 && (k % 20u) == 0u) {
            now_us += 1000u;
            sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, limit_a);
        }
        float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
        high_frequency_injection_step_axes(&hfi,
                                           &frame,
                                           sample_us,
                                           limit_a,
                                           inductance_h,
                                           inductance_h,
                                           voltage_limit_v,
                                           &out_d,
                                           &out_q,
                                           &ff_d,
                                           &ff_q);
        const float i_out = out_d + out_q;
        const float ff_v = ff_d + ff_q;
        assert(isfinite(i_out) && isfinite(ff_v));
        assert(fabsf(i_out) < limit_a);
        assert(fabsf(ff_v) <= 0.45f * voltage_limit_v + 1e-4f);
        if (fabsf(i_out) > max_abs_i)
            max_abs_i = fabsf(i_out);
        if (fabsf(ff_v) > max_abs_v)
            max_abs_v = fabsf(ff_v);
    }
    assert(max_abs_i > 0.55f * limit_a);
    assert(max_abs_v > 0.25f);

    CurrentControllerConfig cc_cfg = {
        .kp_d = 1.0f,
        .kp_q = 1.0f,
        .ki = 10.0f,
        .current_limit_a = 10.0f,
        .feedforward = true,
        .resistance_ohm = 0.5f,
        .inductance_d_h = 0.0005f,
        .inductance_q_h = 0.0005f,
        .flux_wb = 0.01f,
    };
    CurrentControllerState st_base = {0}, st_ff = {0};
    CurrentControllerOutput out_base = {0}, out_ff = {0};
    const float phase_a[3] = {0.0f, 0.0f, 0.0f};
    const CurrentVector zero_ab = current_clarke(phase_a);
    assert(current_controller_step_ab(
        &cc_cfg, &st_base, zero_ab, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 24.0f, 50e-6f, &out_base));
    assert(current_controller_step_ab(
        &cc_cfg, &st_ff, zero_ab, 0.0f, 0.0f, 0.0f, 0.0f, 3.5f, 0.0f, 24.0f, 50e-6f, &out_ff));
    assert(fabsf((out_ff.alpha_v - out_base.alpha_v) - 3.5f) < 1e-4f);
}

static void test_drum_decode_synth_and_sidechain_ducking(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 10.0f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.0004f,
                .inductance_q_h = 0.0004f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    box.values[10] = 1.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(6u | (40u << 8) | (60u << 16));
    box.values[13] = 0.8f;
    box.values[14] = 2.0f;
    (void)send_mailbox(&host, &box, &cfg, &out, 2000u);

    const uint32_t v0 = pack_voice(60, 48, 1, SOUND_ROLE_MELODY);
    box.values[10] = 2.0f;
    box.values[11] = 14080000.0f + (float)(0u | (40u << 2));
    box.values[12] = (float)v0;
    box.values[13] = 0.0f;
    box.values[14] = 0.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 3000u);
    assert(cmd.valid && cmd.sound.voices[0].amplitude_a > 0.5f);

    const uint32_t kick_b = 60u | (SOUND_DRUM_KICK << 6);
    const uint32_t snare_b = 50u | (SOUND_DRUM_SNARE << 6);
    const uint32_t hat_b = 45u | (SOUND_DRUM_HAT_CLOSED << 6);
    const uint32_t tom_b = 40u | (SOUND_DRUM_RIMSHOT << 6);
    box.values[10] = 3.0f;
    box.values[11] = 14081000.0f;
    box.values[12] = (float)(kick_b | (snare_b << 8) | (hat_b << 16));
    box.values[13] = (float)(tom_b | (30u << 8) | (1u << 16));
    box.values[14] = 1.6f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 4000u);
    assert(cmd.valid);
    assert(cmd.sound.voices[0].amplitude_a > 0.5f);
    assert(cmd.sound.drum.sequence == 1u);
    assert(cmd.sound.drum.kick_kind == SOUND_DRUM_KICK && cmd.sound.drum.kick_amp6 == 60u);
    assert(cmd.sound.drum.snare_kind == SOUND_DRUM_SNARE && cmd.sound.drum.snare_amp6 == 50u);
    assert(cmd.sound.drum.hat_kind == SOUND_DRUM_HAT_CLOSED && cmd.sound.drum.hat_amp6 == 45u);
    assert(cmd.sound.drum.tom_kind == SOUND_DRUM_RIMSHOT && cmd.sound.drum.tom_amp6 == 40u);
    assert(cmd.sound.drum.duck_pct == 30u);

    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    HighFrequencyInjection hfi = {0};
    uint32_t now_us = 4000u;
    sound_prepare(&synth, &frame, &cmd.sound, now_us, 1000u, 50u, 2.0f);
    float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
    high_frequency_injection_step_axes(
        &hfi, &frame, now_us, 2.0f, 0.0004f, 0.0004f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
    float i0 = out_d + out_q;
    assert(isfinite(i0) && fabsf(i0) < 2.0f);
    assert(hfi.drum.duck_gain < 0.78f);

    float max_abs_i = fabsf(i0);
    for (unsigned k = 1; k < 1600; ++k) {
        if ((k % 20u) == 0u) {
            now_us += 1000u;
            sound_prepare(&synth, &frame, &cmd.sound, now_us, 1000u, 50u, 2.0f);
        }
        high_frequency_injection_step_axes(&hfi,
                                           &frame,
                                           now_us + (k % 20u) * 50u,
                                           2.0f,
                                           0.0004f,
                                           0.0004f,
                                           24.0f,
                                           &out_d,
                                           &out_q,
                                           &ff_d,
                                           &ff_q);
        const float i_out = out_d + out_q;
        const float ff_v = ff_d + ff_q;
        assert(isfinite(i_out) && isfinite(ff_v));
        assert(fabsf(i_out) < 2.0f);
        if (fabsf(i_out) > max_abs_i)
            max_abs_i = fabsf(i_out);
    }
    assert(max_abs_i > 0.35f);
    assert(hfi.drum.duck_gain > 0.99f);
}

static void test_chord_without_settings_never_falls_back_to_current_limit(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 40,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 33.2f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.0001755f,
                .inductance_q_h = 0.000189f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    box.values[10] = 1.0f;
    box.values[11] = 14080000.0f + (float)(0u | (40u << 2));
    box.values[12] = (float)pack_voice(76, 63, 1, SOUND_ROLE_MELODY);
    box.values[13] = 0.0f;
    box.values[14] = 0.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 2000u);
    assert(cmd.valid && cmd.enable);
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
        assert(cmd.sound.voices[i].amplitude_a == 0.0f);

    box.values[10] = 2.0f;
    box.values[11] = 14081000.0f;
    box.values[12] = (float)(40u | (SOUND_DRUM_KICK << 6));
    box.values[13] = (float)(28u << 8);
    box.values[14] = 0.3f;
    (void)send_mailbox(&host, &box, &cfg, &out, 3000u);

    box.values[10] = 3.0f;
    box.values[11] = 14080000.0f + (float)(0u | (40u << 2));
    box.values[12] = (float)pack_voice(76, 63, 2, SOUND_ROLE_MELODY);
    box.values[13] = 0.0f;
    box.values[14] = 0.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 4000u);
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
        assert(cmd.sound.voices[i].amplitude_a == 0.0f);

    box.values[10] = 4.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(8u | (50u << 8) | (60u << 16));
    box.values[13] = 0.8f;
    box.values[14] = 0.3287f;
    (void)send_mailbox(&host, &box, &cfg, &out, 5000u);

    box.values[10] = 5.0f;
    box.values[11] = 14080000.0f + (float)(0u | (40u << 2));
    box.values[12] = (float)pack_voice(76, 63, 3, SOUND_ROLE_MELODY);
    box.values[13] = 0.0f;
    box.values[14] = 0.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 6000u);
    assert(fabsf(cmd.sound.voices[0].amplitude_a - 0.3287f) < 1e-3f);
}

static uint8_t test_ulaw_encode(float sample) {
    if (sample > 1.0f)
        sample = 1.0f;
    if (sample < -1.0f)
        sample = -1.0f;
    const uint8_t sign = sample < 0.0f ? 0x80u : 0x00u;
    int32_t mag = (int32_t)(fabsf(sample) * 32124.0f + 0.5f) + 0x84;
    if (mag > 0x7fff)
        mag = 0x7fff;
    uint8_t exp = 7u;
    for (int32_t mask = 0x4000; (mag & mask) == 0 && exp > 0u; --exp, mask >>= 1) {
    }
    const uint8_t mant = (uint8_t)((mag >> (exp + 3u)) & 0x0fu);
    return (uint8_t)(~(sign | (exp << 4) | mant));
}

static void test_split_axis_midi_and_pcm_crossover(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 5.0f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.00025f,
                .inductance_q_h = 0.00035f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }
    box.values[10] = 1.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(4u | (40u << 8) | (50u << 16));
    box.values[13] = 0.85f;
    box.values[14] = 1.5f;
    (void)send_mailbox(&host, &box, &cfg, &out, 2000u);

    const uint32_t v0 = pack_voice(45, 50, 1, SOUND_ROLE_BASS);
    const uint32_t v1 = pack_voice(88, 50, 1, SOUND_ROLE_MELODY);
    const uint32_t w0 = v0 | ((v1 & 0x3fu) << 18);
    const uint32_t w1 = v1 >> 6;
    box.values[10] = 2.0f;
    box.values[11] = 14080000.0f + (float)((2u | (40u << 2)) | 256u);
    box.values[12] = (float)w0;
    box.values[13] = (float)w1;
    box.values[14] = 0.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 3000u);
    assert(cmd.valid && (cmd.sound.injection & SOUND_INJ_SPLIT_AXIS) != 0u);

    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    HighFrequencyInjection hfi = {0};
    uint32_t now_us = 3000u;
    float sum_d_sq = 0.0f, sum_q_sq = 0.0f;
    for (unsigned step = 0; step < 30; ++step) {
        sound_prepare(&synth, &frame, &cmd.sound, now_us, 1000u, 50u, 5.0f);
        for (unsigned s = 0; s < 20; ++s) {
            float id_s = 0.0f, iq_s = 0.0f, vd_s = 0.0f, vq_s = 0.0f;
            high_frequency_injection_step_axes(&hfi,
                                               &frame,
                                               now_us + s * 50u,
                                               5.0f,
                                               0.00025f,
                                               0.00035f,
                                               24.0f,
                                               &id_s,
                                               &iq_s,
                                               &vd_s,
                                               &vq_s);
            assert(isfinite(id_s) && isfinite(iq_s) && isfinite(vd_s) && isfinite(vq_s));
            sum_d_sq += id_s * id_s;
            sum_q_sq += iq_s * iq_s;
        }
        now_us += 1000u;
    }
    assert(sqrtf(sum_d_sq / 600.0f) > 0.15f);
    assert(sqrtf(sum_q_sq / 600.0f) > 0.15f);

    SoundReference low_only = cmd.sound;
    low_only.voices[1] = (SoundVoiceReference){0};
    synth = (SoundSynthesis){0};
    frame = (SoundFrame){0};
    hfi = (HighFrequencyInjection){0};
    now_us = 3000u;
    sum_d_sq = 0.0f;
    sum_q_sq = 0.0f;
    for (unsigned step = 0; step < 20; ++step) {
        sound_prepare(&synth, &frame, &low_only, now_us, 1000u, 50u, 5.0f);
        for (unsigned s = 0; s < 20; ++s) {
            float id_s = 0.0f, iq_s = 0.0f;
            high_frequency_injection_step_axes(&hfi,
                                               &frame,
                                               now_us + s * 50u,
                                               5.0f,
                                               0.00025f,
                                               0.00035f,
                                               24.0f,
                                               &id_s,
                                               &iq_s,
                                               NULL,
                                               NULL);
            sum_d_sq += id_s * id_s;
            sum_q_sq += iq_s * iq_s;
        }
        now_us += 1000u;
    }
    assert(sum_d_sq < 1e-8f);
    assert(sqrtf(sum_q_sq / 400.0f) > 0.2f);

    sound_pcm_stream_init();
    const float test_freqs[3] = {100.0f, 180.0f, 2000.0f};
    for (unsigned f_idx = 0; f_idx < 3; ++f_idx) {
        const float hz = test_freqs[f_idx];
        sound_pcm_stream.flags = 0u;
        for (unsigned i = 0; i < 2400u; ++i) {
            const float x = 0.5f * sinf(6.283185307f * hz * (float)i / 16000.0f);
            sound_pcm_stream.data[i & SOUND_PCM_RING_MASK] = test_ulaw_encode(x);
        }
        sound_pcm_stream.sample_rate_hz = 16000u;
        sound_pcm_stream.generation = 10u + f_idx;
        sound_pcm_stream.seek_pos = 0u;
        sound_pcm_stream.read_pos = 0u;
        sound_pcm_stream.write_pos = 2400u;
        sound_pcm_stream.amplitude_a = 1.5f;
        sound_pcm_stream.flags = SOUND_PCM_FLAG_ACTIVE | SOUND_PCM_FLAG_SPLIT_AXIS;

        HighFrequencyInjection pcm_hfi = {0};
        float rms_d = 0.0f, rms_q = 0.0f, rms_sum = 0.0f;
        unsigned count = 0;
        for (unsigned k = 0; k < 2400u; ++k) {
            float id_s = 0.0f, iq_s = 0.0f, vd_s = 0.0f, vq_s = 0.0f;
            sound_pcm_step_axes(
                &pcm_hfi, 50e-6f, 5.0f, 0.00025f, 0.00035f, 24.0f, &id_s, &iq_s, &vd_s, &vq_s);
            assert(isfinite(id_s) && isfinite(iq_s) && isfinite(vd_s) && isfinite(vq_s));
            if (k >= 600u) {
                rms_d += id_s * id_s;
                rms_q += iq_s * iq_s;
                rms_sum += (id_s + iq_s) * (id_s + iq_s);
                ++count;
            }
        }
        rms_d = sqrtf(rms_d / (float)count);
        rms_q = sqrtf(rms_q / (float)count);
        rms_sum = sqrtf(rms_sum / (float)count);
        if (f_idx == 0) {
            assert(rms_q > rms_d * 2.8f);
        } else if (f_idx == 1) {
            assert(rms_d > 0.25f && rms_q > 0.25f);
            assert(rms_sum > rms_d * 1.6f);
        } else {
            assert(rms_d > rms_q * 4.0f);
        }
    }
    sound_pcm_stream.flags = 0u;
}

static void test_sound_bounds_clamp_without_command_bad(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 100,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 4.0f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.0004f,
                .inductance_q_h = 0.0004f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    box.values[10] = 1.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(8u | (40u << 8) | (60u << 16));
    box.values[13] = 0.75f;
    box.values[14] = 9.5f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 2000u);
    assert(cmd.valid && !host.command_bad);
    assert(fabsf(cmd.sound.peak_a - 4.0f) < 1e-5f);

    box.values[10] = 2.0f;
    box.values[11] = 14081000.0f;
    box.values[12] = (float)(60u | (SOUND_DRUM_KICK << 6));
    box.values[13] = (float)(20u << 8);
    box.values[14] = 8.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 3000u);
    assert(cmd.valid && !host.command_bad);
    assert(fabsf(cmd.sound.drum.peak_a - 4.0f) < 1e-5f);

    box.values[10] = 3.0f;
    box.values[11] = 13977066.0f;
    box.values[12] = 6000.0f;
    box.values[13] = 7.0f;
    box.values[14] = 80000.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 4000u);
    assert(cmd.valid && !host.command_bad);
    assert(cmd.sound.frequency_hz == 0.0f && cmd.sound.amplitude_a == 0.0f);

    box.values[10] = 4.0f;
    box.values[11] = 13977066.0f;
    box.values[12] = 440.0f;
    box.values[13] = 7.0f;
    box.values[14] = 80000.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 5000u);
    assert(cmd.valid && !host.command_bad);
    assert(fabsf(cmd.sound.amplitude_a - 4.0f) < 1e-5f);
}

static void test_pcm_over_pdo_decode_and_stop(void) {
    sound_pcm_stream_init();
    HostState host = {0};
    HostMailbox box = {0};
    host_init(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current =
            {
                .kp_d = 1.0f,
                .kp_q = 1.0f,
                .ki = 10.0f,
                .current_limit_a = 8.0f,
                .resistance_ohm = 0.5f,
                .inductance_d_h = 0.0004f,
                .inductance_q_h = 0.0004f,
                .flux_wb = 0.01f,
            },
    };
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    uint8_t samples[24];
    for (unsigned i = 0; i < 24u; ++i)
        samples[i] = (uint8_t)(i < 4u ? 0xffu : (0x80u + (i * 5u) % 120u));
    const uint32_t hdr = 24u | (1u << 5) | (0u << 6) | (2500u << 8) | (7u << 24);
    uint32_t raw[6];
    for (unsigned w = 0; w < 6u; ++w) {
        raw[w] = (uint32_t)samples[w * 4u + 0u] | ((uint32_t)samples[w * 4u + 1u] << 8) |
                 ((uint32_t)samples[w * 4u + 2u] << 16) | ((uint32_t)samples[w * 4u + 3u] << 24);
    }
    memcpy(&box.values[6], &raw[0], 4);
    memcpy(&box.values[7], &raw[1], 4);
    memcpy(&box.values[8], &raw[2], 4);
    memcpy(&box.values[9], &raw[3], 4);
    box.values[10] = 1.0f;
    box.values[11] = SOUND_PCM_PDO_MAGIC_BASE + 2.0f;
    memcpy(&box.values[12], &hdr, 4);
    memcpy(&box.values[13], &raw[4], 4);
    memcpy(&box.values[14], &raw[5], 4);
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 3000u);
    assert(cmd.valid && !host.command_bad);
    assert(host.sound_pcm_owned);
    assert((sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u);
    assert((sound_pcm_stream.flags & SOUND_PCM_FLAG_SPLIT_AXIS) != 0u);
    assert(sound_pcm_stream.generation == 7u);
    assert(sound_pcm_stream.sample_rate_hz == 16000u);
    assert(sound_pcm_stream.write_pos == 24u);
    assert(fabsf(sound_pcm_stream.amplitude_a - 2.5f) < 1e-4f);
    for (unsigned i = 0; i < 24u; ++i)
        assert(sound_pcm_stream.data[i] == samples[i]);

    cmd = send_mailbox(&host, &box, &cfg, &out, 3500u);
    assert(cmd.valid && sound_pcm_stream.write_pos == 24u);

    box.values[10] = 2.0f;
    cmd = send_mailbox(&host, &box, &cfg, &out, 4000u);
    assert(cmd.valid && sound_pcm_stream.write_pos == 48u);

    HighFrequencyInjection hfi = {0};
    float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
    float max_abs = 0.0f;
    for (unsigned k = 0; k < 40u; ++k) {
        sound_pcm_step_axes(
            &hfi, 50e-6f, 8.0f, 0.0004f, 0.0004f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
        const float mag = fabsf(out_d) + fabsf(out_q);
        if (mag > max_abs)
            max_abs = mag;
    }
    assert(max_abs > 0.01f);
    assert(sound_pcm_stream.read_pos > 0u);

    box.controlword = 0x06u;
    cmd = send_mailbox(&host, &box, &cfg, &out, 5000u);
    assert(cmd.valid && !cmd.enable);
    assert(!host.sound_pcm_owned);
    assert((sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) == 0u);
}

static void test_pcm_fadeout_and_restart_generation_race(void) {
    uint8_t samples[24];
    for (unsigned i = 0; i < 24u; ++i)
        samples[i] = (uint8_t)(0x85u + i * 3u);
    sound_pcm_stream_init();
    sound_pcm_push_pdo(16000u, SOUND_PCM_FLAG_ACTIVE, 1u, 2.0f, samples, 24u);
    sound_pcm_push_pdo(16000u, SOUND_PCM_FLAG_ACTIVE, 1u, 2.0f, samples, 24u);
    assert(sound_pcm_stream.write_pos == 48u);

    HighFrequencyInjection hfi = {0};
    float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
    for (unsigned k = 0; k < 20u; ++k)
        sound_pcm_step_axes(
            &hfi, 50e-6f, 8.0f, 0.0004f, 0.0004f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
    assert(hfi.pcm.read_pos > 0u && hfi.pcm.fade_gain > 0.05f);

    sound_pcm_stop_pdo();
    sound_pcm_stream.read_pos = sound_pcm_stream.write_pos;
    sound_pcm_step_axes(&hfi, 50e-6f, 8.0f, 0.0004f, 0.0004f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
    assert(hfi.pcm.fade_gain > 0.0f);
    assert(sound_pcm_stream.read_pos == 48u);

    sound_pcm_push_pdo(16000u, SOUND_PCM_FLAG_ACTIVE, 1u, 2.0f, samples, 24u);
    assert(sound_pcm_stream.write_pos == 24u && sound_pcm_stream.read_pos == 0u);
    for (unsigned k = 0; k < 10u; ++k)
        sound_pcm_step_axes(
            &hfi, 50e-6f, 8.0f, 0.0004f, 0.0004f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
    assert(sound_pcm_stream.read_pos > 0u && sound_pcm_stream.read_pos <= 24u);
    sound_pcm_push_pdo(16000u, SOUND_PCM_FLAG_ACTIVE, 1u, 2.0f, samples, 24u);
    assert(sound_pcm_stream.write_pos == 48u);
}

int main(void) {
    test_atomic_chord_decode();
    test_dynamic_harmonics_eq_and_tail_pool();
    test_soft_limiter_loudness_and_inductance_feedforward();
    test_drum_decode_synth_and_sidechain_ducking();
    test_chord_without_settings_never_falls_back_to_current_limit();
    test_split_axis_midi_and_pcm_crossover();
    test_sound_bounds_clamp_without_command_bad();
    test_pcm_over_pdo_decode_and_stop();
    test_pcm_fadeout_and_restart_generation_race();
    puts("test_sound_injection: PASS");
    return 0;
}
