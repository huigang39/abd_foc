#include "drive_internal.h"

void drive_command(DriveState *s, const DriveCommand *command) {
    s->command = *command;
    s->reset_pending |= command->reset_fault;
    if (command->enable != s->was_enable || command->mode != s->previous_mode) {
        ++s->mode_sequence;
        drive_off(s, &s->previous_output);
        s->was_enable = command->enable;
        s->previous_mode = command->mode;
    }
    if (!command->calibrate) {
        s->calibrating = false;
        s->was_calibrate = false;
    }
}

void drive_setpoint(DriveState *s, DriveSetpoint *ref) {
    const DriveCommand *cmd = &s->command;
    const DriveConfig *c = &s->config;
    drive_finish(s, &s->previous_output);
    *ref = (DriveSetpoint){.current = c->current,
                           .modulation = c->modulation,
                           .status = s->previous_output,
                           .reset_sequence = s->reset_sequence,
                           .mode_sequence = s->mode_sequence,
                           .electrical_offset_rad = s->electrical_offset_rad,
                           .encoder_direction = s->encoder_direction};
    const uint32_t blocking =
        s->faults | (s->policy_faults & ~(s->calibrating ? (uint32_t)FAULT_ELECTRICAL_OFFSET : 0u));
    if (blocking || !s->sample.output.offset_ready || !cmd->valid || s->reset_pending ||
        (cmd->enable && cmd->calibrate))
        return;
    if (s->calibrating && cmd->calibrate) {
        ref->forced = true;
        ref->angle_rad = s->calibration_angle_rad;
        ref->id_a = s->calibration_id_a;
    } else if (cmd->enable && !cmd->calibrate) {
        if (c->angle_source == ANGLE_ENCODER && !s->aligned)
            return;
        ref->forced = c->angle_source == ANGLE_FORCED;
        ref->angle_rad = cmd->forced_angle_rad;
        if (cmd->mode == MODE_CURRENT) {
            ref->id_a = cmd->id_a;
            ref->iq_a = cmd->iq_a;
        } else if (cmd->mode == MODE_SPEED) {
#if ABD_ENABLE_SPEED
            ref->output_feedback_required = c->speed_output_axis;
            if (!s->speed_valid)
                return;
            ref->iq_a = s->held_iq_a;
#else
            return;
#endif
        } else
            return;
    } else
        return;
    ref->enabled =
        isfinite(ref->id_a) && isfinite(ref->iq_a) && (!ref->forced || isfinite(ref->angle_rad));
}
