#include "actuator.h"
#include "angle_math.h"
#include "current_loop.h"
#include "fault_flags.h"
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
                assert(current_controller_step(
                    &gains, &state, phase, 0, x, y, voltage_limit, 1.e-8f, &out));
                assert(fabsf(out.alpha_v - x * scale) < 2.e-6f);
                assert(fabsf(out.beta_v - y * scale) < 2.e-6f);
            }
        }
    }
    CurrentControllerState state = {0};
    CurrentControllerOutput out;
    assert(!current_controller_step(&gains, &state, phase, 0, FLT_MAX, FLT_MAX, 48, .001f, &out));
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
               voltage    ? "V/F"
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
    current_loop_step(&state, &next, &ref);
    assert(!state.pending_faults && !state.monitor.events && !state.sample.output.gate_enabled);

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

int main(int argc, char **argv) {
    const bool benchmark = argc == 2 && strcmp(argv[1], "--benchmark") == 0;
    check_angles();
    check_limiter();
    check_faults();
    check_overcurrent_margin();
    check_idle_pause_recovery();
    populate();
    replay(false, false, benchmark);
    replay(false, true, benchmark);
    replay(true, false, benchmark);
    return 0;
}
