#ifndef FAULT_SOFTWARE_H
#define FAULT_SOFTWARE_H

#include "math_constants.h"

static uint32_t sensorless_response(DriveState *state, uint32_t events, uint8_t reason) {
    const uint32_t bit = FAULT_SENSORLESS_CONTROL;
    if (!(events & bit))
        return events;
    const unsigned idx =
        sensorless_reason(reason) ? fault_reason_index(reason) : FAULT_CANONICAL_COUNT;
    if (idx >= FAULT_CANONICAL_COUNT)
        return events & ~bit;
    const DriveConfig *config = &state->config;
    const uint8_t flags = config->calibration_fault_policy[reason];
    const bool has_policy = (flags & CAL_POLICY_ENABLED) != 0u;
    if (!has_policy && !(config->fault_enabled_mask & bit))
        return events & ~bit;
    if (has_policy && (flags & CAL_POLICY_SILENT))
        return events & ~bit;
    const unsigned slot = fault_canonical_slot(idx);
    state->sensorless_fault_reason = reason;
    const bool warning = has_policy ? ((flags & CAL_POLICY_WARNING) != 0u)
                                    : ((config->fault_warning_mask & bit) != 0u);
    const bool restart = has_policy ? ((flags & CAL_POLICY_RESTART) != 0u)
                                    : ((config->fault_restart_mask & bit) != 0u);
    const bool brake =
        has_policy ? ((flags & CAL_POLICY_BRAKE) != 0u) : ((config->fault_brake_mask & bit) != 0u);
    if (warning) {
        fault_words_set_slot(state->reason_warning_words, slot);
        if (restart)
            fault_words_set_slot(state->reason_warning_restart_words, slot);
        state->ignored_faults |= bit;
    } else {
        if (!fault_words_has_slot(state->reason_fault_words, slot)) {
            fault_words_set_slot(state->reason_fault_words, slot);
            if (restart)
                fault_words_set_slot(state->reason_restart_words, slot);
            if (brake)
                fault_words_set_slot(state->reason_brake_words, slot);
        }
        state->faults |= bit;
    }
    return events & ~bit;
}

static void overvelocity_reset(DriveState *drive_state) {
    drive_state->overvelocity_have_angle = false;
    drive_state->overvelocity_filtered_rad_s = 0.0f;
    drive_state->overvelocity_elapsed_us = 0u;
}

static void overvelocity_check(DriveState *drive_state,
                               const DriveFrame *sample_frame,
                               uint32_t elapsed_us,
                               bool running) {
    const DriveConfig *cfg = &drive_state->config;
    if (!cfg->overvelocity_enabled || !fault_enabled(cfg, FAULT_OVERVELOCITY) || !running ||
        !elapsed_us || cfg->overvelocity_limit_rad_s <= 0.0f) {
        overvelocity_reset(drive_state);
        if (!cfg->overvelocity_latched)
            drive_state->overvelocity_active = false;
        return;
    }
    const float dt = (float)elapsed_us * 1e-6f;
    float velocity_abs = isfinite(drive_state->previous_output.velocity_rad_s)
                             ? fabsf(drive_state->previous_output.velocity_rad_s)
                             : 0.0f;
    if (sample_frame->motor_valid && isfinite(sample_frame->motor_angle_rad) && cfg->ratio > 0.0f) {
        if (!drive_state->overvelocity_have_angle) {
            drive_state->overvelocity_prev_angle = sample_frame->motor_angle_rad;
            drive_state->overvelocity_have_angle = true;
        } else {
            const float delta = angle_wrap_signed(sample_frame->motor_angle_rad -
                                                  drive_state->overvelocity_prev_angle);
            drive_state->overvelocity_prev_angle = sample_frame->motor_angle_rad;
            if (dt > 1e-6f && fabsf(delta) < MATH_PI * 0.9f) {
                const float raw_out_rad_s = delta / (dt * cfg->ratio);
                const float alpha = dt / (0.004f + dt);
                drive_state->overvelocity_filtered_rad_s +=
                    alpha * (raw_out_rad_s - drive_state->overvelocity_filtered_rad_s);
                const float motor_based = fabsf(drive_state->overvelocity_filtered_rad_s);
                if (motor_based > velocity_abs)
                    velocity_abs = motor_based;
            }
        }
    } else {
        drive_state->overvelocity_have_angle = false;
        drive_state->overvelocity_filtered_rad_s = 0.0f;
    }
    if (velocity_abs > cfg->overvelocity_limit_rad_s) {
        const uint32_t remaining =
            cfg->overvelocity_duration_us > drive_state->overvelocity_elapsed_us
                ? cfg->overvelocity_duration_us - drive_state->overvelocity_elapsed_us
                : 0u;
        drive_state->overvelocity_elapsed_us += elapsed_us < remaining ? elapsed_us : remaining;
        if (drive_state->overvelocity_elapsed_us >= cfg->overvelocity_duration_us)
            drive_state->overvelocity_active = true;
    } else if (velocity_abs < cfg->overvelocity_limit_rad_s * 0.92f) {
        drive_state->overvelocity_elapsed_us =
            drive_state->overvelocity_elapsed_us > elapsed_us
                ? drive_state->overvelocity_elapsed_us - elapsed_us
                : 0u;
        if (!cfg->overvelocity_latched && drive_state->overvelocity_elapsed_us == 0u)
            drive_state->overvelocity_active = false;
    }
}

static void oscillation_tracker_reset(OscillationTracker *tracker) {
    memset(tracker, 0, sizeof(*tracker));
}

static void oscillation_reset(DriveState *drive_state) {
    oscillation_tracker_reset(&drive_state->oscillation_cmd);
    oscillation_tracker_reset(&drive_state->oscillation_meas);
}

static void stall_reset(DriveState *drive_state) {
    drive_state->stall_accumulator = 0.0f;
    drive_state->stall_accumulator_comp = 0.0f;
}

static void fault_software_reset(DriveState *drive_state) {
    drive_state->overvelocity_active = false;
    overvelocity_reset(drive_state);
    drive_state->oscillation_active = false;
    oscillation_reset(drive_state);
    drive_state->stall_active = false;
    stall_reset(drive_state);
}

static bool sound_injection_active(const DriveState *drive_state, uint32_t now_us) {
    if (drive_state->sample.sound_amplitude_a > 0.0f || drive_state->sound_pcm_active)
        return true;
    if (drive_state->command.sound.amplitude_a > 0.0f &&
        drive_state->command.sound.duration_us != 0u &&
        (uint32_t)(now_us - drive_state->command.sound.received_us) <=
            drive_state->command.sound.duration_us)
        return true;
    if (drive_state->sound.duration_us != 0u &&
        (uint32_t)(now_us - drive_state->sound.received_us) <= drive_state->sound.duration_us) {
        for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i)
            if (drive_state->sound.voices[i].amplitude_a > 0.0f)
                return true;
    }
    return false;
}

static bool oscillation_tracker_step(OscillationTracker *tracker,
                                     float iq_a,
                                     float amplitude_a,
                                     uint32_t needed_reversals,
                                     uint32_t window_us,
                                     uint32_t now_us,
                                     uint32_t elapsed_us) {
    if (!isfinite(iq_a))
        return false;
    if (!tracker->initialized) {
        tracker->initialized = true;
        tracker->mean_a = iq_a;
        tracker->sign = 0;
        tracker->head = tracker->count = 0u;
        return false;
    }
    const float dt = (float)elapsed_us * 1e-6f;
    const float tau = fmaxf(0.04f, (float)window_us * 1e-6f * 0.35f);
    const float alpha = dt / (tau + dt);
    tracker->mean_a += alpha * (iq_a - tracker->mean_a);
    const float ac_a = iq_a - tracker->mean_a;
    int8_t next_sign = 0;
    if (ac_a >= amplitude_a)
        next_sign = 1;
    else if (ac_a <= -amplitude_a)
        next_sign = -1;
    if (next_sign != 0 && next_sign != tracker->sign) {
        const bool is_reversal = tracker->sign != 0;
        tracker->sign = next_sign;
        if (is_reversal) {
            tracker->reversal_us[tracker->head] = now_us;
            tracker->head = (uint8_t)((tracker->head + 1u) % OSCILLATION_MAX_REVERSALS);
            if (tracker->count < OSCILLATION_MAX_REVERSALS)
                ++tracker->count;
            if (tracker->count >= needed_reversals) {
                const uint8_t oldest_idx =
                    (uint8_t)((tracker->head + OSCILLATION_MAX_REVERSALS - needed_reversals) %
                              OSCILLATION_MAX_REVERSALS);
                const uint32_t span_us = now_us - tracker->reversal_us[oldest_idx];
                if (span_us <= window_us)
                    return true;
            }
        }
    } else if (tracker->count > 0u) {
        const uint8_t newest_idx =
            (uint8_t)((tracker->head + OSCILLATION_MAX_REVERSALS - 1u) % OSCILLATION_MAX_REVERSALS);
        if ((uint32_t)(now_us - tracker->reversal_us[newest_idx]) > window_us) {
            tracker->sign = 0;
            tracker->head = tracker->count = 0u;
        }
    }
    return false;
}

static void
oscillation_check(DriveState *drive_state, uint32_t now_us, uint32_t elapsed_us, bool running) {
    const DriveConfig *cfg = &drive_state->config;
    if (!cfg->oscillation_enabled || !fault_enabled(cfg, FAULT_CONTROL_OSCILLATION) || !running ||
        !elapsed_us || drive_state->calibrating || drive_state->command.calibrate ||
        (drive_state->command.sensorless && drive_state->sample.sensorless.stage < 3u) ||
        sound_injection_active(drive_state, now_us)) {
        oscillation_reset(drive_state);
        if (!cfg->oscillation_latched)
            drive_state->oscillation_active = false;
        return;
    }
    uint32_t needed = cfg->oscillation_cycles * 2u;
    if (needed < 4u)
        needed = 4u;
    if (needed > OSCILLATION_MAX_REVERSALS)
        needed = OSCILLATION_MAX_REVERSALS;
    if (oscillation_tracker_step(&drive_state->oscillation_cmd,
                                 drive_state->held_iq_a,
                                 cfg->oscillation_amplitude_a,
                                 needed,
                                 cfg->oscillation_window_us,
                                 now_us,
                                 elapsed_us) ||
        oscillation_tracker_step(&drive_state->oscillation_meas,
                                 drive_state->sample.output.iq_a,
                                 cfg->oscillation_amplitude_a,
                                 needed,
                                 cfg->oscillation_window_us,
                                 now_us,
                                 elapsed_us)) {
        drive_state->oscillation_active = true;
    } else if (!cfg->oscillation_latched && drive_state->oscillation_cmd.count == 0u &&
               drive_state->oscillation_meas.count == 0u) {
        drive_state->oscillation_active = false;
    }
}

static void stall_check(DriveState *drive_state, uint32_t elapsed_us, bool running) {
    const DriveConfig *cfg = &drive_state->config;
    if (!cfg->stall_enabled || !fault_enabled(cfg, FAULT_STALL) || cfg->stall_curve.count == 0u ||
        !running || !elapsed_us || drive_state->calibrating || drive_state->command.calibrate) {
        stall_reset(drive_state);
        if (!cfg->stall_latched)
            drive_state->stall_active = false;
        return;
    }
    const float dt = (float)elapsed_us * 1e-6f;
    const float id_a =
        isfinite(drive_state->sample.output.id_a) ? drive_state->sample.output.id_a : 0.0f;
    const float iq_a =
        isfinite(drive_state->sample.output.iq_a) ? drive_state->sample.output.iq_a : 0.0f;
    const float current_abs = angle_vector_norm(id_a, iq_a);
    const float velocity_abs = isfinite(drive_state->previous_output.velocity_rad_s)
                                   ? fabsf(drive_state->previous_output.velocity_rad_s)
                                   : 0.0f;
    const float allowed_s = actuator_stall_duration_s(&cfg->stall_curve, current_abs);
    if (allowed_s > 0.0f && velocity_abs <= 0.2f) {
        drive_kahan_add(
            &drive_state->stall_accumulator, &drive_state->stall_accumulator_comp, dt / allowed_s);
        if (drive_state->stall_accumulator >= 1.0f) {
            drive_state->stall_accumulator = 1.0f;
            drive_state->stall_accumulator_comp = 0.0f;
            drive_state->stall_active = true;
        }
    } else {
        const float decay_s = fmaxf(cfg->stall_curve.duration_s[0], 1.0f);
        drive_kahan_add(
            &drive_state->stall_accumulator, &drive_state->stall_accumulator_comp, -dt / decay_s);
        if (drive_state->stall_accumulator <= 0.0f) {
            drive_state->stall_accumulator = 0.0f;
            drive_state->stall_accumulator_comp = 0.0f;
        }
        if (!cfg->stall_latched && drive_state->stall_accumulator < 0.85f)
            drive_state->stall_active = false;
    }
}

static void fault_software_check(DriveState *drive_state,
                                 FaultDiagnostics *result,
                                 const DriveMonitor *monitor,
                                 uint32_t now,
                                 uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveCommand *cmd = &drive_state->command;
    DriveOutput *out = &drive_state->previous_output;
    (void)monitor;

    overvelocity_check(drive_state,
                       &drive_state->sample.frame,
                       elapsed_us,
                       out->gate_enabled && !out->short_circuit && (cmd->enable || cmd->calibrate));
    if (drive_config->overvelocity_enabled && drive_state->overvelocity_active)
        result->active |= FAULT_OVERVELOCITY;
    if (drive_config->overvelocity_latched)
        result->latched |= FAULT_OVERVELOCITY;
    oscillation_check(
        drive_state, now, elapsed_us, out->gate_enabled && !out->short_circuit && cmd->enable);
    if (drive_config->oscillation_enabled && drive_state->oscillation_active)
        result->active |= FAULT_CONTROL_OSCILLATION;
    if (drive_config->oscillation_latched)
        result->latched |= FAULT_CONTROL_OSCILLATION;
    stall_check(drive_state, elapsed_us, out->gate_enabled && !out->short_circuit && cmd->enable);
    if (drive_config->stall_enabled && drive_state->stall_active)
        result->active |= FAULT_STALL;
    if (drive_config->stall_latched)
        result->latched |= FAULT_STALL;
    if ((cmd->enable || cmd->calibrate || drive_state->torque.zero.active) &&
        (!cmd->valid || (drive_config->command_timeout_us &&
                         (uint32_t)(now - cmd->issued_us) > drive_config->command_timeout_us)))
        result->events |= FAULT_COMMAND;
    const bool calibration_allowed =
        cmd->calibration_kind == 0u   ? drive_config->calibration_enabled
        : cmd->calibration_kind <= 3u ? drive_config->encoder_calibration_enabled
        : cmd->calibration_kind == 4u ? drive_config->friction_identification_enabled
        : cmd->calibration_kind == 5u
            ? drive_config->harmonic_reducer_torque_ripple_identification_enabled
            : false;
    if ((cmd->calibrate && !calibration_allowed) || (cmd->calibrate && cmd->enable))
        result->events |= FAULT_COMMAND;
    if (cmd->enable && ((!isfinite(cmd->id_a) || !isfinite(cmd->iq_a)) ||
                        (cmd->mode == CONTROL_MODE_CSV && !isfinite(cmd->velocity_rad_s))))
        result->events |= FAULT_NUMERIC;
    if (cmd->enable && (unsigned)cmd->mode >= CONTROL_MODE_COUNT)
        result->events |= FAULT_COMMAND;
}

#endif
