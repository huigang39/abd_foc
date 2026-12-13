#include "drive.h"
#include "control.h"
#include "fault.h"
#include "position_tracker.h"
#include <math.h>
#define TAU 6.283185307179586f

uint32_t control_clock_step(ControlClock *clock, uint32_t divider, uint32_t elapsed_us) {
    if (!divider)
        divider = 1;
    clock->elapsed_us += elapsed_us;
    if (clock->started && ++clock->ticks < divider)
        return 0;
    clock->started = true;
    clock->ticks = 0;
    const uint32_t elapsed = clock->elapsed_us;
    clock->elapsed_us = 0;
    return elapsed;
}

static void reached(DriveState *drive_state, bool inside, uint32_t elapsed) {
    MotionState *motion_state = &drive_state->motion;
    if (!inside) {
        motion_state->reached_us = 0;
        drive_state->previous_output.mode_status &= ~(1u << 10);
    } else if (motion_state->reached_us < drive_state->config.profile.target_time_us) {
        const uint32_t left = drive_state->config.profile.target_time_us - motion_state->reached_us;
        motion_state->reached_us += elapsed < left ? elapsed : left;
    }
    if (inside && motion_state->reached_us >= drive_state->config.profile.target_time_us)
        drive_state->previous_output.mode_status |= 1u << 10;
}

void control_loop_step(DriveState *drive_state, uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveCommand *cmd = &drive_state->command;
    MotionState *motion_state = &drive_state->motion;
    float dt = (float)elapsed_us * 1e-6f;
    if (!elapsed_us || elapsed_us >= 0x80000000u) {
        fault_trip(drive_state, FAULT_TIMING, &drive_state->previous_output);
        return;
    }
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    const DriveOutput *sample_output = &drive_state->sample.output;
    const double position_period_rad = 6.28318530717958647692;
    const bool valid = drive_config->speed_output_axis ? sample_output->output_position_valid
                                                       : sample_output->motor_position_valid;
    const float angle = drive_config->speed_output_axis
                            ? sample_frame->output_angle_rad * drive_state->output_encoder_direction
                            : sample_frame->motor_angle_rad * drive_state->encoder_direction;
    const int8_t direction = drive_config->speed_output_axis ? drive_state->output_encoder_direction
                                                            : drive_state->encoder_direction;
    if (direction != drive_state->feedback_direction) {
        speed_observer_reset(&drive_state->observer);
        drive_state->feedback_direction = direction;
    }
    const SpeedObserverOutput speed =
        speed_observer_sample(&drive_state->observer, angle, sample_frame->motor_sample_us,
                              sample_frame->now_us, valid);
    drive_state->speed_valid = speed.valid;
    const bool position_valid = drive_config->position_output_axis
                                    ? sample_output->output_position_valid
                                    : sample_output->motor_position_valid;
    const double measured_position = drive_config->position_output_axis
                                        ? drive_state->sample.output_position_rad
                                        : drive_state->sample.motor_position_rad / drive_config->ratio;
    drive_state->position_rad = measured_position;
    drive_state->position_ready = position_valid;
    drive_state->previous_output.position_valid = position_valid;
    drive_state->previous_output.position_rad = drive_state->position_rad;
    drive_state->previous_output.speed_rad_s =
        speed.valid
            ? speed.velocity_rad_s / (drive_config->speed_output_axis ? 1.0f : drive_config->ratio)
            : 0;
    drive_state->torque.pll_speed_ready = !drive_config->speed_output_axis && speed.valid;
    drive_state->torque.pll_speed_rad_s =
        drive_state->torque.pll_speed_ready ? speed.velocity_rad_s / drive_config->ratio : 0;
    if (cmd->sensorless) {
        const SensorlessOutput *estimated = &drive_state->sample.sensorless;
        const double position = estimated->position_rad / (drive_config->pole_pairs * drive_config->ratio);
        if (!drive_state->sensorless_active || estimated->stage == 0)
            drive_state->sensorless_position_offset = drive_state->position_rad - position;
        drive_state->position_rad = position + drive_state->sensorless_position_offset;
        drive_state->position_ready = drive_state->speed_valid = estimated->valid;
        drive_state->previous_output.position_valid = estimated->valid;
        drive_state->previous_output.position_rad = drive_state->position_rad;
        drive_state->previous_output.speed_rad_s = estimated->speed_rad_s /
            (drive_config->pole_pairs * drive_config->ratio);
        if (estimated->stage >= 3 && drive_state->sensorless_stage < 3) {
            float seed = 0;
            if (actuator_current_to_effort(&drive_config->torque_calibration, estimated->seed_iq_a, &seed))
                drive_state->speed.integral = seed - drive_config->speed.kp *
                    (cmd->speed_rad_s - drive_state->previous_output.speed_rad_s);
        }
        drive_state->sensorless_stage = estimated->stage;
    } else {
        if (drive_state->sensorless_active && position_valid && drive_state->position_origin_ready) {
            const double prev_raw = drive_state->previous_output.position_rad -
                drive_config->position_offset_rad - drive_state->position_turn_offset_rad;
            if (isfinite(prev_raw))
                drive_state->position_turn_offset_rad += prev_raw - drive_state->position_rad;
        }
        drive_state->sensorless_stage = 0;
    }
    drive_state->sensorless_active = cmd->sensorless;
    torque_control_sample(drive_state, dt);
    if (drive_state->previous_output.position_valid && !drive_state->position_origin_ready) {
        drive_state->position_origin_ready = true;
        const double initial_position = drive_state->sample.output.output_position_valid
                                            ? drive_state->sample.output_position_rad
                                            : drive_state->position_rad;
        drive_state->position_turn_offset_rad =
            position_tracker_origin_offset(drive_state->position_rad, initial_position,
                                           drive_config->position_offset_rad);
    }
    drive_state->position_rad +=
        drive_config->position_offset_rad + drive_state->position_turn_offset_rad;
    drive_state->previous_output.position_rad = drive_state->position_rad;
    if (drive_state->position_zero_requested) {
        const bool permitted = drive_config->output_zero_enabled && cmd->valid && !cmd->enable &&
                               !cmd->calibrate && !cmd->cancel_zero && !drive_state->calibrating &&
                               !drive_state->sample.output.gate_enabled;
        if (!permitted) {
            drive_state->position_zero_requested = false;
        } else if (drive_state->previous_output.position_valid) {
            drive_state->position_zero_requested = false;
            const double offset = drive_config->position_offset_rad - drive_state->position_rad;
            drive_state->config.position_offset_rad = (float)remainder(offset, position_period_rad);
            drive_state->position_turn_offset_rad += offset - drive_config->position_offset_rad;
            drive_state->position_rad = drive_state->previous_output.position_rad = 0;
            drive_state->motion_requested = false;
            motion_state->initialized = false;
        } else if (elapsed_us >= 1000000u - drive_state->position_zero_wait_us) {
            drive_state->position_zero_requested = false;
            fault_trip(drive_state, FAULT_ENCODER_TIMEOUT, &drive_state->previous_output);
        } else {
            drive_state->position_zero_wait_us += elapsed_us;
        }
    }
    if (drive_state->control_mode_sequence != drive_state->mode_sequence) {
        drive_state->control_timing = (ControlTiming){0};
        torque_control_reset_output(&drive_state->torque);
        const bool homed = motion_state->homed;
        *motion_state = (MotionState){.homed = homed};
        drive_state->control_mode_sequence = drive_state->mode_sequence;
        speed_controller_reset(&drive_state->speed);
    }
    drive_state->previous_output.mode_status = drive_state->control_timing.mode_status;
    if (!drive_state->calibrating)
        drive_state->forced_speed_rad_s = 0;
    const bool halt = (cmd->controlword & 0x100u) != 0;
    const DriveCommand *request = &drive_state->motion_request;
    const bool start = drive_state->motion_requested && request->mode == cmd->mode;
    const uint32_t blocking =
        (drive_state->faults | drive_state->policy_faults) &
        ~((cmd->sensorless || control_mode_is_open_loop(cmd->mode) || cmd->mode == CONTROL_MODE_HM)
              ? (uint32_t)FAULT_ELECTRICAL_OFFSET
              : 0u);
    if (cmd->mode == CONTROL_MODE_HM && cmd->valid && !blocking && !drive_state->calibrating) {
        if (start && !halt) {
            drive_state->motion_requested = false;
            motion_state->setpoint_sequence = request->setpoint_sequence;
            motion_state->homing_error = !drive_state->position_ready;
            motion_state->homed = !motion_state->homing_error;
            if (motion_state->homed) {
                drive_state->position_turn_offset_rad += drive_config->profile.home_offset - drive_state->position_rad;
                drive_state->position_rad = drive_config->profile.home_offset;
            }
        }
        drive_state->previous_output.position_rad = drive_state->position_rad;
        drive_state->previous_output.mode_status = motion_state->homing_error ? 0x2400u
                                                   : motion_state->homed      ? 0x1400u
                                                                              : 0x400u;
        speed_controller_reset(&drive_state->speed);
        return;
    }
    if (!cmd->valid || !cmd->enable || drive_state->calibrating || blocking ||
        (control_mode_requires_feedback(cmd->mode) &&
         !drive_state->previous_output.position_valid)) {
        drive_state->control_timing = (ControlTiming){0};
        drive_state->held_iq_a = 0;
        motion_state->initialized = false;
        drive_state->motion_requested = false;
        motion_state->velocity = motion_state->effort = motion_state->forced_speed =
            motion_state->position_integral = 0;
        motion_state->busy = motion_state->queued = motion_state->acknowledged = false;
        torque_control_reset_output(&drive_state->torque);
        speed_controller_reset(&drive_state->speed);
        return;
    }
    if (!motion_state->initialized) {
        motion_state->position = motion_state->goal = drive_state->previous_output.position_rad;
        motion_state->velocity = drive_state->previous_output.speed_rad_s;
        motion_state->initialized = true;
    }
    if (cmd->mode == CONTROL_MODE_IF || cmd->mode == CONTROL_MODE_VF) {
        motion_state->forced_speed = motion_ramp(motion_state->forced_speed,
                                                 halt ? 0 : cmd->speed_rad_s,
                                                 drive_config->open_loop.acceleration,
                                                 drive_config->open_loop.acceleration,
                                                 dt);
        drive_state->forced_speed_rad_s =
            motion_state->forced_speed * drive_config->ratio * drive_config->pole_pairs;
        if (!isfinite(drive_state->forced_speed_rad_s))
            fault_trip(drive_state, FAULT_NUMERIC, &drive_state->previous_output);
        return;
    }
    if (cmd->mode == CONTROL_MODE_ASC)
        return;
    if (drive_config->torque.controller.enabled && !drive_state->torque.valid) {
        const uint32_t reason = drive_state->torque.feedback_error;
        const uint32_t waiting = TORQUE_FEEDBACK_MISSING | TORQUE_FEEDBACK_MOTOR |
                                 TORQUE_FEEDBACK_OUTPUT;
        drive_state->held_iq_a = 0;
        if (reason & ~waiting) {
            drive_state->torque.fault_reason = reason;
            fault_trip(drive_state, reason & TORQUE_FEEDBACK_TIME ? FAULT_TIMING : FAULT_NUMERIC,
                       &drive_state->previous_output);
        }
        return;
    }
    if (cmd->sensorless && !drive_config->sensorless.startup && drive_state->sample.sensorless.stage < 3) {
        drive_state->held_iq_a = 0;
        torque_control_reset_output(&drive_state->torque);
        return;
    }
    const uint32_t torque_elapsed = control_clock_step(
        &drive_state->control_timing.torque, drive_config->loop_dividers.torque, elapsed_us);
    if (!torque_elapsed)
        return;
    elapsed_us = torque_elapsed;
    dt = (float)torque_elapsed * 1e-6f;
    float effort = drive_state->control_timing.effort;
    bool ok = true;
    if (cmd->mode == CONTROL_MODE_CST) {
        drive_state->torque.motion_reference_valid = false;
        effort = halt ? 0 : cmd->effort;
    } else if (cmd->mode == CONTROL_MODE_PT) {
        drive_state->torque.motion_reference_valid = false;
        motion_state->effort = motion_ramp(motion_state->effort,
                                           halt ? 0 : cmd->effort,
                                           drive_config->profile.effort_slope,
                                           drive_config->profile.effort_slope,
                                           dt);
        effort = motion_state->effort;
        float actual = 0;
        ok = actuator_current_to_effort(
            &drive_config->torque_calibration, drive_state->sample.output.iq_a, &actual);
        reached(drive_state,
                fabsf(actual - (halt ? 0 : cmd->effort)) <= drive_config->profile.effort_window,
                elapsed_us);
    }
    else if (cmd->mode == CONTROL_MODE_PD) {
        drive_state->torque.reference_speed_rad_s = halt ? 0 : cmd->speed_rad_s;
        drive_state->torque.motion_reference_valid = true;
        speed_controller_reset(&drive_state->speed);
        const uint32_t pd_elapsed = control_clock_step(
            &drive_state->control_timing.pd, drive_config->loop_dividers.pd, elapsed_us);
        if (pd_elapsed) {
            const float kp = cmd->pd_override ? cmd->pd_kp : drive_config->pd_kp;
            const float kd = cmd->pd_override ? cmd->pd_kd : drive_config->pd_kd;
            effort = halt ? 0
                          : kp * (cmd->position_rad - drive_state->position_rad) +
                                kd * (cmd->speed_rad_s - drive_state->previous_output.speed_rad_s) +
                                cmd->effort;
            ok = drive_config->pd_enabled && drive_state->speed_valid && isfinite(kp) && kp >= 0 &&
                 isfinite(kd) && kd >= 0;
        }
    } else {
        const uint32_t speed_elapsed = control_clock_step(
            &drive_state->control_timing.speed, drive_config->loop_dividers.speed, elapsed_us);
        if (speed_elapsed) {
            const float speed_dt = (float)speed_elapsed * 1e-6f;
            float velocity = halt ? 0 : cmd->speed_rad_s;
            if (cmd->mode == CONTROL_MODE_PV) {
                motion_state->velocity = motion_ramp(motion_state->velocity,
                                                     velocity,
                                                     drive_config->profile.acceleration,
                                                     drive_config->profile.deceleration,
                                                     speed_dt);
                velocity = motion_state->velocity;
                reached(drive_state,
                        fabsf((halt ? 0 : cmd->speed_rad_s) -
                              drive_state->previous_output.speed_rad_s) <=
                            drive_config->profile.velocity_window,
                        speed_elapsed);
            } else if (cmd->mode == CONTROL_MODE_PP || cmd->mode == CONTROL_MODE_CSP) {
                const uint32_t position_elapsed =
                    control_clock_step(&drive_state->control_timing.position,
                                       drive_config->loop_dividers.position,
                                       speed_elapsed);
                velocity = drive_state->control_timing.velocity;
                if (position_elapsed) {
                    velocity = halt ? 0 : cmd->speed_rad_s;
                    const float position_dt = (float)position_elapsed * 1e-6f;
                    double position = cmd->position_rad;
                    if (cmd->mode == CONTROL_MODE_PP) {
                        if (!(cmd->controlword & 0x10u))
                            motion_state->acknowledged = false;
                        if (start) {
                            drive_state->motion_requested = false;
                            motion_state->setpoint_sequence = request->setpoint_sequence;
                            const bool immediate = (request->controlword & 0x20u) != 0;
                            const bool relative = (request->controlword & 0x40u) != 0;
                            const double goal = request->position_rad +
                                               (relative ? (immediate ? drive_state->position_rad
                                                                      : motion_state->goal)
                                                         : 0);
                            if (!isfinite(goal)) {
                                fault_trip(
                                    drive_state, FAULT_NUMERIC, &drive_state->previous_output);
                                return;
                            }
                            if (!motion_state->busy || immediate) {
                                motion_state->goal = goal;
                                motion_state->busy = true;
                                motion_state->queued = false;
                                motion_state->acknowledged = true;
                            } else if (!motion_state->queued) {
                                motion_state->queued_goal = goal;
                                motion_state->queued = true;
                                motion_state->acknowledged = true;
                            }
                            motion_state->reached_us = 0;
                        }
                        motion_position(motion_state,
                                        &drive_config->profile,
                                        drive_config->profile.velocity_limit,
                                        position_dt,
                                        halt);
                        if (!motion_state->busy && motion_state->queued && !halt) {
                            motion_state->goal = motion_state->queued_goal;
                            motion_state->busy = true;
                            motion_state->queued = false;
                        }
                        position = motion_state->position;
                        velocity = motion_state->velocity + (halt ? 0.0f : cmd->speed_rad_s);
                        if (motion_state->acknowledged && (cmd->controlword & 0x10u))
                            drive_state->previous_output.mode_status |= 0x1000u;
                        else
                            drive_state->previous_output.mode_status &= ~0x1000u;
                        reached(drive_state,
                                halt ? fabsf(drive_state->previous_output.speed_rad_s) <=
                                           drive_config->profile.velocity_window
                                     : !motion_state->busy && !motion_state->queued &&
                                           fabs(motion_state->goal - drive_state->position_rad) <=
                                               drive_config->profile.position_window,
                                position_elapsed);
                    } else if (halt) {
                        position = drive_state->position_rad;
                        motion_state->position_integral = 0;
                    }
                    ok = motion_position_loop(&drive_config->position,
                                              motion_state,
                                              position,
                                              drive_state->position_rad,
                                              velocity,
                                              drive_state->previous_output.speed_rad_s,
                                              drive_config->speed.speed_limit_rad_s,
                                              position_dt,
                                              &velocity);
                    drive_state->control_timing.velocity = velocity;
                    if (cmd->mode == CONTROL_MODE_CSP)
                        drive_state->previous_output.mode_status |= 0x1000u;
                }
            }
            drive_state->control_timing.velocity = velocity;
            drive_state->torque.reference_speed_rad_s = velocity;
            drive_state->torque.motion_reference_valid = true;
            ok = ok && speed_controller_step_position(&drive_config->speed,
                                             &drive_state->speed,
                                             velocity,
                                             drive_state->previous_output.speed_rad_s,
                                             cmd->sensorless ? drive_state->sample.sensorless.position_rad /
                                                 (drive_config->pole_pairs * drive_config->ratio) : drive_config->speed_output_axis
                                                 ? drive_state->sample.output_position_rad
                                                 : drive_state->sample.motor_position_rad / drive_config->ratio,
                                             speed_dt,
                                             drive_state->speed_valid,
                                             &effort);

            if (!halt)
                effort += cmd->effort;
        }
    }
    drive_state->control_timing.effort = effort;
    drive_state->control_timing.mode_status = drive_state->previous_output.mode_status;
    if (!ok || !torque_control_effort(drive_state, effort, dt, &drive_state->held_iq_a))
        fault_trip(drive_state, FAULT_NUMERIC, &drive_state->previous_output);
}
