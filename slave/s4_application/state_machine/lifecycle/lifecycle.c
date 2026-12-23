#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>

void drive_state_command(DriveState *drive_state, const DriveCommand *command) {
    const bool changed =
        command->enable != drive_state->was_enable || command->mode != drive_state->previous_mode;
    const bool start = command->valid && (command->controlword & 0x10u) &&
                       (command->mode == CONTROL_MODE_HM ||
                        (command->mode == CONTROL_MODE_PP && command->enable)) &&
                       (command->setpoint_sequence != drive_state->command.setpoint_sequence ||
                        command->mode != drive_state->command.mode);
    if (command->valid && command->zero_torque && !drive_state->command.zero_torque)
        drive_state->torque.zero_requested = true;
    if (command->valid && command->zero_position && !drive_state->command.zero_position) {
        drive_state->position_zero_requested = true;
        drive_state->position_zero_wait_us = 0;
    }
    if (changed || !command->valid || (!command->enable && command->mode != CONTROL_MODE_HM))
        drive_state->motion_requested = false;
    drive_state->command = *command;
    drive_state->reset_pending |= command->reset_fault;
    if (changed) {
        ++drive_state->mode_sequence;
        drive_state_disable(drive_state, &drive_state->previous_output);
        drive_state->was_enable = command->enable;
        drive_state->previous_mode = command->mode;
    }

    if (start) {
        drive_state->motion_request = *command;
        drive_state->motion_requested = true;
    }
    if (!command->calibrate) {
        drive_state->calibrating = false;
        drive_state->was_calibrate = false;
    }
}

void drive_state_setpoint(DriveState *drive_state, DriveSetpoint *ref) {
    const DriveCommand *cmd = &drive_state->command;
    const DriveConfig *drive_config = &drive_state->config;
    drive_state_update(drive_state, &drive_state->previous_output);
    *ref = (DriveSetpoint){
        .current = drive_config->current,
        .pole_pairs = drive_config->pole_pairs,
        .phase_overcurrent_limit_a =
            current_phase_protection_limit_a(drive_config->current.current_limit_a,
                                             drive_config->adc_current_scale_a,
                                             drive_config->adc_rail),
        .flux_pll_hz = drive_config->flux_observer.pll_bandwidth_hz,
        .sliding_pll_hz = drive_config->sliding_mode_observer.pll_bandwidth_hz,
        .sliding_gain_v = drive_config->sliding_mode_observer.gain_v,
        .modulation = drive_config->modulation,
        .status = drive_state->previous_output,
        .reset_sequence = drive_state->reset_sequence,
        .mode_sequence = drive_state->mode_sequence,
        .electrical_offset_rad = drive_state->electrical_offset_rad,
        .encoder_direction = drive_state->encoder_direction,
        .encoder_calibration_observer = (uint8_t)drive_config->encoder_calibration_observer};
    ref->capture_offset =
        drive_config->offset_on_enable &&
        ((cmd->valid && (cmd->enable || (cmd->controlword & 0x8fu) == 15u || cmd->calibrate)) ||
         drive_state->torque.zero.active || drive_state->startup_sound.capturing_offset ||
         drive_state->startup_sound.active);
    ref->offset_pwm_enabled = drive_config->offset_pwm_enabled;
    ref->offset_pwm_duty = drive_config->offset_pwm_duty;
    const uint32_t blocking =
        (drive_state->faults | drive_state->policy_faults) &
        ~((drive_state->calibrating || cmd->sensorless || control_mode_is_open_loop(cmd->mode) ||
           cmd->mode == CONTROL_MODE_HM || drive_state->startup_sound.active)
              ? (uint32_t)FAULT_ELECTRICAL_OFFSET
              : 0u);
    if (blocking) {
        if (drive_requests_brake(drive_state, blocking) && !drive_state->reset_pending &&
            !drive_state->sample.frame.hardware_fault && drive_state->sample.output.offset_ready) {
            ref->enabled = ref->forced = ref->short_circuit = true;
        }
        return;
    }
    if (drive_state->startup_sound.active && drive_state->sample.output.offset_ready &&
        !drive_state->reset_pending && !drive_state->calibrating &&
        !drive_state->torque.zero.active &&
        !(cmd->valid && (cmd->enable || cmd->calibrate || cmd->zero_torque))) {
        const bool use_encoder = drive_state->aligned &&
                                 drive_config->angle_source == ANGLE_ENCODER &&
                                 drive_state->sample.frame.motor_valid &&
                                 isfinite(drive_state->sample.frame.motor_angle_rad) &&
                                 !(drive_state->sample.frame.motor_encoder_faults &
                                   (FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM));
        ref->id_a = 0.0f;
        ref->iq_a = 0.0f;
        if (!use_encoder) {
            ref->forced = true;
            ref->sound_only = true;
            ref->angle_rad = 0.0f;
            ref->electrical_velocity_rad_s = 0.0f;
        }
        ref->enabled = true;
        ref->sound = drive_state->sound;
        return;
    }
    if (!drive_state->sample.output.offset_ready || !cmd->valid || drive_state->reset_pending ||
        (cmd->enable && cmd->calibrate))
        return;
    if (drive_state->torque.zero.active) {
        if (!cmd->enable && !cmd->calibrate && !cmd->cancel_zero && drive_state->aligned &&
            drive_config->angle_source == ANGLE_ENCODER && drive_state->torque.zero.driving) {
            ref->iq_a = drive_state->torque.zero_current_a;
            ref->enabled = isfinite(ref->iq_a);
        }
        return;
    }
    if (drive_state->calibrating && cmd->calibrate) {
        if (drive_state->calibration_kind == 5u) {
            ref->iq_a = drive_state->calibration_iq_a;
            ref->enabled =
                drive_state->aligned && drive_state->torque_ripple_identification.active &&
                drive_state->torque_ripple_identification.stage < 4u && isfinite(ref->iq_a);
            return;
        }
        if (drive_state->calibration_kind == 4u) {
            ref->friction_calibration = true;
            ref->electrical_velocity_rad_s =
                drive_state->torque.motor_velocity * drive_config->pole_pairs;
            const FrictionThermal *thermal = &drive_state->thermal;
            if (thermal->requested && thermal->phase == FT_RELEASE) {
                ref->enabled = false;
                return;
            }
            const bool heating = thermal->requested && thermal->phase != FT_MEASURE;
            ref->current.current_limit_a =
                fminf(ref->current.current_limit_a,
                      heating ? thermal->heater.vector_limit
                              : drive_config->friction_identification.current_a);
            ref->id_a = heating ? drive_state->calibration_id_a : 0;
            ref->iq_a = drive_state->calibration_iq_a;
            ref->enabled = drive_state->aligned && drive_state->friction_identification.active &&
                           isfinite(ref->id_a) && isfinite(ref->iq_a) &&
                           isfinite(ref->electrical_velocity_rad_s);
            return;
        }
        ref->forced = true;
        ref->electrical_velocity_rad_s = drive_state->forced_velocity_rad_s;
        ref->encoder_calibration = drive_state->calibration_kind != 0;
        if (ref->encoder_calibration) {
            ref->observer_blend = drive_state->calibration_observer_blend;
            ref->iq_a = drive_state->calibration_iq_a;
            const uint32_t stage = (drive_state->encoder_calibration_progress >> 16) & 0xffu;
            if (stage == 0x36u || stage == 0x3fu)
                return;
        }
        ref->angle_rad = drive_state->calibration_angle_rad;
        ref->id_a = drive_state->calibration_id_a;
    } else if (cmd->enable && !cmd->calibrate) {
        if (cmd->mode == CONTROL_MODE_HM)
            return;
        if (!control_mode_is_open_loop(cmd->mode) &&
            ((drive_config->angle_source == ANGLE_ENCODER && !drive_state->aligned &&
              !cmd->sensorless) ||
             (drive_config->angle_source == ANGLE_SENSORLESS && !cmd->sensorless)))
            return;
        ref->sensorless = cmd->sensorless && drive_config->sensorless.source;
        ref->sensorless_config = drive_config->sensorless;
        ref->sensorless_velocity_rad_s = ((cmd->controlword & 0x100u) ? 0 : cmd->velocity_rad_s) *
                                         drive_config->pole_pairs * drive_config->ratio;
        if (ref->sensorless && drive_config->sensorless.startup) {
            const float target = drive_state->torque.motion_reference_valid
                                     ? drive_state->torque.reference_velocity_rad_s
                                     : drive_state->sample.sensorless.velocity_rad_s /
                                           (drive_config->pole_pairs * drive_config->ratio);
            float electrical = target * drive_config->pole_pairs * drive_config->ratio;
            if ((cmd->mode == CONTROL_MODE_PV || cmd->mode == CONTROL_MODE_CSV) &&
                fabsf(ref->sensorless_velocity_rad_s) < fabsf(electrical))
                electrical = ref->sensorless_velocity_rad_s;
            ref->sensorless_velocity_rad_s = electrical;
        }
        ref->forced = drive_config->angle_source == ANGLE_FORCED;
        ref->angle_rad = cmd->forced_angle_rad;
        if (control_mode_is_open_loop(cmd->mode)) {
            ref->forced = true;
            ref->electrical_velocity_rad_s = drive_state->forced_velocity_rad_s;
            ref->short_circuit = cmd->mode == CONTROL_MODE_ASC && !(cmd->controlword & 0x100u);
            if (cmd->mode == CONTROL_MODE_ASC && !ref->short_circuit)
                return;
            ref->voltage_mode = cmd->mode == CONTROL_MODE_VF;
            ref->voltage_v = drive_config->open_loop.boost_v +
                             drive_config->open_loop.volts_per_hz *
                                 fabsf(drive_state->forced_velocity_rad_s) / 6.283185307179586f;
            if (cmd->mode == CONTROL_MODE_IF)
                ref->id_a = drive_config->open_loop.current_a;
            if (cmd->controlword & 0x100u) {
                ref->id_a = 0;
                ref->voltage_v = 0;
            }
        } else if (cmd->mode == CONTROL_MODE_CST) {
            ref->id_a = cmd->id_a;
            if (cmd->controlword & 0x100u) {
                ref->iq_a = 0;
            } else if (!drive_config->loop_dividers.torque &&
                       !drive_config->torque.controller.enabled &&
                       drive_config->torque.friction.gain == 0) {
                if (drive_config->torque.controller.limit_nm > 0.0f && isfinite(cmd->effort)) {
                    const float limit_nm = drive_config->torque.controller.limit_nm;
                    const float clamped = fmaxf(-limit_nm, fminf(limit_nm, cmd->effort));
                    float iq = NAN;
                    ref->iq_a = actuator_effort_to_current(&drive_config->torque_calibration,
                                                           clamped,
                                                           drive_config->current.current_limit_a,
                                                           &iq)
                                    ? iq
                                    : NAN;
                } else {
                    ref->iq_a = cmd->iq_a;
                }
            } else {
                ref->iq_a = drive_state->held_iq_a;
            }
            if (!isfinite(cmd->iq_a) || !isfinite(cmd->effort))
                ref->iq_a = NAN;
        } else if (cmd->mode == CONTROL_MODE_PT) {
            ref->iq_a = drive_state->held_iq_a;
        } else if (control_mode_requires_feedback(cmd->mode)) {
#include "composition/lifecycle_motion_feedback.inc"
        } else
            return;
    } else
        return;
    if (cmd->enable && !drive_state->calibrating && drive_config->torque.controller.enabled &&
        !control_mode_is_open_loop(cmd->mode) && !drive_state->torque.valid && !cmd->sensorless)
        return;
    ref->enabled =
        isfinite(ref->id_a) && isfinite(ref->iq_a) && (!ref->forced || isfinite(ref->angle_rad));
    if (ref->enabled && !ref->forced && !drive_state->calibrating &&
        !drive_state->torque.zero.active)
        ref->sound = drive_state->sound;
}
