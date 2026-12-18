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
        !torque_harmonic_validate(&config->harmonic) || !friction_validate(&config->friction) ||
        !vibration_damping_validate(&config->vibration_damping) ||
        !torque_residual_validate(&config->residual, config->zero.output_step_rad,
                                  config->zero.pair_gap_nm, config->sensor_gain) ||
        (config->residual.mode && (!config->zero_output_encoder || !config->zero_enabled)) ||
        !isfinite(config->output_velocity_cutoff_hz) || config->output_velocity_cutoff_hz < 0 ||
        config->output_velocity_cutoff_hz > 200)
        return false;
    return (!(config->sensor_enabled || config->friction.gain != 0) ||
            (isfinite(config->velocity_cutoff_hz) && config->velocity_cutoff_hz > 0)) &&
           (!config->sensor_enabled || (isfinite(config->sensor_gain) && config->sensor_gain != 0 &&
                                        isfinite(config->zero_nm) && config->sensor_period_us > 0 &&
                                        config->sensor_period_us < 0x80000000u)) &&
           (!config->controller.enabled || config->sensor_enabled) &&
           (!config->zero_enabled ||
            (config->sensor_enabled && torque_zero_validate(&config->zero)));
}

void torque_control_reset_output(TorqueControlState *state) {
    state->controller.reference_nm = 0;
    state->controller.filtered_reference_nm = 0;
    state->controller.limited = false;
    state->friction = (FrictionState){0};
    state->compensation_nm = 0;
    state->damping_nm = 0;
    state->report_harmonics = (ReportHarmonics){0};
    state->motion_reference_valid = false;
    state->reference_speed_rad_s = 0;
    torque_dob_reset(&state->dob);
    vibration_damping_reset(&state->vibration_damping);
}

static void reset_measurement_filters(TorqueControlState *state) {
    torque_filter_reset(&state->filter);
    torque_filter_reset(&state->report_filter);
    torque_controller_reset(&state->controller);
    torque_control_reset_output(state);
}

/* Evaluate the harmonic only once per sensor frame, including the sample
 * which commits a new zero. Both consumers need the same phase and delay. */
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

    /* Both encoder channels are latched by the same transaction. The sensor
     * phase is independent of any user-set multi-turn position offset. */
    const float skew = (float)(int32_t)(frame->load_torque_sample_us - frame->motor_sample_us) * 1e-6f;
    const float phase = frame->motor_angle_rad * drive->encoder_direction + state->motor_speed * skew;
    const float output_phase = motion.output_ready && !frame->output_encoder_faults
        ? frame->output_angle_rad * drive->output_encoder_direction + state->output_speed * skew : NAN;
    state->feedback_error =
        (!elapsed || elapsed >= 0x80000000u ? TORQUE_FEEDBACK_TIME : 0u) |
        (!sensorless && config->harmonic.gain != 0 && !motion.motor_ready ? TORQUE_FEEDBACK_MOTOR
                                                                          : 0u);
    if (!sensorless && !state->feedback_error &&
        !algorithm_harmonic_correction(
            &config->harmonic, phase, state->motor_speed, output_phase, state->output_speed,
            state->sample_dt, &state->harmonic_nm))
        state->feedback_error = TORQUE_FEEDBACK_HARMONIC;
    return phase;
}

static void process_measurement(DriveState *drive, TorqueMotion motion, float phase) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    const DriveFrame *frame = &drive->sample.frame;
    const bool sensorless = drive->command.sensorless;
    state->corrected_nm =
        (frame->raw_load_torque_nm - config->zero_nm) * config->sensor_gain - state->harmonic_nm;
    if (!isfinite(state->corrected_nm))
        state->feedback_error |= TORQUE_FEEDBACK_NUMBER;
    state->filtered_nm = state->corrected_nm;
    float reported_raw_nm = state->corrected_nm;
    if (!sensorless && !state->feedback_error && config->harmonic.gain > 0 && motion.motor_ready) {
        reported_raw_nm = report_harmonics_step(
            &state->report_harmonics, phase, state->motor_speed, state->sample_dt, reported_raw_nm);
    } else {
        state->report_harmonics = (ReportHarmonics){0};
    }
    if (!state->feedback_error && !algorithm_filter_step(&config->filter,
                                                         &state->report_filter,
                                                         reported_raw_nm,
                                                         state->motor_speed,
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
    const float net_iq_a = drive->sample.output.iq_a - state->friction.output_a;
    const bool converted =
        actuator_effort_limits(&drive->config.torque_calibration,
                               drive->config.current.current_limit_a,
                               &minimum,
                               &maximum) &&
        actuator_current_to_effort(&drive->config.torque_calibration, net_iq_a, &actual);
    if (!converted)
        state->feedback_error = TORQUE_FEEDBACK_CONVERSION;
    else if (!algorithm_dob_step(&config->dob,
                                 &config->filter,
                                 &state->dob,
                                 actual,
                                 state->corrected_nm,
                                 motion.motor_at_output_rad_s,
                                 state->motor_speed,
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
        !drive->config.friction_identification_enabled && config->friction.gain == 0)
        return;
    const TorqueMotion motion = torque_motion_track(drive, dt);
    if (!config->sensor_enabled)
        return;
    const bool valid_frame = frame->load_torque_valid && isfinite(frame->raw_load_torque_nm);
    const bool new_sample = valid_frame &&
        (!state->sample_ready || state->sequence != frame->load_torque_sequence);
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
        drive->command.sensorless || frame->output_encoder_faults) {
        state->residual = (TorqueResidualState){0};
        state->reported_nm = state->uncompensated_nm;
    } else if (new_sample) {
        state->reported_nm = torque_residual_report(&config->residual, &state->residual,
            config->zero.output_step_rad, config->sensor_gain,
            frame->output_angle_rad * drive->output_encoder_direction, state->uncompensated_nm);
    }
    frame->load_torque_nm = state->reported_nm;
    frame->load_torque_valid = state->valid;
}

bool torque_control_effort(DriveState *drive, float effort, float dt, float *current_a) {
    if (!drive || !current_a)
        return false;
    const DriveConfig *drive_config = &drive->config;
    const TorqueControlConfig *config = &drive_config->torque;
    TorqueControlState *state = &drive->torque;
    float friction_a = 0;
    /* Current feedforward is independent of the torque sensor feedback loop. */
    FrictionConfig model = config->friction;
    if (drive->friction_table.mask) {
        if (drive->sample.frame.motor_temperature_valid && isfinite(drive->sample.frame.motor_temperature_c))
            friction_interpolate(&drive->friction_table, drive->sample.frame.motor_temperature_c, &model);
        else
            model.gain = 0;
    }
    if (!algorithm_friction_step(&model, &state->friction,
                                 state->motor_speed / drive_config->ratio,
                                 state->reference_speed_rad_s, state->motion_reference_valid,
                                 dt, &friction_a))
        return false;
    if (config->controller.enabled) {
        if (!state->valid || !drive_config->torque_calibration.count)
            return false;
        float minimum = 0, maximum = 0;
        if (!actuator_effort_limits(&drive_config->torque_calibration,
                                    drive_config->current.current_limit_a,
                                    &minimum,
                                    &maximum))
            return false;
        if (!torque_controller_step(&config->controller,
                                    &state->controller,
                                    effort,
                                    state->motor_speed / drive_config->ratio - state->output_speed,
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
            effort = fmaxf(minimum, fminf(maximum, damped_nm));
        }
    } else if (!project_config.torque.controller.enabled && state->valid &&
               config->vibration_damping.gain > 0.0f) {
        effort += state->damping_nm;
    }
    float base_iq_a = 0;
    if (!actuator_effort_to_current(&drive_config->torque_calibration,
                                    effort,
                                    drive_config->current.current_limit_a,
                                    &base_iq_a))
        return false;
    const float limit_a = drive_config->current.current_limit_a;
    const float requested_a = base_iq_a + friction_a;
    if (!isfinite(requested_a))
        return false;
    *current_a = fmaxf(-limit_a, fminf(limit_a, requested_a));
    return true;
}
