#include "torque_controller.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static float update(TorqueControllerConfig config, TorqueControllerState *state, float target_nm) {
    float output_nm = NAN;
    assert(torque_controller_step(&config, state, target_nm, 0, 0, -10, 10, 0.001f, &output_nm));
    assert(fabsf(output_nm) <= 10);
    return output_nm;
}

static void prepare(TorqueControllerState *state) {
    torque_controller_reset(state);
    assert(state->filtered_reference_nm == 0);
    const TorqueControllerConfig config = {0};
    assert(torque_controller_feedback(&config, state, 0, 0.001f));
}

int main(void) {
    TorqueControllerConfig config = {.enabled = true, .limit_nm = 10};
    TorqueControllerState state;
    prepare(&state);
    assert(torque_controller_validate(&config));
    assert(update(config, &state, 5) == 5);
    assert(update(config, &state, -5) == -5);
    prepare(&state);
    config.reference_cutoff_hz = 30;
    float previous_nm = 0;
    for (unsigned i = 0; i < 1000; ++i) {
        const float output_nm = update(config, &state, 5);
        assert(output_nm >= previous_nm && output_nm <= 5);
        previous_nm = output_nm;
    }
    assert(fabsf(previous_nm - 5) < 1e-5f);
    prepare(&state);
    config.slew_nm_s = 5;
    previous_nm = 0;
    for (unsigned i = 0; i < 3000; ++i) {
        const float output_nm = update(config, &state, i < 1500 ? 20 : -20);
        assert(fabsf(output_nm - previous_nm) <= 0.005001f);
        assert(state.limited);
        previous_nm = output_nm;
    }
    config.reference_cutoff_hz = -1;
    assert(!torque_controller_validate(&config));
    config.reference_cutoff_hz = NAN;
    assert(!torque_controller_validate(&config));
    prepare(&state);
    puts("Torque reference bypass, convergence, slew, clamp and reset checks passed");
    return 0;
}
