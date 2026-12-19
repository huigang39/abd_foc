#include "current_controller.h"
#include "high_frequency_injection.h"
#include "host.h"
#include "sound.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static uint32_t pack_voice(uint32_t pitch, uint32_t amp6, uint32_t gen3, uint32_t role2) {
    return (pitch & 0x7fu) | ((amp6 & 0x3fu) << 7) | ((gen3 & 0x7u) << 13) | ((role2 & 0x3u) << 16);
}

static DriveCommand send_mailbox(HostState *host, HostMailbox *box, const DriveConfig *cfg,
                                 const DriveOutput *out, uint32_t now_us) {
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
    host_init_checked(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current = {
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

    /* Establish session and transition CiA-402 to Operation Enabled (0x00 -> 0x06 -> 0x07 -> 0x0F). */
    const uint16_t seq_ctrl[4] = {0x00u, 0x06u, 0x07u, 0x0fu};
    for (unsigned i = 0; i < 4; ++i) {
        box.controlword = seq_ctrl[i];
        (void)send_mailbox(&host, &box, &cfg, &out, 1000u + i * 200u);
    }

    /* Send settings frame (ADSR + peak 2.0 A). */
    box.values[10] = 1.0f;
    box.values[11] = 14070000.0f;
    box.values[12] = (float)(8u | (40u << 8) | (60u << 16));
    box.values[13] = 0.75f;
    box.values[14] = 2.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 2000);
    assert(cmd.valid && cmd.enable);
    assert(cmd.sound.polyphonic);
    assert(fabsf(cmd.sound.peak_a - 2.0f) < 1e-5f);

    /* Send atomic 4-voice chord: C3(48, bass), E4(64, harmony), G4(67, harmony), A5(81, melody). */
    const uint32_t v0 = pack_voice(48, 40, 1, SOUND_ROLE_BASS);
    const uint32_t v1 = pack_voice(64, 32, 2, SOUND_ROLE_HARMONY);
    const uint32_t v2 = pack_voice(67, 32, 3, SOUND_ROLE_HARMONY);
    const uint32_t v3 = pack_voice(81, 56, 4, SOUND_ROLE_MELODY);
    const uint32_t w0 = v0 | ((v1 & 0x3fu) << 18);
    const uint32_t w1 = (v1 >> 6) | ((v2 & 0xfffu) << 12);
    const uint32_t w2 = (v2 >> 12) | (v3 << 6);

    box.values[10] = 2.0f;
    /* injection = 2 (d-axis + harmonics), lease_code = 40 (80 ms). */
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
    /* A5 (MIDI 81) = 880 Hz; C3 (MIDI 48) ~= 130.813 Hz. */
    assert(fabsf(cmd.sound.voices[3].frequency_hz - 880.0f) < 0.05f);
    assert(fabsf(cmd.sound.voices[0].frequency_hz - 130.8128f) < 0.05f);
    assert(cmd.sound.voices[3].amplitude_a > cmd.sound.voices[1].amplitude_a);
}

static void test_dynamic_harmonics_eq_and_tail_pool(void) {
    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    SoundReference ref = {
        .polyphonic = true,
        .injection = 2u, /* d-axis + dynamic harmonics */
        .attack_s = 0.004f,
        .decay_s = 0.04f,
        .sustain = 0.8f,
        .release_s = 0.06f,
        .peak_a = 2.0f,
    };
    ref.voices[0] = (SoundVoiceReference){
        .frequency_hz = 130.81f, .amplitude_a = 1.0f,
        .received_us = 0, .duration_us = 100000u, .note_id = 1, .role = SOUND_ROLE_BASS};
    ref.voices[1] = (SoundVoiceReference){
        .frequency_hz = 1760.0f, .amplitude_a = 1.0f,
        .received_us = 0, .duration_us = 100000u, .note_id = 2, .role = SOUND_ROLE_MELODY};

    /* Advance 10 ms so envelopes reach full level. */
    uint32_t now_us = 1000;
    for (unsigned step = 0; step < 10; ++step, now_us += 1000)
        sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, 5.0f);

    /* Low bass note gets 2nd, 3rd, and 5th harmonics; high melody stays pure sine. */
    assert(frame.voices[0].second > 0.30f);
    assert(frame.voices[0].third > 0.20f);
    assert(frame.voices[0].fifth >= 0.079f);
    assert(frame.voices[1].second == 0.0f);
    assert(frame.voices[1].third == 0.0f);
    assert(frame.voices[1].fifth == 0.0f);
    assert(frame.voices[1].omega_rad_s > 10000.0f);

    /* Switch both voices to new notes: previous notes must move to dedicated release tail pool. */
    ref.voices[0] = (SoundVoiceReference){
        .frequency_hz = 164.81f, .amplitude_a = 1.0f,
        .received_us = now_us, .duration_us = 100000u, .note_id = 11, .role = SOUND_ROLE_BASS};
    ref.voices[1] = (SoundVoiceReference){
        .frequency_hz = 1975.53f, .amplitude_a = 1.0f,
        .received_us = now_us, .duration_us = 100000u, .note_id = 12, .role = SOUND_ROLE_MELODY};
    sound_prepare(&synth, &frame, &ref, now_us, 1000u, 50u, 5.0f);

    unsigned active_tails = 0;
    for (unsigned j = 0; j < SOUND_TAIL_COUNT; ++j) {
        if (frame.voices[SOUND_VOICE_COUNT + j].amplitude_a > 0.0f) {
            assert(frame.voices[SOUND_VOICE_COUNT + j].handoff_source < SOUND_VOICE_COUNT);
            ++active_tails;
        }
    }
    assert(active_tails == 2u);

    /* Tails should still be smoothly decaying at +20 ms (far longer than legacy 5 ms click tail). */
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

    /* RMS-aware gain allows sum of individual amplitudes to exceed 1.0 A while staying musical. */
    float amp_sum = 0.0f;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
        amp_sum += frame.voices[i].amplitude_a;
    assert(amp_sum > 1.25f * limit_a);

    /* Run current loop HFI with inductance feedforward and verify strict soft-limit bounds. */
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
        float ff_v = 0.0f;
        const float i_out = high_frequency_injection_step_with_feedforward(
            &hfi, &frame, sample_us, limit_a, inductance_h, voltage_limit_v, &ff_v);
        assert(isfinite(i_out) && isfinite(ff_v));
        assert(fabsf(i_out) < limit_a);
        assert(fabsf(ff_v) <= 0.45f * voltage_limit_v + 1e-4f);
        if (fabsf(i_out) > max_abs_i) max_abs_i = fabsf(i_out);
        if (fabsf(ff_v) > max_abs_v) max_abs_v = fabsf(ff_v);
    }
    assert(max_abs_i > 0.55f * limit_a);
    assert(max_abs_v > 0.25f);

    /* Verify current_controller_step_with_feedforward adds extra_vd_ff_v cleanly. */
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
    assert(current_controller_step_with_speed(
        &cc_cfg, &st_base, phase_a, 0.0f, 0.0f, 0.0f, 0.0f, 24.0f, 50e-6f, &out_base));
    assert(current_controller_step_with_feedforward(
        &cc_cfg, &st_ff, phase_a, 0.0f, 0.0f, 0.0f, 0.0f, 3.5f, 0.0f, 24.0f, 50e-6f, &out_ff));
    assert(fabsf((out_ff.alpha_v - out_base.alpha_v) - 3.5f) < 1e-4f);
}

static void test_drum_decode_synth_and_sidechain_ducking(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init_checked(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 50,
        .current_divider = 1,
        .current = {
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

    /* Send settings + chord first so 4 voices are active. */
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

    /* Send multi-drum trigger frame: Kick(60) + Snare(50) + ClosedHat(45) + Rimshot(40) + 30% duck. */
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
    /* Active chord voices must remain intact after drum trigger frame. */
    assert(cmd.sound.voices[0].amplitude_a > 0.5f);
    assert(cmd.sound.drum.sequence == 1u);
    assert(cmd.sound.drum.kick_kind == SOUND_DRUM_KICK && cmd.sound.drum.kick_amp6 == 60u);
    assert(cmd.sound.drum.snare_kind == SOUND_DRUM_SNARE && cmd.sound.drum.snare_amp6 == 50u);
    assert(cmd.sound.drum.hat_kind == SOUND_DRUM_HAT_CLOSED && cmd.sound.drum.hat_amp6 == 45u);
    assert(cmd.sound.drum.tom_kind == SOUND_DRUM_RIMSHOT && cmd.sound.drum.tom_amp6 == 40u);
    assert(cmd.sound.drum.duck_pct == 30u);

    /* Run synthesis + current-loop drum engine and check ducking, output bounds, and recovery. */
    SoundSynthesis synth = {0};
    SoundFrame frame = {0};
    HighFrequencyInjection hfi = {0};
    uint32_t now_us = 4000u;
    sound_prepare(&synth, &frame, &cmd.sound, now_us, 1000u, 50u, 2.0f);
    float ff_v = 0.0f;
    float i0 = high_frequency_injection_step_with_feedforward(
        &hfi, &frame, now_us, 2.0f, 0.0004f, 24.0f, &ff_v);
    assert(isfinite(i0) && fabsf(i0) < 2.0f);
    assert(hfi.drum.duck_gain < 0.78f);

    float max_abs_i = fabsf(i0);
    for (unsigned k = 1; k < 1600; ++k) {
        if ((k % 20u) == 0u) {
            now_us += 1000u;
            sound_prepare(&synth, &frame, &cmd.sound, now_us, 1000u, 50u, 2.0f);
        }
        const float i_out = high_frequency_injection_step_with_feedforward(
            &hfi, &frame, now_us + (k % 20u) * 50u, 2.0f, 0.0004f, 24.0f, &ff_v);
        assert(isfinite(i_out) && isfinite(ff_v));
        assert(fabsf(i_out) < 2.0f);
        if (fabsf(i_out) > max_abs_i) max_abs_i = fabsf(i_out);
    }
    assert(max_abs_i > 0.35f);
    assert(hfi.drum.duck_gain > 0.99f);
}

static void test_chord_without_settings_never_falls_back_to_current_limit(void) {
    HostState host = {0};
    HostMailbox box = {0};
    host_init_checked(&host, &box);
    DriveConfig cfg = {
        .supported_modes = CONTROL_MODE_ALL,
        .sample_period_us = 40,
        .current_divider = 1,
        .current = {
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

    /* Send chord frame BEFORE sound_settings (simulating settings lost during enable transition). */
    box.values[10] = 1.0f;
    box.values[11] = 14080000.0f + (float)(0u | (40u << 2));
    box.values[12] = (float)pack_voice(76, 63, 1, SOUND_ROLE_MELODY);
    box.values[13] = 0.0f;
    box.values[14] = 0.0f;
    DriveCommand cmd = send_mailbox(&host, &box, &cfg, &out, 2000u);
    assert(cmd.valid && cmd.enable);
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
        assert(cmd.sound.voices[i].amplitude_a == 0.0f);

    /* Even after a drum frame arrives, chord still must NOT use current_limit_a (33.2 A)! */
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

    /* Once sound_settings establishes peak_a = 0.3287 A, chord decodes to <= 0.33 A. */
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

int main(void) {
    test_atomic_chord_decode();
    test_dynamic_harmonics_eq_and_tail_pool();
    test_soft_limiter_loudness_and_inductance_feedforward();
    test_drum_decode_synth_and_sidechain_ducking();
    test_chord_without_settings_never_falls_back_to_current_limit();
    puts("test_sound_injection: PASS");
    return 0;
}
