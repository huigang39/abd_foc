#include "torque_dob.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static float update(TorqueDobConfig config, TorqueDobState *state, float actual_nm, bool limited) {
    TorqueFilterConfig filter = {0};
    float compensation_nm = NAN;
    assert(torque_dob_step(&config, &filter, state, actual_nm, 0, 0, 0, 0,
                           60, limited, 0.001f, &compensation_nm));
    return compensation_nm;
}

int main(void) {
    TorqueDobConfig config = {.gain = 1, .cutoff_hz = 16, .limit_nm = 6,
                              .inertia_output_kg_m2 = 0.067f};
    TorqueDobState state = {.ready = true, .actual_filtered = 1, .estimate_nm = 1};
    assert(torque_dob_validate(&config));
    assert(fabsf(update(config, &state, 1, false) - 0.006f) < 1e-6f);
    torque_dob_reset(&state);
    state.ready = true;
    state.actual_filtered = state.estimate_nm = 1;
    config.slew_nm_s = 12;
    assert(fabsf(update(config, &state, 1, false) - 0.012f) < 1e-6f);
    state.actual_filtered = state.estimate_nm = -1;
    state.compensation_nm = 1;
    assert(fabsf(update(config, &state, -1, false) - 0.988f) < 1e-6f);
    state.compensation_nm = 1;
    assert(fabsf(update(config, &state, 1, true) - 0.988f) < 1e-6f);
    for (unsigned i = 0; i < 2000; ++i)
        assert(fabsf(update(config, &state, 100, false)) <= config.limit_nm);
    config.gain = 0;
    assert(update(config, &state, 1, false) == 0);
    assert(!state.ready && state.compensation_nm == 0);
    config.slew_nm_s = -1;
    assert(!torque_dob_validate(&config));
    config.slew_nm_s = NAN;
    assert(!torque_dob_validate(&config));
    config.slew_nm_s = INFINITY;
    assert(!torque_dob_validate(&config));
    puts("Torque DOB slew, reversal, saturation and reset checks passed");
    return 0;
}
