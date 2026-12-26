#include "current_controller.h"
#include "flux_observer.h"
#include "hfi_observer.h"
#include "sensorless_drive.h"
#include "sliding_mode_observer.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    float r_ohm, ld_h, lq_h, flux_wb, sat_per_a;
    float theta_rad, omega_rad_s;
    float id_a, iq_a;
    float v_alpha_q[4], v_beta_q[4];
    uint8_t delay_samples;
    uint32_t noise_rng;
    float noise_a;
} MotorPlant;

static float plant_angle_difference(float angle) {
    return remainderf(angle, 6.28318530717958647692f);
}

static float plant_noise(MotorPlant *p) {
    if (p->noise_a <= 0.0f)
        return 0.0f;
    uint32_t x = p->noise_rng ? p->noise_rng : 0x13579bdfu;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    p->noise_rng = x;
    return ((float)(int32_t)x * (1.0f / 2147483648.0f)) * p->noise_a;
}

static void plant_measure(MotorPlant *p, float *alpha_a, float *beta_a) {
    const float c = cosf(p->theta_rad), s = sinf(p->theta_rad);
    *alpha_a = c * p->id_a - s * p->iq_a + plant_noise(p);
    *beta_a = s * p->id_a + c * p->iq_a + plant_noise(p);
}

static void plant_step(MotorPlant *p, float cmd_alpha_v, float cmd_beta_v, float dt) {
    const uint8_t d = p->delay_samples > 0u ? p->delay_samples : 1u;
    float applied_alpha = cmd_alpha_v, applied_beta = cmd_beta_v;
    if (d > 1u) {
        applied_alpha = p->v_alpha_q[0];
        applied_beta = p->v_beta_q[0];
        for (uint8_t i = 0u; i + 1u < d - 1u; ++i) {
            p->v_alpha_q[i] = p->v_alpha_q[i + 1u];
            p->v_beta_q[i] = p->v_beta_q[i + 1u];
        }
        p->v_alpha_q[d - 2u] = cmd_alpha_v;
        p->v_beta_q[d - 2u] = cmd_beta_v;
    }

    const unsigned substeps = 4u;
    const float sub_dt = dt / (float)substeps;
    for (unsigned s = 0u; s < substeps; ++s) {
        const float c = cosf(p->theta_rad), sn = sinf(p->theta_rad);
        const float vd = c * applied_alpha + sn * applied_beta;
        const float vq = -sn * applied_alpha + c * applied_beta;
        const float sat = fmaxf(0.5f, fminf(1.5f, 1.0f + p->sat_per_a * p->id_a));
        const float ld_eff = p->ld_h / sat;
        const float did = (vd - p->r_ohm * p->id_a + p->omega_rad_s * p->lq_h * p->iq_a) / ld_eff;
        const float diq =
            (vq - p->r_ohm * p->iq_a - p->omega_rad_s * (ld_eff * p->id_a + p->flux_wb)) / p->lq_h;
        p->id_a += did * sub_dt;
        p->iq_a += diq * sub_dt;
        p->theta_rad = plant_angle_difference(p->theta_rad + p->omega_rad_s * sub_dt);
    }
}

static CurrentControllerConfig make_pi(const MotorPlant *p, float bw_hz) {
    const float w = 6.283185307f * bw_hz;
    return (CurrentControllerConfig){.kp_d = w * p->ld_h,
                                     .kp_q = w * p->lq_h,
                                     .ki = w * p->r_ohm,
                                     .resistance_ohm = p->r_ohm,
                                     .inductance_d_h = p->ld_h,
                                     .inductance_q_h = p->lq_h,
                                     .flux_wb = p->flux_wb,
                                     .current_limit_a = 30.0f,
                                     .angle_delay_cycles = 0.0f,
                                     .feedforward = true};
}

static void test_validation_and_limits(void) {
    HfiObserverConfig cfg = {.frequency_hz = 10000.0f,
                             .voltage_v = 1.0f,
                             .bandwidth_hz = 20.0f,
                             .signal_floor_a = 0.003f,
                             .polarity_current_a = 1.0f,
                             .polarity_contrast = 0.02f,
                             .lock_us = 50000u,
                             .timeout_us = 2000000u,
                             .inverse_saliency = false};
    assert(hfi_observer_validate(&cfg, 50e-6f));
    cfg.frequency_hz = 5000.0f;
    assert(hfi_observer_validate(&cfg, 50e-6f));
    cfg.frequency_hz = 2000.0f;
    assert(hfi_observer_validate(&cfg, 50e-6f));
    cfg.frequency_hz = 10500.0f;
    assert(!hfi_observer_validate(&cfg, 50e-6f));
    cfg.frequency_hz = 400.0f;
    assert(!hfi_observer_validate(&cfg, 50e-6f));
}

static void run_lock_scenario(const MotorPlant *init_plant,
                              float freq_hz,
                              float voltage_v,
                              bool inverse_saliency,
                              float hold_iq_a) {
    MotorPlant plant = *init_plant;
    const float dt = 50e-6f;
    const uint32_t dt_us = 50u;
    const CurrentControllerConfig pi_cfg = make_pi(&plant, 400.0f);
    CurrentControllerState pi_state = {0};
    const HfiObserverConfig cfg = {.frequency_hz = freq_hz,
                                   .voltage_v = voltage_v,
                                   .bandwidth_hz = 25.0f,
                                   .signal_floor_a = 0.003f,
                                   .polarity_current_a = 1.5f,
                                   .polarity_contrast = 0.03f,
                                   .lock_us = 50000u,
                                   .timeout_us = 1500000u,
                                   .inverse_saliency = inverse_saliency};
    HfiObserverState state = {0};
    HfiObserverOutput out = {0};

    bool acquired = false;
    for (unsigned step = 0u; step < 12000u; ++step) {
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        assert(hfi_observer_step(&cfg, &state, alpha, beta, dt_us, &out));
        const float id_ref = out.bias_a;
        const float iq_ref = out.valid ? hold_iq_a : 0.0f;
        const float phase_fund[3] = {
            out.fundamental_alpha_a,
            -0.5f * out.fundamental_alpha_a + 0.8660254037844386f * out.fundamental_beta_a,
            -0.5f * out.fundamental_alpha_a - 0.8660254037844386f * out.fundamental_beta_a};
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase_fund,
                                                     out.angle_rad,
                                                     out.valid ? out.velocity_rad_s : 0.0f,
                                                     id_ref,
                                                     iq_ref,
                                                     24.0f,
                                                     dt,
                                                     &pi_out));
        plant_step(&plant, pi_out.alpha_v + out.alpha_v, pi_out.beta_v + out.beta_v, dt);
        if (out.valid)
            acquired = true;
    }
    assert(acquired);
    assert(state.delay_samples == init_plant->delay_samples);
    const float err = fabsf(plant_angle_difference(out.angle_rad - plant.theta_rad));
    assert(err < 0.06f);
    if (hold_iq_a > 0.0f) {
        assert(fabsf(plant.iq_a - hold_iq_a) < 0.5f);
    }
}

static void test_10khz_lock_polarity_and_load_hold(void) {
    const float angles[] = {0.0f, 1.5707963f, -1.5707963f, 3.1415926f, 2.3f};
    for (uint8_t delay = 1u; delay <= 2u; ++delay) {
        for (unsigned i = 0u; i < sizeof(angles) / sizeof(angles[0]); ++i) {
            MotorPlant p = {.r_ohm = 0.15f,
                            .ld_h = 175.5e-6f,
                            .lq_h = 189.0e-6f,
                            .flux_wb = 0.008f,
                            .sat_per_a = 0.06f,
                            .theta_rad = angles[i],
                            .omega_rad_s = 0.0f,
                            .delay_samples = delay,
                            .noise_a = 0.001f};
            run_lock_scenario(&p, 10000.0f, 1.5f, false, 8.0f);
        }
    }
}

static void test_inverse_saliency(void) {
    MotorPlant p = {.r_ohm = 0.15f,
                    .ld_h = 220.0e-6f,
                    .lq_h = 180.0e-6f,
                    .flux_wb = 0.008f,
                    .sat_per_a = 0.06f,
                    .theta_rad = 1.9f,
                    .omega_rad_s = 0.0f,
                    .delay_samples = 2u,
                    .noise_a = 0.001f};
    run_lock_scenario(&p, 10000.0f, 1.5f, true, 5.0f);
}

static void test_adaptive_amplitude_and_spread_spectrum(void) {
    MotorPlant plant = {.r_ohm = 0.025f,
                        .ld_h = 18.0e-6f,
                        .lq_h = 22.0e-6f,
                        .flux_wb = 0.0062f,
                        .sat_per_a = 0.05f,
                        .theta_rad = 0.8f,
                        .omega_rad_s = 0.0f,
                        .delay_samples = 2u,
                        .noise_a = 0.002f};
    const float dt = 50e-6f;
    const CurrentControllerConfig pi_cfg = make_pi(&plant, 400.0f);
    CurrentControllerState pi_state = {0};
    const HfiObserverConfig cfg = {.frequency_hz = 10000.0f,
                                   .voltage_v = 1.0f,
                                   .bandwidth_hz = 25.0f,
                                   .signal_floor_a = 0.003f,
                                   .polarity_current_a = 1.5f,
                                   .polarity_contrast = 0.03f,
                                   .lock_us = 50000u,
                                   .timeout_us = 1500000u,
                                   .inverse_saliency = false};
    HfiObserverState state = {0};
    HfiObserverOutput out = {0};

    float sum_v_alpha = 0.0f, sum_v_beta = 0.0f;
    float sum_tone = 0.0f, sum_v2 = 0.0f;
    unsigned stat_samples = 0u;
    for (unsigned step = 0u; step < 20000u; ++step) {
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        assert(hfi_observer_step(&cfg, &state, alpha, beta, 50u, &out));
        const float iq_ref = out.valid ? 6.0f : 0.0f;
        const float phase_fund[3] = {
            out.fundamental_alpha_a,
            -0.5f * out.fundamental_alpha_a + 0.8660254037844386f * out.fundamental_beta_a,
            -0.5f * out.fundamental_alpha_a - 0.8660254037844386f * out.fundamental_beta_a};
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase_fund,
                                                     out.angle_rad,
                                                     out.valid ? out.velocity_rad_s : 0.0f,
                                                     out.bias_a,
                                                     iq_ref,
                                                     24.0f,
                                                     dt,
                                                     &pi_out));
        plant_step(&plant, pi_out.alpha_v + out.alpha_v, pi_out.beta_v + out.beta_v, dt);

        if (step >= 12000u && step < 19000u) {
            const float c = cosf(out.angle_rad), s = sinf(out.angle_rad);
            const float vd_inj = c * out.alpha_v + s * out.beta_v;
            const float alt = (step & 1u) ? -1.0f : 1.0f;
            sum_v_alpha += out.alpha_v;
            sum_v_beta += out.beta_v;
            sum_tone += vd_inj * alt;
            sum_v2 += vd_inj * vd_inj;
            ++stat_samples;
        }
    }
    assert(out.valid);
    assert(fabsf(plant_angle_difference(out.angle_rad - plant.theta_rad)) < 0.05f);
    assert(state.amp_gain < 0.45f);
    assert(fabsf(sum_v_alpha / (float)stat_samples) < 0.005f);
    assert(fabsf(sum_v_beta / (float)stat_samples) < 0.005f);
    const float v_rms = sqrtf(sum_v2 / (float)stat_samples);
    const float tone_ratio = fabsf(sum_tone / (float)stat_samples) / fmaxf(v_rms, 1e-6f);
    assert(tone_ratio < 0.25f);

    plant.theta_rad = plant_angle_difference(plant.theta_rad + 0.30f);
    float peak_boost = state.amp_gain;
    for (unsigned step = 0u; step < 4000u; ++step) {
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        assert(hfi_observer_step(&cfg, &state, alpha, beta, 50u, &out));
        if (state.amp_gain > peak_boost)
            peak_boost = state.amp_gain;
        const float phase_fund[3] = {
            out.fundamental_alpha_a,
            -0.5f * out.fundamental_alpha_a + 0.8660254037844386f * out.fundamental_beta_a,
            -0.5f * out.fundamental_alpha_a - 0.8660254037844386f * out.fundamental_beta_a};
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase_fund,
                                                     out.angle_rad,
                                                     out.velocity_rad_s,
                                                     out.bias_a,
                                                     6.0f,
                                                     24.0f,
                                                     dt,
                                                     &pi_out));
        plant_step(&plant, pi_out.alpha_v + out.alpha_v, pi_out.beta_v + out.beta_v, dt);
    }
    assert(peak_boost > 0.70f);
    assert(fabsf(plant_angle_difference(out.angle_rad - plant.theta_rad)) < 0.05f);
}

static void test_legacy_2khz_and_sensorless_handoff(void) {
    MotorPlant legacy = {.r_ohm = 0.15f,
                         .ld_h = 175.5e-6f,
                         .lq_h = 189.0e-6f,
                         .flux_wb = 0.008f,
                         .sat_per_a = 0.06f,
                         .theta_rad = -0.9f,
                         .omega_rad_s = 0.0f,
                         .delay_samples = 1u,
                         .noise_a = 0.001f};
    run_lock_scenario(&legacy, 2000.0f, 1.0f, false, 4.0f);

    MotorPlant plant = {.r_ohm = 0.15f,
                        .ld_h = 175.5e-6f,
                        .lq_h = 189.0e-6f,
                        .flux_wb = 0.008f,
                        .sat_per_a = 0.06f,
                        .theta_rad = 1.1f,
                        .omega_rad_s = 0.0f,
                        .delay_samples = 2u,
                        .noise_a = 0.001f};
    const float dt = 50e-6f;
    const CurrentControllerConfig pi_cfg = make_pi(&plant, 400.0f);
    CurrentControllerState pi_state = {0};
    const SensorlessConfig scfg = {.source = 1u,
                                   .startup = 1u,
                                   .current_a = 2.0f,
                                   .switch_rad_s = 80.0f,
                                   .acceleration_rad_s2 = 300.0f,
                                   .blend_s = 0.2f,
                                   .lock_us = 50000u,
                                   .timeout_us = 2000000u,
                                   .hfi = {.frequency_hz = 10000.0f,
                                           .voltage_v = 1.5f,
                                           .bandwidth_hz = 25.0f,
                                           .signal_floor_a = 0.003f,
                                           .polarity_current_a = 1.5f,
                                           .polarity_contrast = 0.03f,
                                           .lock_us = 50000u,
                                           .timeout_us = 1500000u,
                                           .inverse_saliency = false}};
    SensorlessState sstate = {0};

    bool reached_high = false;
    bool reentered_low = false;
    for (unsigned step = 0u; step < 36000u; ++step) {
        float target_w = 0.0f;
        if (step >= 8000u && step < 22000u) {
            target_w = 120.0f;
            plant.omega_rad_s = fminf(120.0f, plant.omega_rad_s + 400.0f * dt);
        } else if (step >= 22000u) {
            target_w = 0.0f;
            plant.omega_rad_s = fmaxf(0.0f, plant.omega_rad_s - 200.0f * dt);
        }
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        const RotorObserverFeedback obs = {.angle_rad = plant.theta_rad,
                                           .velocity_rad_s = plant.omega_rad_s,
                                           .valid = fabsf(plant.omega_rad_s) >= 40.0f};
        assert(sensorless_drive_step(&scfg, &sstate, obs, alpha, beta, target_w, 3.0f, 50u));
        const float *phase_in;
        float phase_raw[3] = {alpha,
                              -0.5f * alpha + 0.8660254037844386f * beta,
                              -0.5f * alpha - 0.8660254037844386f * beta};
        float phase_fund[3] = {sstate.output.hfi.fundamental_alpha_a,
                               -0.5f * sstate.output.hfi.fundamental_alpha_a +
                                   0.8660254037844386f * sstate.output.hfi.fundamental_beta_a,
                               -0.5f * sstate.output.hfi.fundamental_alpha_a -
                                   0.8660254037844386f * sstate.output.hfi.fundamental_beta_a};
        phase_in = sstate.hfi_active ? phase_fund : phase_raw;
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase_in,
                                                     sstate.output.angle_rad,
                                                     sstate.output.velocity_rad_s,
                                                     sstate.output.id_a,
                                                     sstate.output.iq_a,
                                                     24.0f,
                                                     dt,
                                                     &pi_out));
        plant_step(&plant,
                   pi_out.alpha_v + sstate.output.alpha_v,
                   pi_out.beta_v + sstate.output.beta_v,
                   dt);

        if (sstate.output.stage == 4u && !sstate.hfi_active) {
            assert(sstate.output.alpha_v == 0.0f && sstate.output.beta_v == 0.0f);
            reached_high = true;
        }
        if (reached_high && step > 30000u && sstate.hfi_active && sstate.output.stage == 2u) {
            reentered_low = true;
        }
    }
    assert(reached_high);
    assert(reentered_low);
    assert(sstate.hfi.probe_done && sstate.hfi.delay_samples == 2u);
    assert(fabsf(plant_angle_difference(sstate.output.angle_rad - plant.theta_rad)) < 0.06f);
}

static void test_low_saliency_motor(void) {
    MotorPlant p = {.r_ohm = 0.096f,
                    .ld_h = 89.6e-6f,
                    .lq_h = 93.2e-6f,
                    .flux_wb = 0.0061f,
                    .sat_per_a = 0.04f,
                    .theta_rad = -2.1f,
                    .omega_rad_s = 0.0f,
                    .delay_samples = 2u,
                    .noise_a = 0.001f};
    run_lock_scenario(&p, 10000.0f, 1.5f, false, 8.0f);
}

static void test_forced_if_locked_frame_handoff_and_downshift(void) {
    MotorPlant plant = {.r_ohm = 0.165f,
                        .ld_h = 63e-6f,
                        .lq_h = 98e-6f,
                        .flux_wb = 0.0027385f,
                        .sat_per_a = 0.04f,
                        .theta_rad = 0.4f,
                        .omega_rad_s = 0.0f,
                        .delay_samples = 2u,
                        .noise_a = 0.005f};
    const float dt = 50e-6f;
    const CurrentControllerConfig pi_cfg = make_pi(&plant, 400.0f);
    CurrentControllerState pi_state = {0};
    const FluxObserverConfig fcfg = {.resistance_ohm = plant.r_ohm,
                                     .inductance_d_h = plant.ld_h,
                                     .inductance_q_h = plant.lq_h,
                                     .magnet_flux_wb = plant.flux_wb,
                                     .drift_cutoff_hz = 1.0f,
                                     .pll_bandwidth_hz = 80.0f,
                                     .signal_floor_wb = 0.25f * plant.flux_wb,
                                     .valid_time_us = 100000u,
                                     .extraction = FLUX_EXTRACTION_PLL};
    FluxObserverState fstate = {0};
    FluxObserverOutput fout = {0};
    const SensorlessConfig scfg = {.source = 1u,
                                   .startup = 0u,
                                   .current_a = 2.0f,
                                   .switch_rad_s = 180.0f,
                                   .acceleration_rad_s2 = 300.0f,
                                   .blend_s = 0.25f,
                                   .lock_us = 50000u,
                                   .timeout_us = 5000000u};
    SensorlessState sstate = {0};
    float prev_va = 0.0f, prev_vb = 0.0f;
    bool reached_high = false, returned_low = false;
    float max_blend_err = 0.0f;
    for (unsigned step = 0u; step < 50000u; ++step) {
        const float t = (float)step * dt;
        const float target_w = t < 0.35f ? 0.0f : t < 1.5f ? 500.0f : 0.0f;
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        if (sstate.blend <= 0.0f && fabsf(sstate.low_velocity_rad_s) < 35.0f) {
            flux_observer_seed(&fcfg, &fstate, alpha, beta, sstate.output.angle_rad);
            fstate.velocity_rad_s = sstate.low_velocity_rad_s;
            fout = (FluxObserverOutput){0};
        } else {
            const FluxObserverInput fin = {alpha, beta, prev_va, prev_vb, 50u};
            assert(flux_observer_step(&fcfg, &fstate, &fin, &fout));
        }
        const RotorObserverFeedback obs = {fout.angle_rad, fout.velocity_rad_s, fout.valid};
        const float iq_cmd =
            sstate.output.stage >= 3u
                ? fmaxf(-6.0f, fminf(6.0f, 0.02f * (target_w - sstate.output.velocity_rad_s)))
                : 0.0f;
        assert(sensorless_drive_step(&scfg, &sstate, obs, alpha, beta, target_w, iq_cmd, 50u));
        const float phase[3] = {alpha,
                                -0.5f * alpha + 0.8660254037844386f * beta,
                                -0.5f * alpha - 0.8660254037844386f * beta};
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase,
                                                     sstate.output.angle_rad,
                                                     sstate.output.velocity_rad_s,
                                                     sstate.output.id_a,
                                                     sstate.output.iq_a,
                                                     24.0f,
                                                     dt,
                                                     &pi_out));
        prev_va = pi_out.alpha_v;
        prev_vb = pi_out.beta_v;
        plant_step(&plant, pi_out.alpha_v, pi_out.beta_v, dt);
        const float tau_e =
            1.5f * 7.0f *
            (plant.flux_wb * plant.iq_a + (plant.ld_h - plant.lq_h) * plant.id_a * plant.iq_a);
        plant.omega_rad_s += ((tau_e - 8e-5f * (plant.omega_rad_s / 7.0f)) / 8e-5f) * 7.0f * dt;
        if (sstate.output.stage == 3u) {
            const float e =
                fabsf(plant_angle_difference(sstate.output.angle_rad - plant.theta_rad));
            if (e > max_blend_err)
                max_blend_err = e;
        }
        if (sstate.output.stage == 4u)
            reached_high = true;
        if (reached_high && sstate.output.stage == 2u)
            returned_low = true;
    }
    assert(reached_high);
    assert(returned_low);
    assert(max_blend_err < 0.6f);
    assert(fabsf(plant.omega_rad_s) < 10.0f);
    assert(sstate.low_id_a < scfg.current_a * 0.5f);
}

static void test_smo_fast_direction_flip_on_reversal(void) {
    MotorPlant plant = {.r_ohm = 0.165f,
                        .ld_h = 63e-6f,
                        .lq_h = 98e-6f,
                        .flux_wb = 0.0027385f,
                        .sat_per_a = 0.0f,
                        .theta_rad = 0.2f,
                        .omega_rad_s = 500.0f,
                        .delay_samples = 1u,
                        .noise_a = 0.002f};
    const float dt = 50e-6f;
    const SlidingModeObserverConfig scfg = {.resistance_ohm = plant.r_ohm,
                                            .inductance_d_h = plant.ld_h,
                                            .inductance_q_h = plant.lq_h,
                                            .gain_v = 5.0f,
                                            .boundary_a = 0.05f,
                                            .emf_filter_hz = 500.0f,
                                            .pll_bandwidth_hz = 60.0f,
                                            .signal_floor_v = 0.1f,
                                            .valid_time_us = 100000u,
                                            .extraction = 0u};
    SlidingModeObserverState sstate = {0};
    SlidingModeObserverOutput sout = {0};
    assert(sliding_mode_observer_seed(&scfg, &sstate, 0.0f, 0.0f, plant.theta_rad, 500.0f));
    bool locked_pos = false, locked_neg = false;
    for (unsigned step = 0u; step < 8000u; ++step) {
        if (step >= 2000u)
            plant.omega_rad_s = fmaxf(-500.0f, plant.omega_rad_s - 6000.0f * dt);
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        const float c = cosf(plant.theta_rad), s = sinf(plant.theta_rad);
        const float vq = plant.omega_rad_s * plant.flux_wb;
        const float va = -s * vq, vb = c * vq;
        const SlidingModeObserverInput in = {alpha, beta, va, vb, 50u};
        assert(sliding_mode_observer_step(&scfg, &sstate, &in, &sout));
        plant_step(&plant, va, vb, dt);
        if (step < 2000u && sout.valid &&
            fabsf(plant_angle_difference(sout.angle_rad - plant.theta_rad)) < 0.15f)
            locked_pos = true;
        if (step > 4500u && sout.valid &&
            fabsf(plant_angle_difference(sout.angle_rad - plant.theta_rad)) < 0.15f)
            locked_neg = true;
    }
    assert(locked_pos);
    assert(locked_neg);
}

static void test_ultrasonic_20khz_continuous_and_ultra_low_speed(void) {
    MotorPlant plant = {.r_ohm = 0.165f,
                        .ld_h = 63e-6f,
                        .lq_h = 98e-6f,
                        .flux_wb = 0.0027385f,
                        .sat_per_a = 0.05f,
                        .theta_rad = 1.2f,
                        .omega_rad_s = 0.0733038f,
                        .delay_samples = 2u,
                        .noise_a = 0.015f};
    const float dt = 25e-6f;
    const CurrentControllerConfig pi_cfg = make_pi(&plant, 350.0f);
    CurrentControllerState pi_state = {0};
    const HfiObserverConfig cfg = {.frequency_hz = 20000.0f,
                                   .voltage_v = 2.5f,
                                   .bandwidth_hz = 25.0f,
                                   .signal_floor_a = 0.003f,
                                   .polarity_current_a = 2.0f,
                                   .polarity_contrast = 0.02f,
                                   .lock_us = 100000u,
                                   .timeout_us = 3000000u,
                                   .inverse_saliency = false};
    HfiObserverState state = {0};
    HfiObserverOutput out = {0};

    float max_err = 0.0f;
    float sum_v_alpha = 0.0f, sum_v_beta = 0.0f;
    unsigned steady = 0u;
    for (unsigned step = 0u; step < 40000u; ++step) {
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        assert(hfi_observer_step(&cfg, &state, alpha, beta, 25u, &out));
        const float phase_fund[3] = {
            out.fundamental_alpha_a,
            -0.5f * out.fundamental_alpha_a + 0.8660254037844386f * out.fundamental_beta_a,
            -0.5f * out.fundamental_alpha_a - 0.8660254037844386f * out.fundamental_beta_a};
        CurrentControllerOutput pi_out;
        assert(current_controller_step_with_velocity(&pi_cfg,
                                                     &pi_state,
                                                     phase_fund,
                                                     out.angle_rad,
                                                     out.valid ? out.velocity_rad_s : 0.0f,
                                                     out.bias_a,
                                                     out.valid ? 0.1f : 0.0f,
                                                     48.0f,
                                                     dt,
                                                     &pi_out));
        plant_step(&plant, pi_out.alpha_v + out.alpha_v, pi_out.beta_v + out.beta_v, dt);
        if (step >= 24000u) {
            const float e = fabsf(plant_angle_difference(out.angle_rad - plant.theta_rad));
            if (e > max_err)
                max_err = e;
            sum_v_alpha += out.alpha_v;
            sum_v_beta += out.beta_v;
            ++steady;
        }
    }
    assert(out.valid);
    assert(state.cont_sign != 0);
    assert(max_err < 0.05f);
    assert(fabsf(sum_v_alpha / (float)steady) < 0.005f);
    assert(fabsf(sum_v_beta / (float)steady) < 0.005f);

    for (unsigned step = 0u; step < 2000u; ++step) {
        const float gain = step < 1600u ? 1.0f - (float)step / 1600.0f : 0.0f;
        float alpha = 0.0f, beta = 0.0f;
        plant_measure(&plant, &alpha, &beta);
        hfi_observer_fadeout(
            &cfg, &state, plant.theta_rad, plant.omega_rad_s, alpha, beta, gain, 25u, &out);
        plant_step(&plant, out.alpha_v, out.beta_v, dt);
    }
    assert(state.cont_sign == 0);
    assert(out.alpha_v == 0.0f && out.beta_v == 0.0f);
    assert(fabsf(out.velocity_rad_s - plant.omega_rad_s) < 1.5f);
}

int main(void) {
    test_validation_and_limits();
    test_10khz_lock_polarity_and_load_hold();
    test_inverse_saliency();
    test_low_saliency_motor();
    test_adaptive_amplitude_and_spread_spectrum();
    test_legacy_2khz_and_sensorless_handoff();
    test_forced_if_locked_frame_handoff_and_downshift();
    test_smo_fast_direction_flip_on_reversal();
    test_ultrasonic_20khz_continuous_and_ultra_low_speed();
    return 0;
}
