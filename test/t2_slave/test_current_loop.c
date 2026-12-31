#include "actuator.h"
#include "angle_math.h"
#include "current_loop.h"
#include "fault_bits.h"
#include <assert.h>
#include <float.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

static const float tau = 6.28318530717958647692f;
static const CurrentLoopConfig config = {
    .current = {.kp_d = 1.2f,
                .kp_q = 1.4f,
                .ki = 6.f,
                .current_limit_a = 12.f,
                .feedforward = true,
                .angle_delay_cycles = 1.5f,
                .deadtime_compensation = .55f,
                .resistance_ohm = .12f,
                .inductance_d_h = .00024f,
                .inductance_q_h = .00027f,
                .flux_wb = .01f},
    .adc_current_scale_a = {80.f, 80.f, 80.f},
    .adc_offset_tolerance = .05f,
    .pole_pairs = 14.f,
    .control_interval_limit_us = 100,
    .sample_period_us = 50,
    .current_divider = 1,
    .offset_samples = 1,
    .fault_enabled_mask = UINT32_MAX,
    .phase_current_protection_enabled = true,
    .offset_fault_enabled = true,
    .deadtime_fraction = .006f,
};

static DriveFrame frame(void) {
    return (DriveFrame){.phase_adc = {.5f, .5f, .5f},
                        .bus_v = 48.f,
                        .motor_valid = true,
                        .output_valid = true,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};
}

static DriveSetpoint prepare(CurrentLoopState *state) {
    assert(current_loop_init(state, &config));
    DriveSetpoint ref = {.current = config.current,
                         .modulation = {.duty_min = .03f, .duty_max = .97f},
                         .encoder_direction = 1.f,
                         .pole_pairs = config.pole_pairs,
                         .iq_a = 2.f,
                         .electrical_offset_rad = .4f,
                         .electrical_velocity_rad_s = 400.f,
                         .voltage_v = 4.f};
    const DriveFrame initial = frame();
    current_loop_step(state, &initial, &ref);
    assert(state->sample.output.offset_ready && !state->sample.output.gate_enabled);
    ref.enabled = true;
    return ref;
}

static void check_faults(void) {
    CurrentLoopState state;
    for (unsigned i = 0; i < 6; i++) {
        DriveSetpoint ref = prepare(&state);
        DriveFrame next = frame();
        next.now_us = next.motor_sample_us = 50;
        current_loop_step(&state, &next, &ref);
        assert(state.sample.output.gate_enabled);
        next.now_us = next.motor_sample_us = 100;
        uint32_t expected;
        switch (i) {
        case 0:
            next.phase_adc[1] = NAN;
            expected = FAULT_ADC;
            break;
        case 1:
            next.now_us += 500;
            expected = FAULT_TIMING;
            break;
        case 2:
            ref.iq_a = INFINITY;
            expected = FAULT_NUMERIC;
            break;
        case 3:
            ref.voltage_mode = true;
            next.phase_adc[0] = .9f;
            expected = FAULT_CURRENT;
            break;
        case 4:
            ref.current.current_limit_a = NAN;
            expected = FAULT_NUMERIC;
            break;
        default:
            next.bus_v = NAN;
            expected = FAULT_ADC;
        }
        current_loop_step(&state, &next, &ref);
        assert((state.pending_faults & expected) && !state.sample.output.gate_enabled);
        assert(!state.sample.output.short_circuit);
        for (unsigned phase = 0; phase < 3; phase++)
            assert(state.sample.output.duty[phase] == .5f);
    }
}

static void check_angles(void) {
    for (int i = -65536; i <= 65536; i++) {
        const float angle = (float)i * .037f;
        for (int direction = -1; direction <= 1; direction += 2) {
            const float candidate = actuator_electrical_angle(angle, direction, 1.f, 0);
            const float expected = remainderf(angle * direction, tau);
            assert(candidate == expected);
        }
    }
    for (int i = -1024; i <= 1024; i++) {
        const float edge = (float)i * (.5f * tau);
        const float samples[] = {edge, nextafterf(edge, -INFINITY), nextafterf(edge, INFINITY)};
        for (unsigned j = 0; j < 3; ++j) {
            const float value = actuator_electrical_angle(samples[j], 1, 1, 0);
            const float expected = remainderf(samples[j], tau);
            assert(value == expected && !!signbit(value) == !!signbit(expected));
        }
    }
    assert(isnan(actuator_electrical_angle(NAN, 1, 1, 0)));
    assert(isnan(actuator_electrical_angle(INFINITY, 1, 1, 0)));
    assert(actuator_electrical_angle(FLT_MAX, 1, 1, 0) == remainderf(FLT_MAX, tau));

    for (int i = -2000; i <= 2000; ++i) {
        const float x = (float)i * 0.025f;
        float s = 0.0f;
        float c = 0.0f;
        angle_sincos(x, &s, &c);
        assert(fabsf(s - sinf(x)) < 3.e-7f);
        assert(fabsf(c - cosf(x)) < 3.e-7f);
    }
    const float large_angles[] = {-100000.0f, -5000.25f, 5000.25f, 100000.0f};
    for (unsigned i = 0; i < sizeof(large_angles) / sizeof(*large_angles); ++i) {
        float s = 0.0f;
        float c = 0.0f;
        angle_sincos(large_angles[i], &s, &c);
        assert(fabsf(s - sinf(large_angles[i])) < 5.e-6f);
        assert(fabsf(c - cosf(large_angles[i])) < 5.e-6f);
    }
    const float non_finite[] = {NAN, INFINITY, -INFINITY};
    for (unsigned i = 0; i < 3; ++i) {
        float s = 0.0f;
        float c = 0.0f;
        angle_sincos(non_finite[i], &s, &c);
        assert(isnan(s) && isnan(c));
    }
    assert(angle_vector_norm(0.0f, 0.0f) == 0.0f);
    assert(fabsf(angle_vector_norm(3.0f, -4.0f) - 5.0f) < 1.e-6f);
    assert(fabsf(angle_vector_norm(1.e-30f, 0.0f) - 1.e-30f) < 1.e-35f);
    assert(fabsf(angle_vector_norm(1.e25f, 0.0f) - 1.e25f) < 1.e20f);
}

static void check_limiter(void) {
    const float phase[3] = {0};
    const float values[] = {0.f, 1.e-35f, 1.e-7f, .5f, 3.f, 4.f, 5.f, 12.f, 64.f, 1.e20f};
    CurrentControllerConfig gains = config.current;
    gains.feedforward = false;
    gains.kp_d = gains.kp_q = gains.ki = 1.f;
    for (unsigned i = 0; i < sizeof(values) / sizeof(*values); ++i) {
        for (unsigned j = 0; j < sizeof(values) / sizeof(*values); ++j) {
            const float x = values[i], y = -values[j];
            const float length = hypotf(x, y);
            const float scale = length > 5.f ? 5.f / length : 1.f;
            for (unsigned k = 0; k < 2; k++) {
                CurrentControllerState state = {0};
                CurrentControllerOutput out;
                gains.current_limit_a = k ? 5.f : FLT_MAX;
                const float voltage_limit = k ? 100.f : 5.f;
                assert(current_controller_step_ab(&gains,
                                                  &state,
                                                  current_clarke(phase),
                                                  0,
                                                  0,
                                                  x,
                                                  y,
                                                  0.0f,
                                                  0.0f,
                                                  voltage_limit,
                                                  1.e-8f,
                                                  &out));
                assert(fabsf(out.alpha_v - x * scale) < 2.e-6f);
                assert(fabsf(out.beta_v - y * scale) < 2.e-6f);
            }
        }
    }
    CurrentControllerState state = {0};
    CurrentControllerOutput out;
    assert(!current_controller_step_ab(&gains,
                                       &state,
                                       current_clarke(phase),
                                       0,
                                       0,
                                       FLT_MAX,
                                       FLT_MAX,
                                       0.0f,
                                       0.0f,
                                       48,
                                       .001f,
                                       &out));
    assert(!state.configuration_valid && out.alpha_v == 0 && out.beta_v == 0);
}

enum {
    PATTERN_SIZE = 4096
};

static DriveFrame frames[PATTERN_SIZE];

static void populate(void) {
    for (unsigned i = 0; i < PATTERN_SIZE; ++i) {
        DriveFrame *sample = &frames[i];
        *sample = frame();
        const float theta = tau * (float)i / PATTERN_SIZE;
        sample->motor_angle_rad = theta;
        sample->output_angle_rad = theta * .125f;
        const float angle = theta * config.pole_pairs - .4f;
        for (unsigned phase = 0; phase < 3; ++phase)
            sample->phase_adc[phase] += .025f * cosf(angle + tau * phase / 3.f);
    }
}

static void replay(bool voltage, bool deadtime, bool benchmark) {
    CurrentLoopState state;
    DriveSetpoint ref = prepare(&state);
    if (!deadtime)
        state.config.deadtime_fraction = 0.f;
    ref.forced = ref.voltage_mode = voltage;
    const unsigned steps = PATTERN_SIZE * (benchmark ? 320u : 1u);
    const clock_t start = clock();
    for (unsigned i = 0; i < steps; ++i) {
        DriveFrame *next = &frames[i % PATTERN_SIZE];
        next->now_us = (i + 1) * config.sample_period_us;
        next->motor_sample_us = next->now_us - 7;
        current_loop_step(&state, next, &ref);
        assert(state.sample.output.gate_enabled && !state.pending_faults);
        if (!benchmark) {
            const float predicted =
                state.sample.angle_rad + (voltage ? 0.f
                                                  : state.encoder_feedback.velocity_rad_s *
                                                        50.e-6f * ref.current.angle_delay_cycles);
            const float *phase = state.sample.phase_a;
            const float alpha = (2 * phase[0] - phase[1] - phase[2]) / 3;
            const float beta = (phase[1] - phase[2]) * .577350269f;
            const float direct = alpha * cosf(predicted) + beta * sinf(predicted);
            const float quadrature = beta * cosf(predicted) - alpha * sinf(predicted);
            assert(fabsf(state.sample.output.id_a - direct) < 2.e-5f);
            assert(fabsf(state.sample.output.iq_a - quadrature) < 2.e-5f);
            for (unsigned j = 0; j < 3; j++) {
                assert(state.sample.output.duty[j] >= ref.modulation.duty_min);
                assert(state.sample.output.duty[j] <= ref.modulation.duty_max);
            }
        }
    }
    const clock_t end = clock();
    if (benchmark) {
        const double ns = 1.e9 * (end - start) / CLOCKS_PER_SEC / steps;
        printf("host current_loop_step %s, %u samples, %.2f ns/sample, duty=%.8f\n",
               voltage    ? "voltage-ref"
               : deadtime ? "FOC+deadtime"
                          : "FOC",
               steps,
               ns,
               (double)state.sample.output.duty[0]);
    }
}

static void check_idle_pause_recovery(void) {
    CurrentLoopState state;
    DriveSetpoint ref = prepare(&state);
    ref.enabled = false;

    DriveFrame next = frame();
    next.now_us = next.motor_sample_us = 50;
    next.phase_adc[0] = 0.5f + 1.2f / 80.0f;
    next.phase_adc[1] = 0.5f - 0.6f / 80.0f;
    next.phase_adc[2] = 0.5f - 0.6f / 80.0f;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && !state.monitor.events && !state.sample.output.gate_enabled);
    assert(state.sample.output.id_a == 0.0f && state.sample.output.iq_a == 0.0f);

    next.now_us = next.motor_sample_us = 150050;
    next.source_faults = FAULT_TIMING;
    next.inverter_temperature_valid = false;
    next.motor_temperature_valid = false;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && !state.monitor.events && !state.sample.output.gate_enabled);

    next.now_us = next.motor_sample_us = 150100;
    next.source_faults = 0;
    next.inverter_temperature_valid = true;
    next.motor_temperature_valid = true;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && !state.monitor.events && !state.sample.output.gate_enabled);

    ref.enabled = true;
    next.now_us = next.motor_sample_us = 150150;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && state.sample.output.gate_enabled);

    ref.enabled = false;
    next.now_us = next.motor_sample_us = 150200;
    current_loop_step(&state, &next, &ref);
    assert(!state.sample.output.gate_enabled);
    assert(state.sample.output.id_a == 0.0f && state.sample.output.iq_a == 0.0f);

    next.now_us = next.motor_sample_us = 150250;
    next.phase_adc[0] = NAN;
    current_loop_step(&state, &next, &ref);
    assert((state.pending_faults & FAULT_ADC) && !state.sample.output.gate_enabled);
}

static void check_overcurrent_margin(void) {
    CurrentLoopState state;
    DriveSetpoint ref = prepare(&state);
    DriveFrame next = frame();
    next.now_us = next.motor_sample_us = 50;
    next.phase_adc[0] = .5f + 13.5f / 80.f;
    next.phase_adc[1] = .5f - 6.75f / 80.f;
    next.phase_adc[2] = .5f - 6.75f / 80.f;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && state.sample.output.gate_enabled);

    next.now_us = next.motor_sample_us = 100;
    next.phase_adc[0] = .5f + 15.5f / 80.f;
    current_loop_step(&state, &next, &ref);
    assert((state.pending_faults & FAULT_CURRENT) && !state.sample.output.gate_enabled);

    CurrentLoopConfig high_limit = config;
    high_limit.current.current_limit_a = 38.f;
    high_limit.adc_rail = .002f;
    assert(current_loop_init(&state, &high_limit));
    const float expected_ceiling = 80.f * (.5f - .002f);
    assert(fabsf(current_phase_protection_limit_a(high_limit.current.current_limit_a,
                                                  high_limit.adc_current_scale_a,
                                                  high_limit.adc_rail) -
                 expected_ceiling) < 1e-4f);

    ref = prepare(&state);
    ref.phase_overcurrent_limit_a = 10.f;
    next = frame();
    next.now_us = next.motor_sample_us = 50;
    next.phase_adc[0] = .5f + 9.5f / 80.f;
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && state.sample.output.gate_enabled);
    next.now_us = next.motor_sample_us = 100;
    next.phase_adc[0] = .5f + 10.5f / 80.f;
    current_loop_step(&state, &next, &ref);
    assert((state.pending_faults & FAULT_CURRENT) && !state.sample.output.gate_enabled);
}

static void check_sensorless_40khz_hfi_handoff(uint8_t observer_source) {
    const float r_ohm = 0.165f, ld_h = 63e-6f, lq_h = 98e-6f, flux_wb = 0.0027385391f;
    const float w_bw = tau * 350.0f;
    CurrentLoopConfig sl_cfg = {
        .current = {.kp_d = w_bw * ld_h,
                    .kp_q = w_bw * lq_h,
                    .ki = w_bw * r_ohm,
                    .current_limit_a = 40.0f,
                    .feedforward = true,
                    .angle_delay_cycles = 1.5f,
                    .resistance_ohm = r_ohm,
                    .inductance_d_h = ld_h,
                    .inductance_q_h = lq_h,
                    .flux_wb = flux_wb},
        .adc_current_scale_a = {100.0f, 100.0f, 100.0f},
        .adc_offset_tolerance = 0.05f,
        .adc_rail = 0.002f,
        .pole_pairs = 7.0f,
        .control_interval_limit_us = 38u,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .fault_enabled_mask = UINT32_MAX,
        .sensorless_policy = {CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED},
        .phase_current_protection_enabled = true,
        .offset_fault_enabled = true,
        .deadtime_fraction = 0.0f,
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
        .sliding_mode_observer_enabled = true,
        .sliding_mode_observer = {.resistance_ohm = r_ohm,
                                  .inductance_d_h = ld_h,
                                  .inductance_q_h = lq_h,
                                  .gain_v = 5.0f,
                                  .boundary_a = 0.05f,
                                  .emf_filter_hz = 500.0f,
                                  .pll_bandwidth_hz = 50.0f,
                                  .signal_floor_v = 0.1f,
                                  .valid_time_us = 100000u,
                                  .extraction = 0u},
    };
    CurrentLoopState state;
    assert(current_loop_init(&state, &sl_cfg));

    const SensorlessConfig scfg = {
        .source = observer_source,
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
                .inverse_saliency = false},
    };
    DriveSetpoint ref = {
        .current = sl_cfg.current,
        .modulation = {.duty_min = 0.04f, .duty_max = 0.99f},
        .sensorless_config = scfg,
        .encoder_direction = 1.0f,
        .pole_pairs = sl_cfg.pole_pairs,
        .flux_pll_hz = sl_cfg.flux_observer.pll_bandwidth_hz,
        .sliding_pll_hz = sl_cfg.sliding_mode_observer.pll_bandwidth_hz,
        .sliding_gain_v = sl_cfg.sliding_mode_observer.gain_v,
        .sensorless = true,
    };

    DriveFrame initial = frame();
    initial.motor_valid = false;
    initial.output_valid = false;
    current_loop_step(&state, &initial, &ref);
    assert(state.sample.output.offset_ready && !state.sample.output.gate_enabled);
    ref.enabled = true;

    float theta_rad = 0.7f, omega_e = 0.0f, id_a = 0.0f, iq_a = 0.0f;
    float vel_int = 0.0f;
    const float bus_v = 48.0f, dt = 25e-6f;
    bool hfi_locked = false, reached_high = false, hfi_stopped = false;

    for (unsigned step = 1u; step <= 80000u; ++step) {
        const float c_true = cosf(theta_rad), s_true = sinf(theta_rad);
        const float alpha_a = c_true * id_a - s_true * iq_a;
        const float beta_a = s_true * id_a + c_true * iq_a;
        const float ia = alpha_a;
        const float ib = -0.5f * alpha_a + 0.8660254037844386f * beta_a;
        const float ic = -0.5f * alpha_a - 0.8660254037844386f * beta_a;

        DriveFrame f = {.phase_adc = {0.5f + ia / 100.0f, 0.5f + ib / 100.0f, 0.5f + ic / 100.0f},
                        .bus_v = bus_v,
                        .now_us = step * 25u,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};

        const bool ref_tick = (step % 40u) == 0u;
        if (ref_tick && step >= 12000u) {
            const float target_mech = fminf(56.0f, (float)(step - 12000u) * 25e-6f * 60.0f);
            const float meas_mech = state.sample.sensorless.velocity_rad_s / 7.0f;
            const float err_mech = target_mech - meas_mech;
            vel_int = fmaxf(-5.0f, fminf(5.0f, vel_int + 1.5f * 0.001f * err_mech));
            ref.iq_a = fmaxf(-5.0f, fminf(5.0f, 0.06f * err_mech + vel_int));
            ref.sensorless_velocity_rad_s = target_mech * 7.0f;
        }

        current_loop_step_ex(&state, &f, &ref, true, ref_tick || step == 1u);
        assert(!state.pending_faults);
        assert(state.sample.output.gate_enabled);

        if (state.sample.sensorless.stage == 2u && state.sample.sensorless.valid)
            hfi_locked = true;
        if (state.sample.sensorless.stage == 4u)
            reached_high = true;
        if (reached_high && !state.sensorless.hfi_active)
            hfi_stopped = true;

        const float *duty = state.sample.output.duty;
        const float v_alpha = bus_v * (2.0f * duty[0] - duty[1] - duty[2]) * (1.0f / 3.0f);
        const float v_beta = bus_v * (duty[1] - duty[2]) * 0.5773502691896258f;
        for (unsigned s = 0u; s < 4u; ++s) {
            const float sub_dt = dt * 0.25f;
            const float c = cosf(theta_rad), sn = sinf(theta_rad);
            const float vd = c * v_alpha + sn * v_beta;
            const float vq = -sn * v_alpha + c * v_beta;
            const float sat = fmaxf(0.5f, fminf(1.5f, 1.0f + 0.05f * id_a));
            const float ld_eff = ld_h / sat;
            id_a += ((vd - r_ohm * id_a + omega_e * lq_h * iq_a) / ld_eff) * sub_dt;
            iq_a += ((vq - r_ohm * iq_a - omega_e * (ld_eff * id_a + flux_wb)) / lq_h) * sub_dt;
            const float tau_e = 1.5f * 7.0f * (flux_wb * iq_a + (ld_eff - lq_h) * id_a * iq_a);
            omega_e += ((tau_e - 1e-4f * (omega_e / 7.0f)) / 6e-5f) * 7.0f * sub_dt;
            theta_rad = remainderf(theta_rad + omega_e * sub_dt, tau);
        }
    }
    assert(hfi_locked);
    assert(reached_high);
    assert(hfi_stopped);
    if (observer_source == ROTOR_OBSERVER_FLUX)
        assert(state.sample.flux_observer.valid);
    else
        assert(state.sample.sliding_mode_observer.valid);
    assert(fabsf(remainderf(state.sample.angle_rad - theta_rad, tau)) < 0.25f);
}

static void check_sensorless_40khz_hfi_1rpm_closed_loop(void) {
    const float r_ohm = 0.165f, ld_h = 63e-6f, lq_h = 98e-6f, flux_wb = 0.0027385391f;
    const float w_bw = tau * 350.0f;
    CurrentLoopConfig sl_cfg = {
        .current = {.kp_d = w_bw * ld_h,
                    .kp_q = w_bw * lq_h,
                    .ki = w_bw * r_ohm,
                    .current_limit_a = 40.0f,
                    .feedforward = true,
                    .angle_delay_cycles = 1.5f,
                    .deadtime_compensation = 0.55f,
                    .resistance_ohm = r_ohm,
                    .inductance_d_h = ld_h,
                    .inductance_q_h = lq_h,
                    .flux_wb = flux_wb},
        .adc_current_scale_a = {165.0f, 165.0f, 165.0f},
        .adc_offset_tolerance = 0.05f,
        .adc_rail = 0.002f,
        .pole_pairs = 7.0f,
        .control_interval_limit_us = 38u,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .fault_enabled_mask = UINT32_MAX,
        .sensorless_policy = {CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED},
        .phase_current_protection_enabled = true,
        .offset_fault_enabled = true,
        .deadtime_fraction = 0.004f,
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
    };
    CurrentLoopState state;
    assert(current_loop_init(&state, &sl_cfg));

    const SensorlessConfig scfg = {
        .source = ROTOR_OBSERVER_FLUX,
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
                .inverse_saliency = false},
    };
    DriveSetpoint ref = {
        .current = sl_cfg.current,
        .modulation = {.duty_min = 0.04f, .duty_max = 0.99f},
        .sensorless_config = scfg,
        .encoder_direction = 1.0f,
        .pole_pairs = sl_cfg.pole_pairs,
        .flux_pll_hz = sl_cfg.flux_observer.pll_bandwidth_hz,
        .sensorless = true,
    };

    DriveFrame initial = frame();
    initial.motor_valid = false;
    initial.output_valid = false;
    current_loop_step(&state, &initial, &ref);
    assert(state.sample.output.offset_ready && !state.sample.output.gate_enabled);
    ref.enabled = true;

    double theta_m = 0.15;
    float omega_m = 0.0f, id_a = 0.0f, iq_a = 0.0f;
    float queued_duty[3] = {0.5f, 0.5f, 0.5f};
    bool queued_gate = false;
    float vel_int = 0.0f;
    double prev_pos_m = 0.0;
    bool pos_ready = false;
    const float bus_v = 48.0f, dt = 25e-6f, td_s = 100e-9f, coss_a = 0.12f;
    const float target_mech = tau / 60.0f;
    bool hfi_locked = false;
    unsigned lock_step = 0u;
    double rpm_sum = 0.0, rpm_sq_sum = 0.0;
    float rpm_min = 1e9f, rpm_max = -1e9f, max_angle_err = 0.0f;
    unsigned samples = 0u;

    for (unsigned step = 1u; step <= 160000u; ++step) {
        const float theta_true = remainderf((float)(theta_m * 7.0), tau);
        const float c_true = cosf(theta_true), s_true = sinf(theta_true);
        const float alpha_a = c_true * id_a - s_true * iq_a;
        const float beta_a = s_true * id_a + c_true * iq_a;
        const float ia = alpha_a;
        const float ib = -0.5f * alpha_a + 0.8660254037844386f * beta_a;
        const float ic = -ia - ib;

        DriveFrame f = {.phase_adc = {0.5f + ia / 165.0f, 0.5f + ib / 165.0f, 0.5f + ic / 165.0f},
                        .bus_v = bus_v,
                        .now_us = step * 25u,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};

        const bool ref_tick = (step % 40u) == 0u;
        if (ref_tick) {
            if (state.sample.sensorless.valid) {
                if (!hfi_locked) {
                    hfi_locked = true;
                    lock_step = step;
                }
                const float ramp = fminf(1.0f, (float)(step - lock_step) / 4000.0f);
                const float cmd_mech = target_mech * ramp;
                const float meas_mech = state.sample.sensorless.velocity_rad_s / 7.0f;
                const double meas_pos_m = state.sample.sensorless.position_rad / 7.0;
                const float err_mech = cmd_mech - meas_mech;
                const float delta_pos = pos_ready
                                            ? cmd_mech * 0.001f - (float)(meas_pos_m - prev_pos_m)
                                            : err_mech * 0.001f;
                prev_pos_m = meas_pos_m;
                pos_ready = true;
                vel_int = fmaxf(-5.0f, fminf(5.0f, vel_int + 1.5f * delta_pos));
                ref.iq_a = fmaxf(-5.0f, fminf(5.0f, 0.06f * err_mech + vel_int));
                ref.sensorless_velocity_rad_s = cmd_mech * 7.0f;
            } else {
                vel_int = 0.0f;
                pos_ready = false;
                ref.iq_a = 0.0f;
                ref.sensorless_velocity_rad_s = 0.0f;
            }
        }

        current_loop_step_ex(&state, &f, &ref, true, ref_tick || step == 1u);
        assert(!state.pending_faults);
        assert(state.sample.output.gate_enabled);

        if (hfi_locked && step >= lock_step + 40000u && ref_tick) {
            const float rpm = omega_m * (60.0f / tau);
            const float ang_err = fabsf(remainderf(state.sample.angle_rad - theta_true, tau));
            rpm_sum += (double)rpm;
            rpm_sq_sum += (double)rpm * (double)rpm;
            if (rpm < rpm_min)
                rpm_min = rpm;
            if (rpm > rpm_max)
                rpm_max = rpm;
            if (ang_err > max_angle_err)
                max_angle_err = ang_err;
            ++samples;
        }

        const float active_duty[3] = {queued_duty[0], queued_duty[1], queued_duty[2]};
        const bool active_gate = queued_gate;
        for (unsigned ph = 0u; ph < 3u; ++ph)
            queued_duty[ph] = state.sample.output.duty[ph];
        queued_gate = state.sample.output.gate_enabled;

        float t_rise[3], t_fall[3];
        for (unsigned ph = 0u; ph < 3u; ++ph) {
            const float d = active_gate ? active_duty[ph] : 0.5f;
            t_rise[ph] = 0.5f * (1.0f - d) * dt;
            t_fall[ph] = 0.5f * (1.0f + d) * dt;
        }
        int r_st[3] = {0, 0, 0};
        int f_st[3] = {0, 0, 0};
        bool high[3] = {false, false, false};
        float t_cur = 0.0f;
        while (t_cur < dt - 1e-11f) {
            float t_next = dt;
            int ev_ph = -1, ev_kind = 0;
            if (active_gate) {
                for (int ph = 0; ph < 3; ++ph) {
                    if (r_st[ph] < 2 && t_rise[ph] < t_next) {
                        t_next = t_rise[ph];
                        ev_ph = ph;
                        ev_kind = 1;
                    }
                    if (f_st[ph] < 2 && t_fall[ph] < t_next) {
                        t_next = t_fall[ph];
                        ev_ph = ph;
                        ev_kind = 2;
                    }
                }
            }
            const float h = t_next - t_cur;
            if (h > 1e-12f) {
                float v_leg[3];
                for (unsigned ph = 0u; ph < 3u; ++ph)
                    v_leg[ph] = !active_gate ? (0.5f * bus_v) : (high[ph] ? bus_v : 0.0f);
                const float va = (2.0f * v_leg[0] - v_leg[1] - v_leg[2]) * (1.0f / 3.0f);
                const float vb = (v_leg[1] - v_leg[2]) * 0.5773502691896258f;
                const float te = remainderf((float)(theta_m * 7.0), tau);
                const float c = cosf(te), sn = sinf(te);
                const float vd = c * va + sn * vb;
                const float vq = -sn * va + c * vb;
                const float omega_e = omega_m * 7.0f;
                const float sat = fmaxf(0.5f, fminf(1.5f, 1.0f + 0.05f * id_a));
                const float ld_eff = ld_h / sat;
                id_a += ((vd - r_ohm * id_a + omega_e * lq_h * iq_a) / ld_eff) * h;
                iq_a += ((vq - r_ohm * iq_a - omega_e * (ld_eff * id_a + flux_wb)) / lq_h) * h;
                const float tau_e = 1.5f * 7.0f * (flux_wb * iq_a + (ld_eff - lq_h) * id_a * iq_a);
                omega_m += ((tau_e - 2e-4f * omega_m) / 2.5e-5f) * h;
                theta_m += (double)omega_m * (double)h;
                t_cur = t_next;
            }
            if (ev_ph >= 0) {
                const float te = remainderf((float)(theta_m * 7.0), tau);
                const float c = cosf(te), sn = sinf(te);
                const float ialpha = c * id_a - sn * iq_a;
                const float ibeta = sn * id_a + c * iq_a;
                const float iph =
                    ev_ph == 0
                        ? ialpha
                        : (-0.5f * ialpha +
                           (ev_ph == 1 ? 0.8660254037844386f : -0.8660254037844386f) * ibeta);
                const float ratio = fmaxf(-1.0f, fminf(1.0f, iph / coss_a));
                if (ev_kind == 1) {
                    if (r_st[ev_ph] == 0) {
                        const float delay = td_s * 0.5f * (1.0f + ratio);
                        if (delay > 1e-12f && t_rise[ev_ph] + delay < dt) {
                            t_rise[ev_ph] += delay;
                            r_st[ev_ph] = 1;
                        } else {
                            r_st[ev_ph] = 2;
                            high[ev_ph] = true;
                        }
                    } else {
                        r_st[ev_ph] = 2;
                        high[ev_ph] = true;
                    }
                } else {
                    if (f_st[ev_ph] == 0) {
                        const float delay = td_s * 0.5f * (1.0f - ratio);
                        if (delay > 1e-12f && t_fall[ev_ph] + delay < dt) {
                            t_fall[ev_ph] += delay;
                            f_st[ev_ph] = 1;
                        } else {
                            f_st[ev_ph] = 2;
                            high[ev_ph] = false;
                        }
                    } else {
                        f_st[ev_ph] = 2;
                        high[ev_ph] = false;
                    }
                }
            } else {
                break;
            }
        }
    }
    assert(hfi_locked);
    assert(samples > 0u);
    const float mean_rpm = (float)(rpm_sum / (double)samples);
    const float var_rpm =
        fmaxf(0.0f, (float)(rpm_sq_sum / (double)samples - (double)mean_rpm * (double)mean_rpm));
    const float std_rpm = sqrtf(var_rpm);
    assert(fabsf(mean_rpm - 1.0f) < 0.05f);
    assert(std_rpm < 0.35f);
    assert(rpm_min > 0.0f);
    assert(rpm_max < 2.20f);
    assert(max_angle_err < 0.06f);
}

static void check_sensorless_40khz_dc_drift_downshift(void) {
    const float r_ohm = 0.165f, ld_h = 63e-6f, lq_h = 98e-6f, flux_wb = 0.00273853918f;
    const float w_bw = tau * 350.0f;
    CurrentLoopConfig sl_cfg = {
        .current = {.kp_d = w_bw * ld_h,
                    .kp_q = w_bw * lq_h,
                    .ki = w_bw * r_ohm,
                    .current_limit_a = 40.0f,
                    .feedforward = true,
                    .angle_delay_cycles = 1.5f,
                    .deadtime_compensation = 0.55f,
                    .resistance_ohm = r_ohm,
                    .inductance_d_h = ld_h,
                    .inductance_q_h = lq_h,
                    .flux_wb = flux_wb},
        .adc_current_scale_a = {165.0f, 165.0f, 165.0f},
        .adc_offset_tolerance = 0.025f,
        .adc_rail = 0.002f,
        .pole_pairs = 7.0f,
        .control_interval_limit_us = 38u,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .fault_enabled_mask = UINT32_MAX,
        .sensorless_policy = {CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED},
        .phase_current_protection_enabled = true,
        .offset_fault_enabled = true,
        .deadtime_fraction = 0.004f,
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
    };
    CurrentLoopState state;
    assert(current_loop_init(&state, &sl_cfg));

    const SensorlessConfig scfg = {
        .source = ROTOR_OBSERVER_FLUX,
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
                .inverse_saliency = false},
    };
    DriveSetpoint ref = {
        .current = sl_cfg.current,
        .modulation = {.duty_min = 0.04f, .duty_max = 0.99f},
        .sensorless_config = scfg,
        .encoder_direction = 1.0f,
        .pole_pairs = sl_cfg.pole_pairs,
        .flux_pll_hz = sl_cfg.flux_observer.pll_bandwidth_hz,
        .sensorless = true,
    };

    DriveFrame initial = frame();
    initial.motor_valid = false;
    initial.output_valid = false;
    current_loop_step(&state, &initial, &ref);
    assert(state.sample.output.offset_ready && !state.sample.output.gate_enabled);
    ref.enabled = true;

    double theta_m = 0.35;
    float omega_m = 0.0f, id_a = 0.0f, iq_a = 0.0f;
    float queued_duty[3] = {0.5f, 0.5f, 0.5f};
    bool queued_gate = false;
    float prof_mech = 0.0f, vel_int = 0.0f;
    double prev_pos_m = 0.0;
    bool pos_ready = false;
    const float bus_v = 48.0f, dt = 25e-6f, td_s = 100e-9f;
    const float adc_drift[3] = {0.11f, -0.06f, -0.05f};
    const float skew_frac[3] = {14e-9f / dt, -7e-9f / dt, -7e-9f / dt};

    bool reached_high_pure = false, prewarm_locked = false, downshifted_low = false;
    float est_700_min = 1e9f, est_700_max = -1e9f;
    float est_288_min = 1e9f, est_288_max = -1e9f;
    float est_180_min = 1e9f, est_180_max = -1e9f;
    unsigned prewarm_rearms = 0u;
    bool prev_hfi_active = false;

    for (unsigned step = 1u; step <= 340000u; ++step) {
        const float t_s = (float)step * dt;
        const float goal_rpm = t_s < 0.25f  ? 0.0f
                               : t_s < 2.8f ? 1100.0f
                               : t_s < 4.8f ? 700.0f
                               : t_s < 6.8f ? 288.0f
                                            : 180.0f;
        const float goal_mech = goal_rpm * (tau / 60.0f);
        const float te0 = remainderf((float)(theta_m * 7.0), tau);
        const float c0 = cosf(te0), s0 = sinf(te0);
        const float alpha_a = c0 * id_a - s0 * iq_a;
        const float beta_a = s0 * id_a + c0 * iq_a;
        const float ia = alpha_a + adc_drift[0];
        const float ib = -0.5f * alpha_a + 0.8660254037844386f * beta_a + adc_drift[1];
        const float ic = -0.5f * alpha_a - 0.8660254037844386f * beta_a + adc_drift[2];

        DriveFrame f = {.phase_adc = {0.5f + ia / 165.0f, 0.5f + ib / 165.0f, 0.5f + ic / 165.0f},
                        .bus_v = bus_v,
                        .now_us = step * 25u,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};

        const bool ref_tick = (step % 40u) == 0u;
        if (ref_tick) {
            if (state.sample.sensorless.valid) {
                const float max_step = 50.0f * 0.001f;
                prof_mech += fmaxf(-max_step, fminf(max_step, goal_mech - prof_mech));
                const float meas_mech = state.sample.sensorless.velocity_rad_s / 7.0f;
                const double meas_pos_m = state.sample.sensorless.position_rad / 7.0;
                const float err_mech = prof_mech - meas_mech;
                const float delta_pos = pos_ready
                                            ? prof_mech * 0.001f - (float)(meas_pos_m - prev_pos_m)
                                            : err_mech * 0.001f;
                prev_pos_m = meas_pos_m;
                pos_ready = true;
                vel_int = fmaxf(-10.0f, fminf(10.0f, vel_int + 1.5f * delta_pos));
                ref.iq_a = fmaxf(-10.0f, fminf(10.0f, 0.06f * err_mech + vel_int));
                ref.sensorless_velocity_rad_s = prof_mech * 7.0f;
            } else {
                ref.iq_a = 0.0f;
                ref.sensorless_velocity_rad_s = 0.0f;
            }
        }

        current_loop_step_ex(&state, &f, &ref, true, ref_tick || step == 1u);
        assert(!state.pending_faults);
        assert(state.sample.output.gate_enabled);

        if (state.sample.sensorless.stage == 4u && !state.sensorless.hfi_active)
            reached_high_pure = true;
        if (t_s >= 4.8f && t_s <= 6.8f && state.sensorless.hfi_active && !prev_hfi_active)
            ++prewarm_rearms;
        prev_hfi_active = state.sensorless.hfi_active;

        const float est_rpm = (state.sample.sensorless.velocity_rad_s / 7.0f) * (60.0f / tau);
        if (t_s >= 4.1f && t_s <= 4.75f) {
            est_700_min = fminf(est_700_min, est_rpm);
            est_700_max = fmaxf(est_700_max, est_rpm);
        }
        if (t_s >= 6.2f && t_s <= 6.75f) {
            est_288_min = fminf(est_288_min, est_rpm);
            est_288_max = fmaxf(est_288_max, est_rpm);
            if (state.sensorless.hfi_active && state.sensorless.output.hfi.valid)
                prewarm_locked = true;
        }
        if (t_s >= 7.9f && t_s <= 8.45f) {
            est_180_min = fminf(est_180_min, est_rpm);
            est_180_max = fmaxf(est_180_max, est_rpm);
            if (state.sample.sensorless.stage == 2u && state.sensorless.blend <= 0.0f)
                downshifted_low = true;
        }

        const float active_duty[3] = {queued_duty[0], queued_duty[1], queued_duty[2]};
        const bool active_gate = queued_gate;
        for (unsigned ph = 0u; ph < 3u; ++ph)
            queued_duty[ph] = state.sample.output.duty[ph];
        queued_gate = state.sample.output.gate_enabled;

        for (unsigned s = 0u; s < 4u; ++s) {
            const float sub_dt = dt * 0.25f;
            const float te = remainderf((float)(theta_m * 7.0), tau);
            const float c = cosf(te), sn = sinf(te);
            const float ialpha = c * id_a - sn * iq_a;
            const float ibeta = sn * id_a + c * iq_a;
            const float iph[3] = {ialpha,
                                  -0.5f * ialpha + 0.8660254037844386f * ibeta,
                                  -0.5f * ialpha - 0.8660254037844386f * ibeta};
            float v_leg[3];
            for (unsigned ph = 0u; ph < 3u; ++ph) {
                if (!active_gate) {
                    v_leg[ph] = 0.5f * bus_v;
                } else {
                    const float d_eff = fmaxf(0.0f, fminf(1.0f, active_duty[ph] + skew_frac[ph]));
                    const float ratio = fmaxf(-1.0f, fminf(1.0f, iph[ph] / 0.12f));
                    v_leg[ph] = d_eff * bus_v - (td_s / dt) * (bus_v + 4.4f) * ratio;
                }
            }
            const float va = (2.0f * v_leg[0] - v_leg[1] - v_leg[2]) * (1.0f / 3.0f);
            const float vb = (v_leg[1] - v_leg[2]) * 0.5773502691896258f;
            const float vd = c * va + sn * vb;
            const float vq = -sn * va + c * vb;
            const float omega_e = omega_m * 7.0f;
            const float ld_eff = ld_h / fmaxf(0.5f, fminf(1.5f, 1.0f + 0.05f * id_a));
            id_a += ((vd - r_ohm * id_a + omega_e * lq_h * iq_a) / ld_eff) * sub_dt;
            iq_a += ((vq - r_ohm * iq_a - omega_e * (ld_eff * id_a + flux_wb)) / lq_h) * sub_dt;
            const float tau_e = 1.5f * 7.0f * (flux_wb * iq_a + (ld_eff - lq_h) * id_a * iq_a);
            const float tau_fric = 0.002f * tanhf(omega_m * 5.0f) + 1.5e-5f * omega_m;
            omega_m += ((tau_e - tau_fric) / 2.5e-5f) * sub_dt;
            theta_m += (double)omega_m * (double)sub_dt;
        }
    }
    assert(reached_high_pure);
    assert(prewarm_locked);
    assert(prewarm_rearms == 1u);
    assert(downshifted_low);
    assert(est_700_max - est_700_min < 25.0f);
    assert(est_288_max - est_288_min < 45.0f);
    assert(est_180_max - est_180_min < 45.0f);
}

static void check_deadtime_compensation(void) {
    CurrentControllerConfig invalid_low = config.current;
    invalid_low.deadtime_compensation = -0.01f;
    assert(!current_controller_validate(&invalid_low));
    CurrentControllerConfig invalid_high = config.current;
    invalid_high.deadtime_compensation = 2.01f;
    assert(!current_controller_validate(&invalid_high));

    CurrentLoopState st_no_hw, st_zero_gain, st_default, st_double;
    DriveSetpoint ref_no_hw = prepare(&st_no_hw);
    st_no_hw.config.deadtime_fraction = 0.0f;

    DriveSetpoint ref_zero = prepare(&st_zero_gain);
    ref_zero.current.deadtime_compensation = 0.0f;

    DriveSetpoint ref_def = prepare(&st_default);
    ref_def.current.deadtime_compensation = 0.55f;

    DriveSetpoint ref_dbl = prepare(&st_double);
    ref_dbl.current.deadtime_compensation = 1.10f;

    DriveFrame next = frame();
    next.now_us = next.motor_sample_us = 50u;
    next.motor_angle_rad = 0.2f;
    current_loop_step(&st_no_hw, &next, &ref_no_hw);
    current_loop_step(&st_zero_gain, &next, &ref_zero);
    current_loop_step(&st_default, &next, &ref_def);
    current_loop_step(&st_double, &next, &ref_dbl);

    assert(st_zero_gain.observer_dt_comp_alpha_v == 0.0f);
    assert(st_zero_gain.observer_dt_comp_beta_v == 0.0f);
    for (unsigned ph = 0u; ph < 3u; ++ph)
        assert(st_zero_gain.sample.output.duty[ph] == st_no_hw.sample.output.duty[ph]);

    const float comp_def =
        hypotf(st_default.observer_dt_comp_alpha_v, st_default.observer_dt_comp_beta_v);
    const float comp_dbl =
        hypotf(st_double.observer_dt_comp_alpha_v, st_double.observer_dt_comp_beta_v);
    assert(comp_def > 0.05f);
    assert(fabsf(comp_dbl - 2.0f * comp_def) < 1e-5f);
}

static void check_sensorless_40khz_hfi_id_reference_tracking(void) {
    const float tau = 6.283185307179586f;
    const float r_ohm = 0.165f, ld_h = 63e-6f, lq_h = 98e-6f, flux_wb = 0.0027385391f;
    const float bw_rad_s = tau * 350.0f;
    const CurrentLoopConfig sl_cfg = {
        .current = {.kp_d = bw_rad_s * ld_h,
                    .kp_q = bw_rad_s * lq_h,
                    .ki = bw_rad_s * r_ohm,
                    .current_limit_a = 40.0f,
                    .feedforward = true,
                    .deadtime_compensation = 0.55f,
                    .angle_delay_cycles = 1.5f,
                    .resistance_ohm = r_ohm,
                    .inductance_d_h = ld_h,
                    .inductance_q_h = lq_h,
                    .flux_wb = flux_wb},
        .adc_current_scale_a = {165.0f, 165.0f, 165.0f},
        .adc_offset_tolerance = 0.05f,
        .adc_rail = 0.0005f,
        .pole_pairs = 7.0f,
        .control_interval_limit_us = 38u,
        .sample_period_us = 25u,
        .current_divider = 1u,
        .offset_samples = 1u,
        .fault_enabled_mask = UINT32_MAX,
        .sensorless_policy = {CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED,
                              CAL_POLICY_ENABLED},
        .phase_current_protection_enabled = true,
        .offset_fault_enabled = true,
        .deadtime_fraction = 0.004f,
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
    };
    CurrentLoopState state;
    assert(current_loop_init(&state, &sl_cfg));

    const SensorlessConfig scfg = {
        .source = ROTOR_OBSERVER_FLUX,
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
                .inverse_saliency = false},
    };
    DriveSetpoint ref = {
        .current = sl_cfg.current,
        .modulation = {.duty_min = 0.04f, .duty_max = 0.99f},
        .sensorless_config = scfg,
        .encoder_direction = 1.0f,
        .pole_pairs = sl_cfg.pole_pairs,
        .flux_pll_hz = sl_cfg.flux_observer.pll_bandwidth_hz,
        .sensorless = true,
    };

    DriveFrame initial = frame();
    initial.motor_valid = false;
    initial.output_valid = false;
    current_loop_step(&state, &initial, &ref);
    assert(state.sample.output.offset_ready && !state.sample.output.gate_enabled);
    ref.enabled = true;

    double theta_m = 0.35;
    float omega_m = 0.0f, id_a = 0.0f, iq_a = 0.0f;
    float queued_duty[3] = {0.5f, 0.5f, 0.5f};
    bool queued_gate = false;
    const float bus_v = 48.0f, dt = 25e-6f, td_s = 100e-9f;
    bool hfi_locked = false;
    unsigned lock_step = 0u;
    float max_id_feedback = -1e9f, min_id_feedback = 1e9f;

    for (unsigned step = 1u; step <= 26000u; ++step) {
        const float te0 = remainderf((float)(theta_m * 7.0), tau);
        const float c0 = cosf(te0), s0 = sinf(te0);
        const float alpha_a = c0 * id_a - s0 * iq_a;
        const float beta_a = s0 * id_a + c0 * iq_a;
        const float ia = alpha_a;
        const float ib = -0.5f * alpha_a + 0.8660254037844386f * beta_a;
        const float ic = -0.5f * alpha_a - 0.8660254037844386f * beta_a;

        DriveFrame f = {.phase_adc = {0.5f + ia / 165.0f, 0.5f + ib / 165.0f, 0.5f + ic / 165.0f},
                        .bus_v = bus_v,
                        .now_us = step * 25u,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};

        const bool ref_tick = (step % 40u) == 0u;
        if (ref_tick) {
            if (state.sample.sensorless.valid) {
                if (!hfi_locked) {
                    hfi_locked = true;
                    lock_step = step;
                }
                const float sweep_t = (float)(step - lock_step) * dt;
                ref.id_a = 1.0f * sinf(tau * 25.0f * sweep_t);
            } else {
                ref.id_a = 0.0f;
            }
            ref.iq_a = 0.0f;
            ref.sensorless_velocity_rad_s = 0.0f;
        }

        current_loop_step_ex(&state, &f, &ref, true, ref_tick || step == 1u);
        assert(!state.pending_faults);
        assert(state.sample.output.gate_enabled);

        if (hfi_locked && step >= lock_step + 400u) {
            assert(state.sample.sensorless.valid);
            max_id_feedback = fmaxf(max_id_feedback, state.sample.output.id_a);
            min_id_feedback = fminf(min_id_feedback, state.sample.output.id_a);
        }

        const float active_duty[3] = {queued_duty[0], queued_duty[1], queued_duty[2]};
        const bool active_gate = queued_gate;
        for (unsigned ph = 0u; ph < 3u; ++ph)
            queued_duty[ph] = state.sample.output.duty[ph];
        queued_gate = state.sample.output.gate_enabled;

        for (unsigned s = 0u; s < 4u; ++s) {
            const float sub_dt = dt * 0.25f;
            const float te = remainderf((float)(theta_m * 7.0), tau);
            const float c = cosf(te), sn = sinf(te);
            const float ialpha = c * id_a - sn * iq_a;
            const float ibeta = sn * id_a + c * iq_a;
            const float iph[3] = {ialpha,
                                  -0.5f * ialpha + 0.8660254037844386f * ibeta,
                                  -0.5f * ialpha - 0.8660254037844386f * ibeta};
            float v_leg[3];
            for (unsigned ph = 0u; ph < 3u; ++ph) {
                if (!active_gate) {
                    v_leg[ph] = 0.5f * bus_v;
                } else {
                    const float d_eff = fmaxf(0.0f, fminf(1.0f, active_duty[ph]));
                    const float ratio = fmaxf(-1.0f, fminf(1.0f, iph[ph] / 0.12f));
                    v_leg[ph] = d_eff * bus_v - (td_s / dt) * (bus_v + 4.4f) * ratio;
                }
            }
            const float va = (2.0f * v_leg[0] - v_leg[1] - v_leg[2]) * (1.0f / 3.0f);
            const float vb = (v_leg[1] - v_leg[2]) * 0.5773502691896258f;
            const float vd = c * va + sn * vb;
            const float vq = -sn * va + c * vb;
            const float omega_e = omega_m * 7.0f;
            const float ld_eff = ld_h / fmaxf(0.5f, fminf(1.5f, 1.0f + 0.05f * id_a));
            id_a += ((vd - r_ohm * id_a + omega_e * lq_h * iq_a) / ld_eff) * sub_dt;
            iq_a += ((vq - r_ohm * iq_a - omega_e * (ld_eff * id_a + flux_wb)) / lq_h) * sub_dt;
            const float tau_e = 1.5f * 7.0f * (flux_wb * iq_a + (ld_eff - lq_h) * id_a * iq_a);
            const float tau_fric = 0.002f * tanhf(omega_m * 5.0f) + 1.5e-5f * omega_m;
            omega_m += ((tau_e - tau_fric) / 2.5e-5f) * sub_dt;
            theta_m += (double)omega_m * (double)sub_dt;
        }
    }
    assert(max_id_feedback > 0.75f);
    assert(min_id_feedback < -0.75f);
}

static void check_input_power_measurement(void) {
    CurrentLoopState state;
    DriveSetpoint ref = prepare(&state);
    ref.forced = true;
    ref.angle_rad = 0.0f;
    ref.electrical_velocity_rad_s = 0.0f;
    ref.id_a = 4.0f;
    ref.iq_a = 0.0f;
    ref.current.deadtime_compensation = 0.0f;
    const float dt = 50e-6f;
    const float r_ohm = config.current.resistance_ohm;
    const float ld_h = config.current.inductance_d_h;
    float sim_id_a = 0.0f;
    float prev_duty[3] = {0.5f, 0.5f, 0.5f};
    bool prev_gate = false;
    for (unsigned step = 1u; step <= 800u; ++step) {
        DriveFrame f = frame();
        f.now_us = f.motor_sample_us = step * 50u;
        const float cm = step > 400u ? 0.005f : 0.0f;
        f.phase_adc[0] = 0.5f + sim_id_a / 80.0f + cm;
        f.phase_adc[1] = 0.5f - 0.5f * sim_id_a / 80.0f + cm;
        f.phase_adc[2] = 0.5f - 0.5f * sim_id_a / 80.0f + cm;
        current_loop_step(&state, &f, &ref);
        assert(!state.pending_faults && state.sample.output.gate_enabled);
        if (prev_gate) {
            const float va =
                f.bus_v * (2.0f * prev_duty[0] - prev_duty[1] - prev_duty[2]) * (1.0f / 3.0f);
            sim_id_a += ((va - r_ohm * sim_id_a) / ld_h) * dt;
        }
        memcpy(prev_duty, state.sample.output.duty, sizeof(prev_duty));
        prev_gate = state.sample.output.gate_enabled;
    }
    const float expected_w = 1.5f * 4.0f * 4.0f * r_ohm;
    assert(fabsf(state.sample.output.input_power_w - expected_w) < 0.08f);

    ref.enabled = false;
    DriveFrame off_f = frame();
    off_f.now_us = off_f.motor_sample_us = 801u * 50u;
    off_f.phase_adc[0] = 0.5f + 2.0f / 80.0f;
    off_f.phase_adc[1] = 0.5f - 1.0f / 80.0f;
    off_f.phase_adc[2] = 0.5f - 1.0f / 80.0f;
    current_loop_step(&state, &off_f, &ref);
    assert(!state.sample.output.gate_enabled);
    assert(state.sample.output.id_a == 0.0f);
    assert(state.sample.output.iq_a == 0.0f);
    assert(state.sample.output.input_power_w == 0.0f);
}

int main(int argc, char **argv) {
    const bool benchmark = argc == 2 && strcmp(argv[1], "--benchmark") == 0;
    check_angles();
    check_limiter();
    check_faults();
    check_overcurrent_margin();
    check_idle_pause_recovery();
    check_deadtime_compensation();
    check_input_power_measurement();
    if (!benchmark) {
        check_sensorless_40khz_hfi_handoff(ROTOR_OBSERVER_FLUX);
        check_sensorless_40khz_hfi_handoff(ROTOR_OBSERVER_SLIDING_MODE);
        check_sensorless_40khz_hfi_1rpm_closed_loop();
        check_sensorless_40khz_dc_drift_downshift();
        check_sensorless_40khz_hfi_id_reference_tracking();
    }
    populate();
    replay(false, false, benchmark);
    replay(false, true, benchmark);
    replay(true, false, benchmark);
    return 0;
}
