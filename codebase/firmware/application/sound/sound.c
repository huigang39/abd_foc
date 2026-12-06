#include "sound.h"
#include "drive.h"

void sound_step(DriveState *state, uint32_t now_us) {
    const DriveCommand *command = &state->command;
    if (!command->valid || !command->enable || command->calibrate || command->cancel_zero ||
        state->calibrating || state->torque.zero.active || state->faults || state->policy_faults ||
        control_mode_is_open_loop(command->mode) || command->mode == CONTROL_MODE_HM ||
        !state->aligned || !state->sample.output.offset_ready) {
        const uint32_t sequence = state->sound.sequence + 1u;
        state->sound = (SoundFrame){.sequence = sequence};
        state->sound_synthesis = (SoundSynthesis){0};
        return;
    }
    sound_prepare(&state->sound_synthesis, &state->sound, &command->sound, now_us,
        state->config.task_period_us[TASK_SOUND],
        state->config.sample_period_us * state->config.current_divider,
        state->config.current.current_limit_a);
}
