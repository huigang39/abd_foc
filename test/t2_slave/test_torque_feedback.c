#include "torque_controller.h"
#include <assert.h>
#include <float.h>
#include <math.h>
#include <stdio.h>

static void response(TorqueControllerConfig config, double *measurement_phase, double *rate_phase) {
    TorqueControllerState state = {0};
    double measured_sin = 0, measured_cos = 0, rate_sin = 0, rate_cos = 0;
    for (unsigned i = 0; i < 3000; ++i) {
        const double phase = 6.283185307179586 * 50.0 * i * 0.001;
        assert(torque_controller_feedback(&config, &state, (float)sin(phase), 0.001f));
        if (i < 1000)
            continue;
        measured_sin += state.measured_nm * sin(phase);
        measured_cos += state.measured_nm * cos(phase);
        rate_sin += state.measured_rate_nm_s * sin(phase);
        rate_cos += state.measured_rate_nm_s * cos(phase);
    }
    *measurement_phase = atan2(measured_cos, measured_sin);
    *rate_phase = atan2(rate_cos, rate_sin);
}

static void invalid_samples_preserve_filter_state(void) {
    TorqueControllerConfig config = {.enabled = true};
    TorqueControllerState state = {0};
    assert(!torque_controller_feedback(&config, NULL, 1, 0.001f));
    assert(torque_controller_feedback(&config, &state, FLT_MAX, 0.001f));
    assert(!torque_controller_feedback(&config, &state, -FLT_MAX, 0.001f));
    assert(state.ready && state.measured_nm == FLT_MAX && state.measured_rate_nm_s == 0);
    assert(torque_controller_feedback(&config, &state, FLT_MAX, 0.001f));
    torque_controller_reset(&state);
    assert(torque_controller_feedback(&config, &state, 1, 0.001f));
    assert(!torque_controller_feedback(&config, &state, FLT_MAX, 0.001f));
    assert(!torque_controller_feedback(&config, &state, 2, FLT_MAX));
    assert(!torque_controller_feedback(&config, &state, NAN, 0.001f));
    assert(state.measured_nm == 1 && state.measured_rate_nm_s == 0);
    assert(torque_controller_feedback(&config, &state, 2, 0.001f));
    assert(state.measured_nm > 1 && state.measured_nm < 2);
}

int main(void) {
    invalid_samples_preserve_filter_state();
    TorqueControllerConfig config = {.enabled = true};
    double original_measurement, original_rate, faster_measurement, faster_rate;
    response(config, &original_measurement, &original_rate);
    config.measurement_cutoff_hz = 400;
    config.rate_cutoff_hz = 400;
    response(config, &faster_measurement, &faster_rate);
    assert(faster_measurement > original_measurement + 0.08);
    assert(faster_rate > original_rate + 0.3);
    TorqueControllerState state = {0};
    for (unsigned i = 0; i < 3000; ++i)
        assert(torque_controller_feedback(&config, &state, i * 0.001f, 0.001f));
    assert(fabsf(state.measured_rate_nm_s - 1) < 0.001f);
    config.rate_cutoff_hz = -1;
    assert(!torque_controller_validate(&config));
    assert(!torque_controller_feedback(&config, &state, 0, 0.001f));
    config.rate_cutoff_hz = NAN;
    assert(!torque_controller_validate(&config));
    config.rate_cutoff_hz = 100;
    config.measurement_cutoff_hz = 451;
    assert(!torque_controller_validate(&config));
    config.measurement_cutoff_hz = INFINITY;
    assert(!torque_controller_validate(&config));
    printf("Feedback phase gain at 50 Hz: measurement %.2f deg, derivative %.2f "
           "deg\n",
           (faster_measurement - original_measurement) * 180 / 3.141592653589793,
           (faster_rate - original_rate) * 180 / 3.141592653589793);
    return 0;
}
