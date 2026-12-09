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
#include "composition/control_feedback.inc"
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
#include "composition/control_speed_reset.inc"
    }
    drive_state->previous_output.mode_status = drive_state->control_timing.mode_status;
    if (!drive_state->calibrating)
        drive_state->forced_speed_rad_s = 0;
    const bool halt = (cmd->controlword & 0x100u) != 0;
#include "composition/control_motion_request.inc"
    const uint32_t blocking =
        (drive_state->faults | drive_state->policy_faults) &
        ~((cmd->sensorless || control_mode_is_open_loop(cmd->mode) || cmd->mode == CONTROL_MODE_HM)
              ? (uint32_t)FAULT_ELECTRICAL_OFFSET
              : 0u);
#include "composition/control_homing.inc"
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
#include "composition/control_disabled_reset.inc"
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
#include "composition/control_motion_modes.inc"
    drive_state->control_timing.effort = effort;
    drive_state->control_timing.mode_status = drive_state->previous_output.mode_status;
    if (!ok || !torque_control_effort(drive_state, effort, dt, &drive_state->held_iq_a))
        fault_trip(drive_state, FAULT_NUMERIC, &drive_state->previous_output);
}
