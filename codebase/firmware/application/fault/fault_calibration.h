#ifndef ABD_FAULT_CALIBRATION_H
#define ABD_FAULT_CALIBRATION_H

/* 校准 | Internal to fault.c */
static void fault_calibration_check(DriveState *drive_state, FaultDiagnostics *result) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveCommand *cmd = &drive_state->command;

    if (drive_config->electrical_fault_enabled && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) &&
        cmd->mode != CONTROL_MODE_HM && drive_config->angle_source == ANGLE_ENCODER &&
        (!drive_state->aligned || !isfinite(drive_state->electrical_offset_rad) ||
         (drive_state->encoder_direction != 1 && drive_state->encoder_direction != -1)))
        result->active |= FAULT_ELECTRICAL_OFFSET;
    if (drive_config->electrical_fault_latched && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) &&
        cmd->mode != CONTROL_MODE_HM)
        result->latched |= FAULT_ELECTRICAL_OFFSET;
}

/* A measurement failure always terminates the current operation. Only an
 * explicitly configured rule can add a latched trip or request braking.
 * Consume only the matching calibration bits, leaving simultaneous physical
 * protection events to the regular fault path. */
static uint32_t calibration_response(DriveState *state, uint32_t events, DriveOutput *out) {
    const bool zero = (events & FAULT_TORQUE_ZERO) != 0;
    if (!zero && !(events & FAULT_CALIBRATION)) return events;
    const uint32_t reason = zero ? state->torque.zero.error : state->calibration_error;
    if (!reason || reason > 255u) return events;
    if (!zero && sensorless_reason(reason)) {
        state->calibrating = false;
        drive_state_disable(state, out);
        return sensorless_response(state, (events & ~(uint32_t)FAULT_CALIBRATION) |
                                   FAULT_SENSORLESS_CONTROL, (uint8_t)reason);
    }
    const uint8_t flags = state->config.calibration_fault_policy[reason];
    uint32_t bit = zero ? FAULT_TORQUE_ZERO : FAULT_CALIBRATION;
    if (!zero && reason <= 5u)
        bit = FAULT_CALIBRATION_TRAVEL << (reason - 1u);
    state->calibrating = false;
    drive_state_disable(state, out);
    if (!(flags & CAL_POLICY_ENABLED)) return events;
    events &= ~(bit | (zero ? FAULT_TORQUE_ZERO : FAULT_CALIBRATION));
    if (flags & (CAL_POLICY_REPORT | CAL_POLICY_WARNING)) {
        state->ignored_faults |= bit;
        if (flags & CAL_POLICY_RESTART) state->calibration_warning_restart |= bit;
    }
    if (!(flags & CAL_POLICY_REPORT)) {
        if (!(state->faults & bit)) {
            state->calibration_latched_reason = (uint8_t)reason;
            if (flags & CAL_POLICY_RESTART) state->calibration_restart_mask |= bit;
            if (flags & CAL_POLICY_BRAKE) state->calibration_brake_mask |= bit;
        }
        state->faults |= bit;
    }
    return events;
}

#endif
