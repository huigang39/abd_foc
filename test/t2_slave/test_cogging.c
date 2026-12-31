#include "calibration.h"
#include "cogging.h"
#include "cogging_identification.h"
#include "control.h"
#include "current_loop.h"
#include "drive.h"
#include "drive_state.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

#define TAU 6.28318530717958647692f

const DriveConfig project_config = {0};

static float synth_mech_cogging_a(double theta_m) {
    const float tm = (float)theta_m;
    return 0.07f * sinf(tm - 0.3f) + 0.14f * sinf(14.0f * tm + 0.45f) +
           0.09f * cosf(42.0f * tm - 0.25f);
}

static float synth_elec_cogging_a(float theta_e) {
    return 0.13f * sinf(2.0f * theta_e + 0.35f) + 0.08f * cosf(6.0f * theta_e - 0.2f);
}

static void test_lut_and_q15_roundtrip(void) {
    CoggingConfig bad = {.gain = -0.1f, .limit_a = 1.0f};
    assert(!cogging_validate(&bad));
    bad = (CoggingConfig){.gain = 1.0f, .limit_a = 0.0f};
    assert(!cogging_validate(&bad));
    bad = (CoggingConfig){.gain = 1.0f, .limit_a = 1.0f, .domain = 9u};
    assert(!cogging_validate(&bad));
    bad = (CoggingConfig){
        .gain = 1.0f, .limit_a = 1.0f, .domain = COGGING_DOMAIN_NONE, .valid = true};
    assert(!cogging_validate(&bad));

    CoggingConfig src = {
        .gain = 1.0f,
        .limit_a = 1.0f,
    };
    float src_map[COGGING_MAP_SIZE];
    float peak = 0.0f;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const double ph = (double)TAU * ((double)i + 0.5) / (double)COGGING_MAP_SIZE;
        src_map[i] = synth_mech_cogging_a(ph);
        if (fabsf(src_map[i]) > peak)
            peak = fabsf(src_map[i]);
    }
    cogging_quantize_map(&src, COGGING_DOMAIN_MECHANICAL, src_map);
    assert(cogging_validate(&src));

    uint8_t blob[COGGING_MAP_SIZE * 2u];
    float packed_scale = 0.0f;
    cogging_pack_q15(&src, blob, &packed_scale);
    assert(fabsf(packed_scale - peak) < 1e-6f);

    CoggingConfig dst = {.gain = 1.0f, .limit_a = 1.0f};
    assert(cogging_unpack_q15(&dst, COGGING_DOMAIN_MECHANICAL, packed_scale, blob));
    assert(dst.valid && dst.domain == COGGING_DOMAIN_MECHANICAL);
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        assert(dst.map_q15[i] == src.map_q15[i]);
        const float unpacked_a = (float)dst.map_q15[i] * (dst.scale_a / 32767.0f);
        assert(fabsf(unpacked_a - src_map[i]) < 2.5e-5f);
    }

    float out_mismatch = 99.0f;
    assert(cogging_step(&dst, 0.5f, COGGING_DOMAIN_ELECTRICAL, &out_mismatch));
    assert(out_mismatch == 0.0f);
    assert(cogging_step(&dst, NAN, COGGING_DOMAIN_NONE, &out_mismatch));
    assert(out_mismatch == 0.0f);

    for (unsigned k = 0u; k < 200u; ++k) {
        const float ph = -2.0f * TAU + 5.0f * TAU * ((float)k / 200.0f);
        float comp_a = 0.0f;
        assert(cogging_step(&dst, ph, COGGING_DOMAIN_MECHANICAL, &comp_a));
        const float exact = synth_mech_cogging_a((double)ph);
        assert(fabsf(comp_a - exact) < 0.012f);
    }

    dst.limit_a = 0.05f;
    float clamped_a = 0.0f;
    assert(cogging_step(&dst, 0.11f, COGGING_DOMAIN_MECHANICAL, &clamped_a));
    assert(fabsf(clamped_a) <= 0.050001f);
}

static float run_closed_loop_ripple_test(const CoggingConfig *comp, bool enable_comp) {
    const float kt = 0.045f, inertia = 2.5e-5f;
    const float target_w = 1.2f, dt = 0.001f;
    double theta_m = 0.15;
    float omega_m = target_w, iq_int = 0.30f;
    double prev_theta = theta_m;
    double w_sum = 0.0, w_sq_sum = 0.0;
    unsigned n = 0u;
    for (unsigned step = 1u; step <= 10000u; ++step) {
        const float err = target_w - omega_m;
        const float dpos = target_w * dt - (float)(theta_m - prev_theta);
        prev_theta = theta_m;
        iq_int = fmaxf(-3.0f, fminf(3.0f, iq_int + 1.8f * dpos));
        float iq_cmd = 0.08f * err + iq_int;
        if (enable_comp) {
            float ff_a = 0.0f;
            const bool ok = cogging_step(
                comp, (float)theta_m + 0.5f * omega_m * dt, COGGING_DOMAIN_MECHANICAL, &ff_a);
            assert(ok);
            iq_cmd += ff_a;
        }
        iq_cmd = fmaxf(-3.0f, fminf(3.0f, iq_cmd));
        for (unsigned sub = 0u; sub < 10u; ++sub) {
            const float h = dt * 0.1f;
            const float fric_a = (omega_m >= 0.0f ? 0.30f : -0.30f) + 0.03f * omega_m;
            const float cog_opposing_a = synth_mech_cogging_a(theta_m);
            const float net_a = iq_cmd - cog_opposing_a - fric_a;
            omega_m += (kt * net_a / inertia) * h;
            theta_m += (double)omega_m * (double)h;
        }
        if (step > 3000u) {
            w_sum += (double)omega_m;
            w_sq_sum += (double)omega_m * (double)omega_m;
            ++n;
        }
    }
    const double mean = w_sum / (double)n;
    const double var = fmax(0.0, w_sq_sum / (double)n - mean * mean);
    return (float)sqrt(var);
}

static void test_identification_cancels_friction_and_suppresses_ripple(void) {
    const CoggingIdentificationConfig cfg = {
        .current_a = 2.5f,
        .velocity_rad_s = 1.0f,
        .acceleration_rad_s2 = 3.0f,
        .velocity_kp = 0.35f,
        .velocity_ki = 4.0f,
        .ratio = 1.0f,
        .residual_a = 0.5f,
        .settle_us = 600000u,
        .timeout_us = 120000000u,
    };
    CoggingIdentificationState state;
    assert(cogging_identification_begin(&cfg, &state, COGGING_DOMAIN_MECHANICAL, 3u, 1000u));

    const float kt = 0.045f, inertia = 2.5e-5f;
    double theta_m = 0.25;
    float omega_m = 0.0f, iq_actual = 0.0f;
    uint32_t now_us = 1000u;
    bool done = false;
    for (unsigned step = 0u; step < 60000u && !done; ++step) {
        now_us += 1000u;
        float wrapped = (float)fmod(theta_m, (double)TAU);
        if (wrapped < 0.0f)
            wrapped += TAU;
        const CoggingIdentificationInput in = {
            .now_us = now_us,
            .sequence = now_us,
            .position_rad = theta_m,
            .phase_rad = wrapped,
            .iq_a = iq_actual,
            .velocity_rad_s = omega_m,
            .limit_a = 2.5f,
            .domain = COGGING_DOMAIN_MECHANICAL,
            .valid = true,
        };
        done = cogging_identification_step(&cfg, &state, &in);
        assert(!state.error);
        const float iq_cmd = state.active ? state.effort_a : 0.0f;
        for (unsigned sub = 0u; sub < 10u; ++sub) {
            const float h = 0.0001f;
            iq_actual += 0.45f * (iq_cmd - iq_actual);
            const float sign_f =
                omega_m > 0.005f ? 1.0f : (omega_m < -0.005f ? -1.0f : omega_m / 0.005f);
            const float fric_a = 0.32f * sign_f + 0.035f * omega_m;
            const float cog_opposing_a = synth_mech_cogging_a(theta_m);
            omega_m += (kt * (iq_actual - cog_opposing_a - fric_a) / inertia) * h;
            theta_m += (double)omega_m * (double)h;
        }
    }
    assert(done && state.completed && !state.active && !state.error);
    assert(cogging_identification_progress(&state) == (1000u | (94u << 16)));
    assert(state.result.valid && state.result.domain == COGGING_DOMAIN_MECHANICAL);

    double mean_sum = 0.0, err_sq = 0.0;
    const float q_scale = state.result.scale_a / 32767.0f;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const float val_a = (float)state.result.map_q15[i] * q_scale;
        mean_sum += (double)val_a;
        const double ph = (double)TAU * ((double)i + 0.5) / (double)COGGING_MAP_SIZE;
        const float expected = synth_mech_cogging_a(ph);
        const float e = val_a - expected;
        err_sq += (double)e * (double)e;
    }
    assert(fabs(mean_sum / (double)COGGING_MAP_SIZE) < 1e-4);
    const float rms_err = (float)sqrt(err_sq / (double)COGGING_MAP_SIZE);
    assert(rms_err < 0.035f);

    const float ripple_uncomp = run_closed_loop_ripple_test(&state.result, false);
    const float ripple_comp = run_closed_loop_ripple_test(&state.result, true);
    assert(ripple_uncomp > 0.08f);
    assert(ripple_comp < ripple_uncomp * 0.18f);
}

static void test_hfi_sensorless_cogging_and_friction_end_to_end(void) {
    const float r_ohm = 0.165f, ld_h = 63e-6f, lq_h = 98e-6f, flux_wb = 0.0027385391f;
    const float pole_pairs = 7.0f, w_bw = TAU * 350.0f;
    DriveConfig dcfg = {
        .pole_pairs = pole_pairs,
        .ratio = 1.0f,
        .angle_source = ANGLE_SENSORLESS,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .adc_current_scale_a = {165.0f, 165.0f, 165.0f},
        .adc_offset_tolerance = 0.05f,
        .adc_rail = 0.002f,
        .bus_min_v = 12.0f,
        .bus_max_v = 60.0f,
        .deadtime_fraction = 0.0f,
        .control_interval_limit_us = 50u,
        .control_budget_us = 20u,
        .fault_enabled_mask = FAULT_SENSORLESS_CONTROL | FAULT_CALIBRATION | FAULT_NUMERIC,
        .supported_modes = CONTROL_MODE_BIT(CONTROL_MODE_PV) | CONTROL_MODE_BIT(CONTROL_MODE_CSV),
        .default_mode = 3,
        .loop_dividers = {.torque = 1u, .velocity = 1u, .position = 1u, .pd = 1u},
        .modulation = {.duty_min = 0.04f, .duty_max = 0.99f},
        .current = {.kp_d = w_bw * ld_h,
                    .kp_q = w_bw * lq_h,
                    .ki = w_bw * r_ohm,
                    .current_limit_a = 10.0f,
                    .feedforward = true,
                    .angle_delay_cycles = 1.5f,
                    .resistance_ohm = r_ohm,
                    .inductance_d_h = ld_h,
                    .inductance_q_h = lq_h,
                    .flux_wb = flux_wb},
        .open_loop = {.velocity_limit_rad_s = 100.0f},
        .profile = {.velocity_limit = 50.0f,
                    .acceleration = 20.0f,
                    .deceleration = 20.0f,
                    .target_time_us = 20000u},
        .velocity = {.kp = 0.06f,
                     .ki = 1.5f,
                     .output_limit = 10.0f,
                     .velocity_limit_rad_s = 100.0f},
        .velocity_observer = {.bandwidth_hz = 50.0f,
                              .max_sample_age_s = 0.01f,
                              .max_sample_interval_s = 0.01f,
                              .direction = 1,
                              .resolution_rad = 1e-4f},
        .task_period_us = {1000u, 1000u, 1000u, 1000u, 1000u, 10000u},
        .task_priority = {5u, 6u, 4u, 3u, 7u, 8u},
        .calibration = {.start_s = 0.1f,
                        .ramp_s = 0.05f,
                        .sweep_s = 0.5f,
                        .hold_s = 0.2f,
                        .repeat_tolerance_rad = 0.5f,
                        .reverse_tolerance_rad = 0.8f,
                        .output_min_ratio = 0.5f,
                        .output_max_ratio = 1.5f,
                        .coherence_min = 0.7f},
        .calibration_current_a = 1.0f,
        .flux_observer_enabled = true,
        .flux_observer = {.resistance_ohm = r_ohm,
                          .inductance_d_h = ld_h,
                          .inductance_q_h = lq_h,
                          .magnet_flux_wb = flux_wb,
                          .drift_cutoff_hz = 1.0f,
                          .pll_bandwidth_hz = 80.0f,
                          .signal_floor_wb = flux_wb * 0.25f,
                          .valid_time_us = 100000u,
                          .extraction = FLUX_EXTRACTION_PLL},
        .sensorless = {.source = ROTOR_OBSERVER_FLUX,
                       .startup = 1u,
                       .current_a = 1.5f,
                       .switch_rad_s = 188.49556f,
                       .acceleration_rad_s2 = 188.49556f,
                       .blend_s = 0.3f,
                       .lock_us = 100000u,
                       .timeout_us = 10000000u,
                       .hfi = {.frequency_hz = 20000.0f,
                               .voltage_v = 2.5f,
                               .bandwidth_hz = 25.0f,
                               .signal_floor_a = 0.003f,
                               .polarity_current_a = 2.0f,
                               .polarity_contrast = 0.02f,
                               .lock_us = 100000u,
                               .timeout_us = 3000000u,
                               .inverse_saliency = false}},
        .torque = {.velocity_cutoff_hz = 80.0f,
                   .filter = {.tracking_q = 1.0f},
                   .friction = {.gain = 1.0f,
                                .coulomb_a = 0.0f,
                                .viscous_a_s = 0.0f,
                                .transition_rad_s = 0.05f,
                                .limit_a = 1.0f,
                                .slew_a_s = 10.0f},
                   .cogging = {.gain = 1.0f, .limit_a = 1.0f}},
        .friction_configured = true,
        .friction_identification_enabled = true,
        .friction_identification = {.current_a = 2.5f,
                                    .velocity_rad_s = 1.0f,
                                    .acceleration_rad_s2 = 1.5f,
                                    .velocity_kp = 0.06f,
                                    .velocity_ki = 1.5f,
                                    .residual_a = 0.25f,
                                    .settle_us = 300000u,
                                    .sample_us = 500000u,
                                    .timeout_us = 180000000u,
                                    .model = FRICTION_MODEL_COULOMB_VISCOUS},
        .cogging_configured = true,
        .cogging_identification = {.current_a = 2.5f,
                                   .velocity_rad_s = 1.0f,
                                   .acceleration_rad_s2 = 3.0f,
                                   .velocity_kp = 0.06f,
                                   .velocity_ki = 1.5f,
                                   .ratio = 1.0f,
                                   .residual_a = 0.5f,
                                   .settle_us = 450000u,
                                   .timeout_us = 120000000u},
    };
    assert(fault_default_reason_code(CAL_REASON_FRICTION_PRECONDITION) == 0xff41u);
    assert(fault_default_reason_code(CAL_REASON_FRICTION_HOT) == 0xff4eu);
    for (unsigned i = 1u; i <= CAL_REASON_COUNT; ++i)
        dcfg.calibration_fault_policy[i] = CAL_POLICY_ENABLED;

    CurrentLoopConfig cl_cfg = {
        .current = dcfg.current,
        .adc_current_scale_a = {165.0f, 165.0f, 165.0f},
        .adc_offset_tolerance = 0.05f,
        .adc_rail = 0.002f,
        .pole_pairs = pole_pairs,
        .control_interval_limit_us = 50u,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .fault_enabled_mask = dcfg.fault_enabled_mask,
        .sensorless_policy = {CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED},
        .phase_current_protection_enabled = true,
        .offset_fault_enabled = true,
        .deadtime_fraction = 0.0f,
        .flux_observer_enabled = true,
        .flux_observer = dcfg.flux_observer,
    };

    DriveState drive;
    assert(drive_init(&drive, &dcfg));
    drive.policy_faults = FAULT_ELECTRICAL_OFFSET;
    CurrentLoopState cl;
    assert(current_loop_init(&cl, &cl_cfg));

    double theta_m = 0.08;
    float omega_m = 0.0f, id_a = 0.0f, iq_a = 0.0f;
    const float bus_v = 48.0f, kt = 1.5f * pole_pairs * flux_wb, inertia = 2.2e-5f;
    uint32_t now_us = 25u;

    DriveSetpoint sp;
    drive_state_setpoint(&drive, &sp);
    DriveFrame init_f = {
        .phase_adc = {0.5f, 0.5f, 0.5f},
        .bus_v = bus_v,
        .now_us = now_us,
        .inverter_temperature_valid = true,
        .motor_temperature_valid = true,
    };
    current_loop_step(&cl, &init_f, &sp);
    drive.sample = cl.sample;
    assert(drive.sample.output.offset_ready);

    drive.command = (DriveCommand){
        .valid = true,
        .calibrate = true,
        .sensorless = true,
        .calibration_kind = 4u,
        .mode = CONTROL_MODE_PV,
        .issued_us = now_us,
    };
    for (unsigned ms = 0u; ms < 150000u && !drive.friction_identification.completed; ++ms) {
        drive.command.issued_us = now_us;
        control_loop_step(&drive, 1000u);
        calibration_step(&drive, 1000u);
        assert(!drive.calibration_error && !drive.faults);
        drive_state_setpoint(&drive, &sp);
        for (unsigned sub = 0u; sub < 40u; ++sub) {
            now_us += 25u;
            const float te = remainderf((float)(theta_m * (double)pole_pairs), TAU);
            const float c_true = cosf(te), s_true = sinf(te);
            const float alpha_a = c_true * id_a - s_true * iq_a;
            const float beta_a = s_true * id_a + c_true * iq_a;
            const float ia = roundf(alpha_a * 49.757576f) * (1.0f / 49.757576f);
            const float ib = roundf((-0.5f * alpha_a + 0.8660254037844386f * beta_a) * 49.757576f) *
                             (1.0f / 49.757576f);
            const float ic =
                roundf((-alpha_a - (-0.5f * alpha_a + 0.8660254037844386f * beta_a)) * 49.757576f) *
                (1.0f / 49.757576f);
            DriveFrame f = {
                .phase_adc = {0.5f + ia / 165.0f, 0.5f + ib / 165.0f, 0.5f + ic / 165.0f},
                .bus_v = bus_v,
                .now_us = now_us,
                .inverter_temperature_valid = true,
                .motor_temperature_valid = true,
            };
            current_loop_step_ex(&cl, &f, &sp, true, sub == 0u);
            assert(!cl.pending_faults);
            const float *duty = cl.sample.output.duty;
            const float va = bus_v * (2.0f * duty[0] - duty[1] - duty[2]) * (1.0f / 3.0f);
            const float vb = bus_v * (duty[1] - duty[2]) * 0.5773502691896258f;
            for (unsigned k = 0u; k < 2u; ++k) {
                const float h = 12.5e-6f;
                const float tek = remainderf((float)(theta_m * (double)pole_pairs), TAU);
                const float ck = cosf(tek), sk = sinf(tek);
                const float vd = ck * va + sk * vb;
                const float vq = -sk * va + ck * vb;
                const float sat = fmaxf(0.5f, fminf(1.5f, 1.0f + 0.05f * id_a));
                const float ld_eff = ld_h / sat;
                const float we = omega_m * pole_pairs;
                id_a += ((vd - r_ohm * id_a + we * lq_h * iq_a) / ld_eff) * h;
                iq_a += ((vq - r_ohm * iq_a - we * (ld_eff * id_a + flux_wb)) / lq_h) * h;
                const float tau_e =
                    1.5f * pole_pairs * (flux_wb * iq_a + (ld_eff - lq_h) * id_a * iq_a);
                const float sign_f =
                    omega_m > 0.005f ? 1.0f : (omega_m < -0.005f ? -1.0f : omega_m / 0.005f);
                const float tau_fric = kt * (0.18f * sign_f + 0.02f * omega_m);
                const float tau_cog = kt * synth_elec_cogging_a(tek);
                omega_m += ((tau_e - tau_cog - tau_fric) / inertia) * h;
                theta_m += (double)omega_m * (double)h;
            }
        }
        drive.sample = cl.sample;
    }
    assert(drive.cogging_captured_this_run);
    assert(drive.cogging_identification.completed);
    assert(drive.config.torque.cogging.valid);
    assert(drive.config.torque.cogging.domain == COGGING_DOMAIN_ELECTRICAL);
    double elec_err_sq = 0.0;
    const float elec_q_scale = drive.config.torque.cogging.scale_a / 32767.0f;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const float val_a = (float)drive.config.torque.cogging.map_q15[i] * elec_q_scale;
        const float ph = TAU * ((float)i + 0.5f) / (float)COGGING_MAP_SIZE;
        const float e = val_a - synth_elec_cogging_a(ph);
        elec_err_sq += (double)e * (double)e;
    }
    assert((float)sqrt(elec_err_sq / (double)COGGING_MAP_SIZE) < 0.055f);
    assert(drive.friction_identification.completed);
    assert(!drive.calibrating);
    assert(drive.encoder_calibration_progress == ((94u << 16) | 1000u));
    assert(fabsf(drive.config.torque.friction.coulomb_a - 0.18f) < 0.045f);
    assert(drive.config.torque.friction.viscous_a_s > 0.005f);

    drive.friction_table = (FrictionTable){
        .mask = 1u << 1,
        .point[1] = {50.0f, 0.18f, 0.02f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f},
    };
    drive.command = (DriveCommand){
        .valid = true,
        .enable = true,
        .sensorless = true,
        .mode = CONTROL_MODE_CST,
        .controlword = 15u,
        .iq_a = 0.0f,
        .issued_us = now_us,
    };
    drive.sample.sensorless.valid = true;
    drive.sample.sensorless.stage = 2u;
    drive.sample.sensorless.angle_rad = 0.42f;
    drive.sample.sensorless.velocity_rad_s = 0.0f;
    drive.sample.frame.motor_temperature_valid = true;
    drive.sample.frame.motor_temperature_c = 20.0f;
    control_loop_step(&drive, 1000u);
    drive_state_setpoint(&drive, &sp);
    const float iq_at_20c = sp.iq_a;
    assert(fabsf(drive.torque.cogging_output_a - iq_at_20c) < 1e-4f);
    drive.sample.frame.motor_temperature_c = 78.0f;
    control_loop_step(&drive, 1000u);
    drive_state_setpoint(&drive, &sp);
    const float iq_at_78c = sp.iq_a;
    float expected_cog_a = 0.0f;
    assert(cogging_step(
        &drive.config.torque.cogging, 0.42f, COGGING_DOMAIN_ELECTRICAL, &expected_cog_a));
    assert(fabsf(expected_cog_a) > 0.05f);
    assert(fabsf(iq_at_20c - expected_cog_a) < 1e-4f);
    assert(fabsf(iq_at_78c - expected_cog_a) < 1e-4f);

    DriveState unaligned_fault_drive;
    DriveConfig bad_enc_cfg = dcfg;
    bad_enc_cfg.angle_source = ANGLE_ENCODER;
    assert(drive_init(&unaligned_fault_drive, &bad_enc_cfg));
    unaligned_fault_drive.sample.output.offset_ready = true;
    unaligned_fault_drive.command = (DriveCommand){
        .valid = true,
        .calibrate = true,
        .calibration_kind = 4u,
        .mode = CONTROL_MODE_PV,
        .issued_us = 1000u,
    };
    calibration_step(&unaligned_fault_drive, 1000u);
    assert(unaligned_fault_drive.calibration_error == CAL_REASON_FRICTION_PRECONDITION);
    assert((unaligned_fault_drive.faults & FAULT_CALIBRATION) == FAULT_CALIBRATION);
    assert(unaligned_fault_drive.previous_output.error_code == 0xff41u);
}

int main(void) {
    test_lut_and_q15_roundtrip();
    test_identification_cancels_friction_and_suppresses_ripple();
    test_hfi_sensorless_cogging_and_friction_end_to_end();
    puts("cogging LUT, forward-reverse identification, and HFI sensorless "
         "calibration passed");
    return 0;
}
