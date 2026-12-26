#include "drive.h"
#include "fault.h"
#include "position_reference.h"
#include "position_tracker.h"
#include <assert.h>
#include <math.h>

static const double turn = 6.28318530717958647692;
static uint32_t fault;

void fault_trip(DriveState *state, uint32_t faults, DriveOutput *output) {
    assert(output == &state->previous_output);
    fault = faults;
}

static void track_axes(void) {
    PositionTracker motor = {0}, output = {0};
    position_tracker_update(&motor, NAN, true);
    assert(!motor.initialized && !motor.valid);
    assert(position_tracker_radians(&motor, 1) == 0);
    position_tracker_update(&motor, -0.01f, true);
    position_tracker_update(&output, 0.01f, true);
    position_tracker_update(&motor, 0.02f, false);
    assert(!motor.valid && motor.turns == 0);
    position_tracker_update(&motor, 0.02f, true);
    position_tracker_update(&output, -0.02f, true);
    assert(motor.valid && motor.turns == 1);
    assert(output.valid && output.turns == -1);
    assert(fabs(position_tracker_radians(&motor, -1) + turn + 0.02) < 1e-6);
    assert(fabs(position_tracker_radians(&output, 1) + 0.02) < 1e-6);
    position_tracker_update(&motor, 6.27f, true);
    assert(motor.turns == 0);
    motor.turns = INT64_MAX;
    position_tracker_update(&motor, 0.1f, true);
    assert(motor.turns == INT64_MAX);
    motor.turns = INT64_MIN;
    position_tracker_update(&motor, 6.25f, true);
    assert(motor.turns == INT64_MIN);
}

static void align_reference(void) {
    DriveState state = {0};
    state.config.position_offset_rad = 0.125f;
    state.position_rad = 4 * turn;
    state.sample.output_position_rad = turn - 0.25;
    state.sample.output.output_position_valid = true;
    state.previous_output.position_valid = true;
    position_reference_update(&state, 1000);
    assert(state.position_origin_ready);
    assert(fabs(state.position_rad + 0.125) < 1e-9);
    state.position_rad = 5 * turn;
    position_reference_update(&state, 1000);
    assert(fabs(state.position_rad - turn + 0.125) < 1e-9);
    state.command.valid = true;
    state.config.output_zero_enabled = true;
    state.position_zero_requested = true;
    state.sample.output.gate_enabled = true;
    state.position_rad = 5 * turn;
    position_reference_update(&state, 1000);
    assert(!state.position_zero_requested && state.config.position_offset_rad == 0.125f);
    state.position_zero_requested = true;
    state.sample.output.gate_enabled = false;
    state.position_rad = 5 * turn;
    position_reference_update(&state, 1000);
    assert(!state.position_zero_requested && state.position_rad == 0);
    state.position_rad = 5 * turn;
    position_reference_update(&state, 1000);
    assert(fabs(state.position_rad) < 1e-9);
}

static void wait_for_feedback(void) {
    DriveState state = {0};
    state.command.valid = true;
    state.config.output_zero_enabled = true;
    state.position_zero_requested = true;
    position_reference_update(&state, 999999);
    assert(fault == 0 && state.position_zero_requested);
    position_reference_update(&state, 1);
    assert(fault == FAULT_ENCODER_TIMEOUT && !state.position_zero_requested);
}

int main(void) {
    track_axes();
    align_reference();
    wait_for_feedback();
    return 0;
}
