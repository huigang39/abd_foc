#ifndef FAULT_CALIBRATION_H
#define FAULT_CALIBRATION_H

static void fault_calibration_check(DriveState *drive_state, FaultDiagnostics *result) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveCommand *cmd = &drive_state->command;

    if (drive_config->electrical_fault_enabled && !cmd->sensorless &&
        !control_mode_is_open_loop(cmd->mode) && cmd->mode != CONTROL_MODE_HM &&
        drive_config->angle_source == ANGLE_ENCODER &&
        (!drive_state->aligned || !isfinite(drive_state->electrical_offset_rad) ||
         (drive_state->encoder_direction != 1 && drive_state->encoder_direction != -1)))
        result->active |= FAULT_ELECTRICAL_OFFSET;
    if (drive_config->electrical_fault_latched && !cmd->sensorless &&
        !control_mode_is_open_loop(cmd->mode) && cmd->mode != CONTROL_MODE_HM)
        result->latched |= FAULT_ELECTRICAL_OFFSET;
}

static uint32_t calibration_response(DriveState *state, uint32_t events, DriveOutput *out) {
    const bool zero = (events & FAULT_TORQUE_ZERO) != 0;
    if (!zero && !(events & FAULT_CALIBRATION))
        return events;
    const uint32_t raw_reason = zero ? state->torque.zero.error : state->calibration_error;
    const uint32_t event_bit = zero ? FAULT_TORQUE_ZERO : FAULT_CALIBRATION;
    if (!raw_reason || raw_reason > CAL_REASON_COUNT)
        return events & ~event_bit;
    const uint8_t reason = (uint8_t)raw_reason;
    if (!zero && sensorless_reason(reason)) {
        state->calibrating = false;
        drive_state_disable(state, out);
        return sensorless_response(
            state, (events & ~(uint32_t)FAULT_CALIBRATION) | FAULT_SENSORLESS_CONTROL, reason);
    }
    state->calibrating = false;
    drive_state_disable(state, out);
    events &= ~event_bit;
    const unsigned idx = fault_reason_index(reason);
    if (idx >= FAULT_CANONICAL_COUNT)
        return events;
    const uint8_t flags = state->config.calibration_fault_policy[reason];
    const bool has_policy = (flags & CAL_POLICY_ENABLED) != 0u;
    if (!has_policy && !(state->config.fault_enabled_mask & event_bit))
        return events;
    if (has_policy && (flags & CAL_POLICY_SILENT)) {
        if (!zero)
            state->calibration_error = 0u;
        return events;
    }
    const unsigned slot = fault_canonical_slot(idx);
    const bool warning = has_policy ? ((flags & CAL_POLICY_WARNING) != 0u)
                                    : ((state->config.fault_warning_mask & event_bit) != 0u);
    const bool restart = has_policy ? ((flags & CAL_POLICY_RESTART) != 0u)
                                    : ((state->config.fault_restart_mask & event_bit) != 0u);
    const bool brake = has_policy ? ((flags & CAL_POLICY_BRAKE) != 0u)
                                  : ((state->config.fault_brake_mask & event_bit) != 0u);
    if (warning) {
        fault_words_set_slot(state->reason_warning_words, slot);
        if (restart)
            fault_words_set_slot(state->reason_warning_restart_words, slot);
        state->ignored_faults |= event_bit;
    } else {
        if (!fault_words_has_slot(state->reason_fault_words, slot)) {
            fault_words_set_slot(state->reason_fault_words, slot);
            if (restart)
                fault_words_set_slot(state->reason_restart_words, slot);
            if (brake)
                fault_words_set_slot(state->reason_brake_words, slot);
        }
        state->faults |= event_bit;
    }
    return events;
}

#endif
