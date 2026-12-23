#include "current_controller.h"
#include "hfi_observer.h"
#include "sensorless_drive.h"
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

int main(void) {
    test_validation_and_limits();
    test_10khz_lock_polarity_and_load_hold();
    test_inverse_saliency();
    test_low_saliency_motor();
    test_adaptive_amplitude_and_spread_spectrum();
    test_legacy_2khz_and_sensorless_handoff();
    return 0;
}
