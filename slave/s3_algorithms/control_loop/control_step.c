#include "control_step.h"
#include "drive.h"

bool control_step(DriveState *state, const ControlStepInput *input, ControlStepOutput *output) {
    if (!state || !input || !output)
        return false;
    const bool prev_enable = state->command.enable;
    if (!input->output_permitted)
        state->command.enable = false;
    control_loop_step(state, input->elapsed_us);
    state->command.enable = prev_enable;
    *output = (ControlStepOutput){.id_a = state->command.id_a,
                                  .iq_a = state->held_iq_a,
                                  .forced_velocity_rad_s = state->forced_velocity_rad_s,
                                  .mode_status = state->previous_output.mode_status,
                                  .faults = state->faults | state->policy_faults,
                                  .active = input->output_permitted && state->command.valid &&
                                            state->command.enable && !state->calibrating &&
                                            !(state->faults | state->policy_faults)};
    return true;
}
