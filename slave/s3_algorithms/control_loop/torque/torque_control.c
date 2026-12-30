#include "torque_control.h"
#include "torque_motion.h"
#include "torque_zero_control.h"
#include "algorithm_exchange.h"
#include "drive.h"
#include "fault.h"
#include <math.h>

bool torque_control_validate(const TorqueControlConfig *config) {
    if (!config || !torque_controller_validate(&config->controller) ||
        !torque_filter_validate(&config->filter) || !torque_dob_validate(&config->dob) ||
        !harmonic_reducer_torque_harmonic_validate(&config->harmonic_reducer_torque_harmonic) ||
        !friction_validate(&config->friction) || !cogging_validate(&config->cogging) ||
        !vibration_damping_validate(&config->vibration_damping) ||
        !torque_thermal_gradient_validate(&config->thermal_gradient) ||
        !torque_residual_validate(
            &config->residual, config->zero.output_step_rad, config->zero.pair_gap_nm) ||
        (config->residual.mode && (!config->zero_output_encoder || !config->zero_enabled)) ||
        !isfinite(config->output_velocity_cutoff_hz) || config->output_velocity_cutoff_hz < 0 ||
        config->output_velocity_cutoff_hz > 200)
        return false;
    return (!(config->sensor_enabled || config->friction.gain != 0) ||
            (isfinite(config->velocity_cutoff_hz) && config->velocity_cutoff_hz > 0)) &&
           (!config->sensor_enabled || (isfinite(config->sensor_gain) && config->sensor_gain != 0 &&
                                        isfinite(config->zero_nm) && config->sensor_period_us > 0 &&
                                        config->sensor_period_us < 0x80000000u)) &&
           (!torque_controller_configured(&config->controller) || config->sensor_enabled) &&
           (!config->zero_enabled ||
            (config->sensor_enabled && torque_zero_validate(&config->zero)));
}

void torque_control_reset_output(TorqueControlState *state) {
    state->controller.reference_nm = 0;
    state->controller.filtered_reference_nm = 0;
    state->controller.limited = false;
    state->friction = (FrictionState){0};
    state->cogging_output_a = 0.0f;
    state->compensation_nm = 0;
    state->damping_nm = 0;
    state->report_harmonics = (ReportHarmonics){0};
    state->motion_reference_valid = false;
    state->reference_velocity_rad_s = 0;
    state->last_effort_nm = 0;
    state->last_requested_nm = 0;
    state->last_effort_valid = false;
    state->transition_pending = false;
    state->transition_offset_nm = 0;
    state->transition_remaining_s = 0;
    torque_dob_reset(&state->dob);
    vibration_damping_reset(&state->vibration_damping);
}

static void reset_measurement_filters(TorqueControlState *state) {
    torque_filter_reset(&state->filter);
    torque_filter_reset(&state->report_filter);
    torque_controller_reset(&state->controller);
    torque_control_reset_output(state);
}

static float prepare_measurement(DriveState *drive, TorqueMotion motion) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    const DriveFrame *frame = &drive->sample.frame;
    const bool sensorless = drive->command.sensorless;
    const uint32_t elapsed = state->sample_ready ? frame->load_torque_sample_us - state->sample_us
                                                 : config->sensor_period_us;
    state->sample_dt = (float)elapsed * 1e-6f;
    state->sample_us = frame->load_torque_sample_us;
    state->sequence = frame->load_torque_sequence;
    state->sample_ready = true;
    state->harmonic_nm = 0;
    state->thermal_nm = 0;

    const float skew =
        (float)(int32_t)(frame->load_torque_sample_us - frame->motor_sample_us) * 1e-6f;
    const float phase =
        frame->motor_angle_rad * drive->encoder_direction + state->motor_velocity * skew;
    const float output_phase =
        motion.output_ready && !fault_encoder_flags(frame->output_valid,
                                                    frame->output_angle_rad,
                                                    frame->output_encoder_faults)
            ? frame->output_angle_rad * drive->output_encoder_direction +
                  state->output_velocity * skew
            : NAN;
    state->feedback_error =
        (!elapsed || elapsed >= 0x80000000u ? TORQUE_FEEDBACK_TIME : 0u) |
        (!sensorless && config->harmonic_reducer_torque_harmonic.gain != 0 && !motion.motor_ready
             ? TORQUE_FEEDBACK_MOTOR
             : 0u);
    if (!sensorless && !state->feedback_error &&
        !algorithm_harmonic_reducer_torque_harmonic_correction(
            &config->harmonic_reducer_torque_harmonic,
            phase,
            state->motor_velocity,
            output_phase,
            state->output_velocity,
            state->sample_dt,
            &state->harmonic_nm))
        state->feedback_error = TORQUE_FEEDBACK_HARMONIC;
    const float thermal_velocity_rad_s =
        motion.output_ready ? state->output_velocity
                            : (motion.motor_ready ? motion.motor_at_output_rad_s : 0.0f);
    if (!state->feedback_error && !torque_thermal_gradient_step(&config->thermal_gradient,
                                                                &state->thermal_gradient,
                                                                frame->motor_temperature_valid,
                                                                frame->motor_temperature_c,
                                                                thermal_velocity_rad_s,
                                                                state->sample_dt,
                                                                &state->thermal_nm))
        state->feedback_error = TORQUE_FEEDBACK_THERMAL;
    return phase;
}

static void process_measurement(DriveState *drive, TorqueMotion motion, float phase) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    const DriveFrame *frame = &drive->sample.frame;
    const bool sensorless = drive->command.sensorless;
    state->corrected_nm = frame->raw_load_torque_nm * config->sensor_gain - config->zero_nm -
                          state->harmonic_nm - state->thermal_nm;
    if (!isfinite(state->corrected_nm))
        state->feedback_error |= TORQUE_FEEDBACK_NUMBER;
    state->filtered_nm = state->corrected_nm;
    float reported_raw_nm = state->corrected_nm;
    if (!sensorless && !state->feedback_error &&
        config->harmonic_reducer_torque_harmonic.gain > 0 && motion.motor_ready) {
        reported_raw_nm = report_harmonics_step(&state->report_harmonics,
                                                phase,
                                                state->motor_velocity,
                                                state->sample_dt,
                                                reported_raw_nm);
    } else {
        state->report_harmonics = (ReportHarmonics){0};
    }
    if (!state->feedback_error && !algorithm_filter_step(&config->filter,
                                                         &state->report_filter,
                                                         reported_raw_nm,
                                                         state->motor_velocity,
                                                         state->sample_dt,
                                                         &state->uncompensated_nm))
        state->feedback_error = TORQUE_FEEDBACK_FILTER;
    if (!state->feedback_error &&
        !torque_controller_feedback(
            &config->controller, &state->controller, state->filtered_nm, state->sample_dt))
        state->feedback_error = TORQUE_FEEDBACK_CONTROLLER;
    if (!state->feedback_error &&
        !vibration_damping_step(&config->vibration_damping,
                                &state->vibration_damping,
                                state->filtered_nm,
                                motion.motor_ready ? motion.motor_at_output_rad_s : 0.0f,
                                state->sample_dt,
                                &state->damping_nm))
        state->feedback_error = TORQUE_FEEDBACK_VIBRATION;
    state->valid = state->feedback_error == 0;
}

static void update_disturbance(DriveState *drive, TorqueMotion motion) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    float minimum = 0, maximum = 0, actual = 0;
    const bool limited =
        state->controller.limited ||
        fabsf(drive->sample.output.iq_a) >= 0.99f * drive->config.current.current_limit_a;
    const float net_iq_a =
        drive->sample.output.iq_a - state->friction.output_a - state->cogging_output_a;
    const bool converted =
        actuator_effort_limits_fast(&drive->config.torque_calibration,
                                    drive->config.current.current_limit_a,
                                    &minimum,
                                    &maximum) &&
        actuator_current_to_effort_fast(&drive->config.torque_calibration, net_iq_a, &actual);
    if (!converted)
        state->feedback_error = TORQUE_FEEDBACK_CONVERSION;
    else if (!algorithm_dob_step(&config->dob,
                                 &config->filter,
                                 &state->dob,
                                 actual,
                                 state->corrected_nm,
                                 motion.motor_at_output_rad_s,
                                 state->motor_velocity,
                                 0.0f,
                                 fminf(maximum, -minimum),
                                 limited,
                                 state->sample_dt,
                                 &state->compensation_nm))
        state->feedback_error = TORQUE_FEEDBACK_DOB;
    state->valid = state->feedback_error == 0;
}

void torque_control_sample(DriveState *drive, float dt) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    DriveFrame *frame = &drive->sample.frame;
    if (!((drive->faults | drive->policy_faults | drive->ignored_faults) &
          (FAULT_NUMERIC | FAULT_TIMING)))
        state->fault_reason = 0;
    if (!config->sensor_enabled && !drive->config.friction_configured &&
        !drive->config.friction_identification_enabled && config->friction.gain == 0 &&
        !drive->config.cogging_configured && config->cogging.gain == 0)
        return;
    const TorqueMotion motion = torque_motion_track(drive, dt);
    if (!config->sensor_enabled)
        return;
    const bool valid_frame = frame->load_torque_valid && isfinite(frame->raw_load_torque_nm);
    const bool new_sample =
        valid_frame && (!state->sample_ready || state->sequence != frame->load_torque_sequence);
    const float phase = new_sample ? prepare_measurement(drive, motion) : 0;
    if (torque_zero_control_step(drive, motion, dt))
        reset_measurement_filters(state);
    if (!valid_frame) {
        state->feedback_error =
            (!frame->load_torque_valid ? TORQUE_FEEDBACK_MISSING : 0u) |
            (!isfinite(frame->raw_load_torque_nm) ? TORQUE_FEEDBACK_NUMBER : 0u);
        state->valid = false;
        state->sample_ready = false;
        reset_measurement_filters(state);
        state->residual = (TorqueResidualState){0};
        frame->load_torque_valid = false;
        return;
    }
    if (new_sample)
        process_measurement(drive, motion, phase);
    if ((config->controller.kv > 0 || config->dob.gain > 0 ||
         (config->vibration_damping.gain > 0 && config->vibration_damping.velocity_gain > 0)) &&
        !motion.motor_ready)
        state->feedback_error |= TORQUE_FEEDBACK_MOTOR;
    if (config->controller.kv > 0 && !motion.output_ready)
        state->feedback_error |= TORQUE_FEEDBACK_OUTPUT;
    if (state->feedback_error)
        state->valid = false;

    if (new_sample && state->valid && config->controller.enabled && config->dob.gain > 0)
        update_disturbance(drive, motion);
    if (!state->valid || !motion.output_ready || state->zero.active || drive->calibrating ||
        drive->command.sensorless ||
        fault_encoder_flags(
            frame->output_valid, frame->output_angle_rad, frame->output_encoder_faults)) {
        state->residual = (TorqueResidualState){0};
        state->reported_nm = state->uncompensated_nm;
    } else if (new_sample) {
        state->reported_nm =
            torque_residual_report(&config->residual,
                                   &state->residual,
                                   config->zero.output_step_rad,
                                   frame->output_angle_rad * drive->output_encoder_direction,
                                   state->uncompensated_nm);
    }
    frame->load_torque_nm = state->reported_nm;
    frame->load_torque_valid = state->valid;
}

bool torque_control_effort(DriveState *drive, float effort, float dt, float *current_a) {
    if (!drive || !current_a || !isfinite(effort))
        return false;
    const DriveConfig *drive_config = &drive->config;
    const TorqueControlConfig *config = &drive_config->torque;
    TorqueControlState *state = &drive->torque;
    if (!isfinite(config->controller.limit_nm) || config->controller.limit_nm < 0.0f)
        return false;
    float friction_a = 0;
    FrictionConfig model = config->friction;
    if (drive->friction_table.mask) {
        if (drive->sample.frame.motor_temperature_valid &&
            isfinite(drive->sample.frame.motor_temperature_c))
            friction_interpolate(
                &drive->friction_table, drive->sample.frame.motor_temperature_c, &model);
        else
            model.gain = 0;
    }
    const float inv_ratio = drive_config->ratio > 0.0f ? (1.0f / drive_config->ratio) : 0.0f;
    if (!algorithm_friction_step(&model,
                                 &state->friction,
                                 state->motor_velocity * inv_ratio,
                                 state->reference_velocity_rad_s,
                                 state->motion_reference_valid,
                                 dt,
                                 &friction_a))
        return false;
    float cogging_a = 0.0f;
    uint8_t cogging_domain = COGGING_DOMAIN_NONE;
    float cogging_phase = 0.0f;
    if (drive->command.sensorless) {
        if (drive->sample.sensorless.valid) {
            cogging_domain = COGGING_DOMAIN_ELECTRICAL;
            cogging_phase = drive->sample.sensorless.angle_rad +
                            0.5f * drive->sample.sensorless.velocity_rad_s * dt;
        }
    } else if (drive->aligned && drive->sample.frame.motor_valid &&
               isfinite(drive->sample.frame.motor_angle_rad)) {
        if (config->cogging.domain == COGGING_DOMAIN_ELECTRICAL) {
            cogging_domain = COGGING_DOMAIN_ELECTRICAL;
            cogging_phase = actuator_electrical_angle(drive->sample.frame.motor_angle_rad,
                                                      drive->encoder_direction,
                                                      drive_config->pole_pairs,
                                                      drive->electrical_offset_rad) +
                            0.5f * state->motor_velocity * drive_config->pole_pairs * dt;
        } else {
            cogging_domain = COGGING_DOMAIN_MECHANICAL;
            cogging_phase = drive->sample.frame.motor_angle_rad * drive->encoder_direction +
                            0.5f * state->motor_velocity * dt;
        }
    }
    if (!cogging_step(&config->cogging, cogging_phase, cogging_domain, &cogging_a))
        return false;
    state->cogging_output_a = cogging_a;
    float minimum = 0, maximum = 0;
    if (!actuator_effort_limits_fast(&drive_config->torque_calibration,
                                     drive_config->current.current_limit_a,
                                     &minimum,
                                     &maximum))
        return false;
    float eff_min = minimum, eff_max = maximum;
    if (config->controller.limit_nm > 0.0f) {
        eff_min = fmaxf(eff_min, -config->controller.limit_nm);
        eff_max = fminf(eff_max, config->controller.limit_nm);
    }
    const float clamped_requested = fmaxf(eff_min, fminf(eff_max, effort));
    if (config->controller.enabled) {
        if (!state->valid || !drive_config->torque_calibration.count)
            return false;
        if (!torque_controller_step(&config->controller,
                                    &state->controller,
                                    effort,
                                    state->motor_velocity * inv_ratio - state->output_velocity,
                                    state->compensation_nm,
                                    minimum,
                                    maximum,
                                    dt,
                                    &effort))
            return false;
        if (config->vibration_damping.gain > 0.0f) {
            const float damped_nm = effort + state->damping_nm;
            if (!isfinite(damped_nm))
                return false;
            effort = fmaxf(eff_min, fminf(eff_max, damped_nm));
            if (effort != damped_nm)
                state->controller.limited = true;
        }
    } else {
        if (state->valid && config->vibration_damping.gain > 0.0f) {
            effort += state->damping_nm;
            if (!isfinite(effort))
                return false;
        }
        const float unclamped = effort;
        effort = fmaxf(eff_min, fminf(eff_max, unclamped));
        state->controller.limited = effort != unclamped;
    }
    if (state->transition_pending) {
        state->transition_pending = false;
        if (state->last_effort_valid && isfinite(state->last_effort_nm)) {
            state->transition_offset_nm = state->last_effort_nm - effort;
            state->transition_remaining_s =
                state->transition_offset_nm != 0.0f ? TORQUE_LOOP_TRANSITION_S : 0.0f;
        } else {
            state->transition_offset_nm = 0.0f;
            state->transition_remaining_s = 0.0f;
        }
    }
    if (state->transition_remaining_s > 0.0f) {
        if (dt >= state->transition_remaining_s) {
            state->transition_offset_nm = 0.0f;
            state->transition_remaining_s = 0.0f;
        } else {
            const float scale = fmaxf(0.0f, 1.0f - dt / state->transition_remaining_s);
            state->transition_offset_nm *= scale;
            state->transition_remaining_s -= dt;
        }
        const float blended_nm = effort + state->transition_offset_nm;
        if (!isfinite(blended_nm))
            return false;
        effort = fmaxf(eff_min, fminf(eff_max, blended_nm));
        if (effort != blended_nm)
            state->controller.limited = true;
    }
    state->last_effort_nm = effort;
    state->last_requested_nm = clamped_requested;
    state->last_effort_valid = true;
    float base_iq_a = 0;
    if (!actuator_effort_to_current_fast(&drive_config->torque_calibration,
                                         effort,
                                         drive_config->current.current_limit_a,
                                         &base_iq_a))
        return false;
    const float limit_a = drive_config->current.current_limit_a;
    const float requested_a = base_iq_a + friction_a + cogging_a;
    if (!isfinite(requested_a))
        return false;
    *current_a = fmaxf(-limit_a, fminf(limit_a, requested_a));
    return true;
}
