#include "torque_control.h"
#include "algorithm_exchange.h"
#include "drive.h"
#include "fault.h"
#include <math.h>
#define TAU 6.28318530717958647692f

bool torque_control_validate(const TorqueControlConfig *config) {
    if (!config || !torque_controller_validate(&config->controller) ||
        !torque_filter_validate(&config->filter) || !torque_dob_validate(&config->dob) ||
        !torque_harmonic_validate(&config->harmonic) || !friction_validate(&config->friction) ||
        !vibration_damping_validate(&config->vibration_damping) ||
        !torque_inertia_validate(&config->inertia) ||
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
    state->friction.output_a = 0;
    state->compensation_nm = 0;
    state->damping_nm = 0;
    state->inertia_nm = 0;
    state->lms_w[0] = state->lms_w[1] = state->lms_w[2] = state->lms_w[3] = 0;
    state->lms_slow_nm = 0;
    state->lms_ready = false;
    state->motion_reference_valid = false;
    state->reference_speed_rad_s = 0;
    torque_dob_reset(&state->dob);
    vibration_damping_reset(&state->vibration_damping);
    torque_inertia_reset(&state->inertia);
}

void torque_control_sample(DriveState *drive, float dt) {
    TorqueControlState *state = &drive->torque;
    TorqueControlConfig *config = &drive->config.torque;
    DriveFrame *frame = &drive->sample.frame;
    if (!((drive->faults | drive->policy_faults | drive->ignored_faults) &
          (FAULT_NUMERIC | FAULT_TIMING)))
        state->fault_reason = 0;
    if (!config->sensor_enabled && !drive->config.friction_configured &&
        !drive->config.friction_identification_enabled && config->friction.gain == 0)
        return;
    const bool sensorless = drive->command.sensorless;
    const bool estimated_valid = drive->sample.sensorless.valid;
    const bool motor_valid = sensorless ? estimated_valid : frame->motor_valid && isfinite(frame->motor_angle_rad);
    const bool output_valid =
        sensorless ? estimated_valid :
        frame->output_valid && isfinite(frame->output_angle_rad) && drive->output_direction_ready;
    const bool motor_ready = motor_valid && state->angles_ready;
    const bool output_ready = output_valid && state->output_ready;
    const float k = TAU * config->velocity_cutoff_hz * dt, alpha = k / (1 + k);
    const float output_hz = config->output_velocity_cutoff_hz > 0
        ? config->output_velocity_cutoff_hz : config->velocity_cutoff_hz;
    const float output_k = TAU * output_hz * dt, output_alpha = output_k / (1 + output_k);
    if (motor_ready)
        state->motor_speed +=
            alpha * (remainderf(frame->motor_angle_rad - state->previous_motor, TAU) *
                         drive->encoder_direction / dt -
                     state->motor_speed);
    else
        state->motor_speed = 0;
    if (output_ready)
        state->output_speed +=
            output_alpha * (remainderf(frame->output_angle_rad - state->previous_output, TAU) *
                         drive->output_encoder_direction / dt -
                     state->output_speed);
    else
        state->output_speed = 0;
    if (sensorless) {
        state->motor_speed = drive->sample.sensorless.speed_rad_s / drive->config.pole_pairs;
        state->output_speed = state->motor_speed / drive->config.ratio;
    }
    state->previous_motor = frame->motor_angle_rad;
    state->previous_output = frame->output_angle_rad;
    state->angles_ready = motor_valid;
    state->output_ready = output_valid;

    if (!config->sensor_enabled)
        return;
    const bool zero_stationary = torque_zero_stationary(
        &config->zero, &state->zero_motion, state->motor_speed / drive->config.ratio,
        state->output_speed, motor_ready, output_ready, dt);
    state->zero_current_a = 0;
    if ((drive->command.cancel_zero && (state->zero.active || state->zero_requested)) ||
        drive->command.calibrate || drive->command.enable ||
        drive->reset_pending) {
        torque_zero_cancel(&state->zero);
        state->zero_requested = false;
    }
    if (state->zero_requested || state->zero.active) {
        const DriveOutput *output = &drive->sample.output;
        const bool output_axis = config->zero_output_encoder;
        const float limit_a = fminf(drive->config.calibration_current_a,
                                    drive->config.current.current_limit_a);
        TorqueZeroInput input = {
            .now_us = frame->now_us,
            .sequence = frame->load_torque_sequence,
            .position_rad = output_axis ? output->output_position_rad
                                        : output->motor_position_rad / drive->config.ratio,
            .speed_rad_s = state->motor_speed / drive->config.ratio,
            .raw_nm = frame->raw_load_torque_nm,
            .id_a = output->id_a, .iq_a = output->iq_a,
            .pwm_enabled = output->gate_enabled,
            .stationary = zero_stationary && (!output_axis || output_ready),
            .valid = config->zero_enabled && drive->command.valid && !drive->calibrating &&
                     drive->aligned && drive->config.angle_source == ANGLE_ENCODER &&
                     !drive->faults && !drive->policy_faults && motor_ready && output->offset_ready &&
                     frame->load_torque_valid &&
                     (output_axis ? output->output_position_valid : output->motor_position_valid)
        };
        const bool limits_valid = actuator_effort_limits(&drive->config.torque_calibration,
            limit_a, &input.minimum_effort, &input.maximum_effort);
        input.valid = input.valid && limits_valid;
        if (state->zero_requested) state->zero_invalid_flags = 0;
        if (!input.valid) {
            state->zero_encoder_faults = frame->motor_encoder_faults | frame->output_encoder_faults;
            state->zero_invalid_flags = (!config->zero_enabled ? 1u : 0u) |
                (!drive->command.valid ? 2u : 0u) | (drive->calibrating ? 4u : 0u) |
                (!drive->aligned ? 8u : 0u) | (drive->config.angle_source != ANGLE_ENCODER ? 16u : 0u) |
                (drive->faults ? 32u : 0u) | (drive->policy_faults ? 64u : 0u) |
                (!motor_ready ? 128u : 0u) | (!output->offset_ready ? 256u : 0u) |
                (!frame->load_torque_valid ? 512u : 0u) |
                (!(output_axis ? output->output_position_valid : output->motor_position_valid) ? 1024u : 0u) |
                (!limits_valid ? 2048u : 0u);
        }
        if (state->zero_requested) {
            const uint64_t prepare = drive->config.offset_on_enable
                ? (uint64_t)drive->config.offset_samples * drive->config.sample_period_us +
                  2ull * drive->config.task_period_us[TASK_CONTROL] : 0;
            state->zero_prepare_us = prepare < 0x80000000ull ? (uint32_t)prepare : 0x7fffffffu;
            torque_zero_begin(&config->zero, &state->zero, &input);
        }
        state->zero_requested = false;
        const uint32_t age = frame->now_us - state->zero.started_us;
        const bool preparing = state->zero.active && age < state->zero_prepare_us &&
                               age < config->zero.timeout_us;
        if (preparing) state->zero.previous_us = frame->now_us;
        if (!preparing && torque_zero_step(&config->zero, &state->zero, &input, &config->zero_nm)) {
            torque_filter_reset(&state->filter);
            torque_filter_reset(&state->report_filter);
            torque_controller_reset(&state->controller);
            torque_control_reset_output(state);
            state->sample_ready = false;
        }
        if (state->zero.active && state->zero.driving &&
            !actuator_effort_to_current(&drive->config.torque_calibration, state->zero.effort,
                                        limit_a, &state->zero_current_a)) {
            torque_zero_cancel(&state->zero);
            fault_trip(drive, FAULT_NUMERIC, &drive->previous_output);
        }
        if (state->zero.failed)
            fault_trip(drive, FAULT_TORQUE_ZERO, &drive->previous_output);
    }
    if (!frame->load_torque_valid || !isfinite(frame->raw_load_torque_nm)) {
        state->feedback_error = (!frame->load_torque_valid ? TORQUE_FEEDBACK_MISSING : 0u) |
            (!isfinite(frame->raw_load_torque_nm) ? TORQUE_FEEDBACK_NUMBER : 0u);
        state->valid = false;
        state->sample_ready = false;
        torque_filter_reset(&state->filter);
        torque_filter_reset(&state->report_filter);
        torque_controller_reset(&state->controller);
        torque_control_reset_output(state);
        frame->load_torque_valid = false;
        return;
    }
    const bool new_sample = !state->sample_ready || state->sequence != frame->load_torque_sequence;
    if (new_sample) {
        const uint32_t elapsed = state->sample_ready
                                     ? frame->load_torque_sample_us - state->sample_us
                                     : config->sensor_period_us;
        state->sample_dt = (float)elapsed * 1e-6f;
        state->sample_us = frame->load_torque_sample_us;
        state->sequence = frame->load_torque_sequence;
        state->sample_ready = true;
        float correction = 0;

        const float phase =
            frame->motor_angle_rad * drive->encoder_direction +
            state->motor_speed *
                (float)(int32_t)(frame->load_torque_sample_us - frame->motor_sample_us) * 1e-6f;
        state->feedback_error = (!elapsed || elapsed >= 0x80000000u ? TORQUE_FEEDBACK_TIME : 0u) |
            (!sensorless && config->harmonic.gain != 0 && !motor_ready ? TORQUE_FEEDBACK_MOTOR : 0u);
        if (!sensorless && !state->feedback_error && !algorithm_harmonic_correction(
                &config->harmonic, phase, state->motor_speed, state->sample_dt, &correction))
            state->feedback_error = TORQUE_FEEDBACK_HARMONIC;
        const float omega_in = state->pll_speed_ready
                                   ? state->pll_speed_rad_s
                                   : (motor_ready ? state->motor_speed / drive->config.ratio : 0.0f);
        if (!state->feedback_error &&
            !torque_inertia_step(&config->inertia, &state->inertia,
                                 omega_in, state->sample_dt, &state->inertia_nm))
            state->feedback_error = TORQUE_FEEDBACK_INERTIA;
        state->corrected_nm =
            (frame->raw_load_torque_nm - config->zero_nm) * config->sensor_gain -
            correction;
        if (!isfinite(state->corrected_nm)) state->feedback_error |= TORQUE_FEEDBACK_NUMBER;
        state->filtered_nm = state->corrected_nm;
        float reported_raw_nm = state->corrected_nm - state->inertia_nm;
        if (!sensorless && !state->feedback_error && config->harmonic.gain > 0.0f && motor_ready) {
            const float p2 = 2.0f * phase;
            const float c2 = cosf(p2), s2 = sinf(p2);
            const float c4 = c2 * c2 - s2 * s2, s4 = 2.0f * s2 * c2;
            const float abs_wm = fabsf(state->motor_speed);
            const float f2 = abs_wm / TAU * 2.0f * state->sample_dt;
            const float f4 = abs_wm / TAU * 4.0f * state->sample_dt;
            const float fade2 = fmaxf(0.0f, fminf(1.0f, (0.45f - f2) / 0.1f));
            const float fade4 = fmaxf(0.0f, fminf(1.0f, (0.45f - f4) / 0.1f));
            const float lms_corr = fade2 * (state->lms_w[0] * c2 + state->lms_w[1] * s2) +
                                   fade4 * (state->lms_w[2] * c4 + state->lms_w[3] * s4);
            reported_raw_nm -= lms_corr;
            if (!state->lms_ready) {
                state->lms_slow_nm = reported_raw_nm;
                state->lms_ready = true;
            } else if (abs_wm > 0.05f && abs_wm < 30.0f) {
                const float dphi = abs_wm * state->sample_dt;
                const float alpha = fminf(1.0f, dphi * 0.5f);
                state->lms_slow_nm += alpha * (reported_raw_nm - state->lms_slow_nm);
                const float err = fmaxf(-0.30f, fminf(0.30f, reported_raw_nm - state->lms_slow_nm));
                const float step = fminf(0.05f, 0.8f * dphi);
                const float decay = 1.0f - fminf(0.02f, 0.02f * dphi);
                const float u[4] = {fade2 * c2, fade2 * s2, fade4 * c4, fade4 * s4};
                for (unsigned k = 0; k < 4u; ++k) {
                    const float wk = state->lms_w[k] * decay + step * err * u[k];
                    state->lms_w[k] = fmaxf(-0.20f, fminf(0.20f, wk));
                }
            }
        } else {
            state->lms_w[0] = state->lms_w[1] = state->lms_w[2] = state->lms_w[3] = 0;
            state->lms_ready = false;
        }
        if (!state->feedback_error && !algorithm_filter_step(&config->filter,
                                  &state->report_filter,
                                  reported_raw_nm,
                                  state->motor_speed,
                                  state->sample_dt,
                                  &state->reported_nm))
            state->feedback_error = TORQUE_FEEDBACK_FILTER;
        if (!state->feedback_error &&
            !torque_controller_feedback(&config->controller, &state->controller, state->filtered_nm, state->sample_dt))
            state->feedback_error = TORQUE_FEEDBACK_CONTROLLER;
        if (!state->feedback_error &&
            !vibration_damping_step(&config->vibration_damping, &state->vibration_damping,
                                    state->filtered_nm,
                                    motor_ready ? state->motor_speed / drive->config.ratio : 0.0f,
                                    state->sample_dt, &state->damping_nm))
            state->feedback_error = TORQUE_FEEDBACK_VIBRATION;
        state->valid = state->feedback_error == 0;
    }
    frame->load_torque_nm = state->reported_nm;
    if ((config->controller.kv > 0 || config->dob.gain > 0 ||
         (config->vibration_damping.gain > 0 && config->vibration_damping.velocity_gain > 0)) &&
        !motor_ready)
        state->feedback_error |= TORQUE_FEEDBACK_MOTOR;
    if (config->controller.kv > 0 && !output_ready)
        state->feedback_error |= TORQUE_FEEDBACK_OUTPUT;
    if (state->feedback_error)
        state->valid = false;

    if (new_sample && state->valid && config->controller.enabled && config->dob.gain > 0) {
        float minimum = 0, maximum = 0, actual = 0;
        const bool limited =
            state->controller.limited ||
            fabsf(drive->sample.output.iq_a) >= 0.99f * drive->config.current.current_limit_a;
        const float net_iq_a = drive->sample.output.iq_a - state->friction.output_a;
        const bool converted = actuator_effort_limits(&drive->config.torque_calibration,
                                              drive->config.current.current_limit_a,
                                              &minimum,
                                              &maximum) &&
                       actuator_current_to_effort(
                           &drive->config.torque_calibration, net_iq_a, &actual);
        if (!converted) state->feedback_error = TORQUE_FEEDBACK_CONVERSION;
        else if (!algorithm_dob_step(&config->dob,
                                          &config->filter,
                                          &state->dob,
                                          actual,
                                          state->corrected_nm,
                                          state->motor_speed / drive->config.ratio,
                                          state->motor_speed,
                                          0.0f,
                                          fminf(maximum, -minimum),
                                          limited,
                                          state->sample_dt,
                                          &state->compensation_nm))
            state->feedback_error = TORQUE_FEEDBACK_DOB;
        state->valid = state->feedback_error == 0;
    }
    frame->load_torque_valid = state->valid;
}

bool torque_control_effort(DriveState *drive, float effort, float dt, float *current_a) {
    const DriveConfig *drive_config = &drive->config;
    const TorqueControlConfig *config = &drive_config->torque;
    TorqueControlState *state = &drive->torque;
    float friction_a = 0;
    if (config->controller.enabled) {
        if (!algorithm_friction_step(&config->friction,
                                     &state->friction,
                                     state->motor_speed / drive_config->ratio,
                                     state->reference_speed_rad_s,
                                     state->motion_reference_valid,
                                     dt,
                                     &friction_a))
            return false;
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
            effort = fmaxf(minimum, fminf(maximum, effort + state->damping_nm));
        }
    } else if (!project_config.torque.controller.enabled) {
        if (!algorithm_friction_step(&config->friction,
                                     &state->friction,
                                     state->motor_speed / drive_config->ratio,
                                     state->reference_speed_rad_s,
                                     state->motion_reference_valid,
                                     dt,
                                     &friction_a))
            return false;
        if (state->valid && config->vibration_damping.gain > 0.0f)
            effort += state->damping_nm;
    }
    float base_iq_a = 0;
    if (!actuator_effort_to_current(&drive_config->torque_calibration,
                                    effort,
                                    drive_config->current.current_limit_a,
                                    &base_iq_a))
        return false;
    const float limit_a = drive_config->current.current_limit_a;
    *current_a = fmaxf(-limit_a, fminf(limit_a, base_iq_a + friction_a));
    return isfinite(*current_a);
}
