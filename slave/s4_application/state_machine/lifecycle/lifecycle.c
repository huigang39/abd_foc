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
        drive_state->sound_angle_locked = false;
        drive_state->sound_hfi_wait_us = 0u;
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
        drive_state->sound_angle_locked = false;
        drive_state->sound_hfi_wait_us = 0u;
        if (drive_requests_brake(drive_state, blocking) && !drive_state->reset_pending &&
            !drive_state->sample.frame.hardware_fault && drive_state->sample.output.offset_ready) {
            ref->enabled = ref->forced = ref->short_circuit = true;
            ref->short_circuit_duty = 1.0f;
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
        const bool sensorless_hfi = drive_config->angle_source == ANGLE_SENSORLESS &&
                                    drive_config->sensorless.source != 0u &&
                                    drive_config->sensorless.startup == 1u;
        const float elec_scale = drive_config->pole_pairs * drive_config->ratio;
        if (drive_state->calibration_kind == 5u) {
            ref->iq_a = drive_state->calibration_iq_a;
            ref->enabled = drive_state->aligned &&
                           drive_state->harmonic_reducer_torque_ripple_identification.active &&
                           drive_state->harmonic_reducer_torque_ripple_identification.stage < 4u &&
                           isfinite(ref->iq_a);
            return;
        }
        if (drive_state->calibration_kind == 4u) {
            const bool cogging_active = drive_state->cogging_identification.active;
            ref->friction_calibration = !cogging_active;
            if (sensorless_hfi) {
                ref->sensorless = true;
                ref->sensorless_config = drive_config->sensorless;
                const float ref_vel = cogging_active
                                          ? drive_state->cogging_identification.reference_rad_s
                                          : drive_state->friction_identification.reference_rad_s;
                ref->sensorless_velocity_rad_s = ref_vel * elec_scale;
                ref->electrical_velocity_rad_s = drive_state->sample.sensorless.velocity_rad_s;
            } else {
                ref->electrical_velocity_rad_s =
                    drive_state->torque.motor_velocity * drive_config->pole_pairs;
            }
            const FrictionThermal *thermal = &drive_state->thermal;
            if (!cogging_active && thermal->requested && thermal->phase == FT_RELEASE) {
                ref->id_a = 0.0f;
                ref->iq_a = 0.0f;
                ref->enabled = sensorless_hfi && isfinite(ref->electrical_velocity_rad_s);
                return;
            }
            const bool heating =
                !cogging_active && thermal->requested && thermal->phase != FT_MEASURE;
            if (!drive_state->friction_waiting_sensorless) {
                const float proc_limit = cogging_active
                                             ? drive_config->cogging_identification.current_a
                                             : drive_config->friction_identification.current_a;
                ref->current.current_limit_a =
                    fminf(ref->current.current_limit_a,
                          heating ? thermal->heater.vector_limit : proc_limit);
            }
            ref->id_a = heating ? drive_state->calibration_id_a : 0.0f;
            ref->iq_a = drive_state->calibration_iq_a;
            ref->enabled = (sensorless_hfi || drive_state->aligned) &&
                           (cogging_active || drive_state->friction_identification.active ||
                            drive_state->friction_waiting_sensorless) &&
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
        const float elec_scale = drive_config->pole_pairs * drive_config->ratio;
        const bool halt_req = (cmd->controlword & 0x100u) != 0u;
        ref->sensorless_velocity_rad_s = (halt_req ? 0.0f : cmd->velocity_rad_s) * elec_scale;
        if (ref->sensorless && drive_config->sensorless.startup) {
            const float target = drive_state->torque.motion_reference_valid
                                     ? drive_state->torque.reference_velocity_rad_s
                                     : drive_state->sample.sensorless.velocity_rad_s / elec_scale;
            float electrical = target * elec_scale;
            if (cmd->mode == CONTROL_MODE_CSV &&
                fabsf(ref->sensorless_velocity_rad_s) < fabsf(electrical))
                electrical = ref->sensorless_velocity_rad_s;
            ref->sensorless_velocity_rad_s = electrical;
        } else if (ref->sensorless && !drive_config->sensorless.startup) {
            const float sw = drive_config->sensorless.switch_rad_s;
            const float actual_vel = drive_state->sample.sensorless.velocity_rad_s;
            const bool high_locked = drive_state->sample.sensorless.stage >= 4u;
            if (cmd->mode == CONTROL_MODE_PV && drive_state->sample.sensorless.stage >= 3u &&
                drive_state->torque.motion_reference_valid) {
                ref->sensorless_velocity_rad_s =
                    drive_state->torque.reference_velocity_rad_s * elec_scale;
            } else if (cmd->mode == CONTROL_MODE_CST || cmd->mode == CONTROL_MODE_PT) {
                const float cmd_iq = halt_req ? 0.0f : cmd->iq_a;
                const float iq_deadband = fminf(0.05f, drive_config->sensorless.current_a * 0.05f);
                if (high_locked) {
                    const bool opposing =
                        fabsf(cmd_iq) <= iq_deadband || (cmd_iq * actual_vel < 0.0f);
                    if (!opposing && fabsf(actual_vel) >= sw * 0.75f)
                        ref->sensorless_velocity_rad_s =
                            copysignf(fmaxf(fabsf(actual_vel), sw * 1.35f), cmd_iq);
                    else if (opposing && fabsf(actual_vel) >= sw * 1.05f)
                        ref->sensorless_velocity_rad_s =
                            copysignf(fmaxf(fabsf(actual_vel), sw * 1.35f), actual_vel);
                    else
                        ref->sensorless_velocity_rad_s = 0.0f;
                } else if (fabsf(cmd_iq) > iq_deadband) {
                    ref->sensorless_velocity_rad_s = copysignf(sw * 1.35f, cmd_iq);
                } else {
                    ref->sensorless_velocity_rad_s = 0.0f;
                }
            } else if (cmd->mode == CONTROL_MODE_CSP || cmd->mode == CONTROL_MODE_PP ||
                       cmd->mode == CONTROL_MODE_PD) {
                if (drive_state->sample.sensorless.stage >= 3u &&
                    drive_state->torque.motion_reference_valid) {
                    ref->sensorless_velocity_rad_s =
                        drive_state->torque.reference_velocity_rad_s * elec_scale;
                } else if (high_locked && cmd->mode == CONTROL_MODE_PD) {
                    ref->sensorless_velocity_rad_s =
                        fabsf(actual_vel) >= sw * 1.05f
                            ? copysignf(fmaxf(fabsf(actual_vel), sw * 1.35f), actual_vel)
                            : 0.0f;
                } else if (halt_req) {
                    ref->sensorless_velocity_rad_s = 0.0f;
                } else {
                    const double goal = (cmd->mode == CONTROL_MODE_PP && drive_state->motion.busy)
                                            ? drive_state->motion.goal
                                            : cmd->position_rad;
                    const float pos_err = (float)(goal - drive_state->position_rad);
                    const float kp = cmd->mode == CONTROL_MODE_PD
                                         ? fmaxf(drive_config->position.kp, 3.0f)
                                         : fmaxf(drive_config->position.kp, 1.0f);
                    const float lim =
                        cmd->mode == CONTROL_MODE_PP && drive_config->profile.velocity_limit > 0.0f
                            ? fminf(drive_config->profile.velocity_limit,
                                    drive_config->velocity.velocity_limit_rad_s)
                            : drive_config->velocity.velocity_limit_rad_s;
                    float mech_vel = cmd->velocity_rad_s + pos_err * kp;
                    if (lim > 0.0f)
                        mech_vel = fmaxf(-lim, fminf(lim, mech_vel));
                    if (fabsf(pos_err) <= drive_config->profile.position_window &&
                        fabsf(cmd->velocity_rad_s) < 1e-3f)
                        mech_vel = 0.0f;
                    ref->sensorless_velocity_rad_s = mech_vel * elec_scale;
                }
            }
        }
        ref->forced = false;
        ref->angle_rad = cmd->forced_angle_rad;
        if (control_mode_is_open_loop(cmd->mode)) {
            ref->forced = true;
            ref->electrical_velocity_rad_s = drive_state->forced_velocity_rad_s;
            ref->short_circuit = cmd->mode == CONTROL_MODE_ASC && !(cmd->controlword & 0x100u);
            if (!ref->short_circuit)
                return;
            ref->short_circuit_duty =
                isfinite(cmd->effort) ? fmaxf(0.0f, fminf(1.0f, cmd->effort * 0.01f)) : 0.0f;
        } else if (cmd->mode == CONTROL_MODE_CST) {
            ref->id_a = cmd->id_a;
            if (cmd->controlword & 0x100u) {
                ref->id_a = 0;
                ref->iq_a = 0;
            } else if (!drive_config->loop_dividers.torque &&
                       !drive_config->torque.controller.enabled &&
                       drive_config->torque.friction.gain == 0) {
                if (drive_config->torque.controller.limit_nm > 0.0f && isfinite(cmd->effort)) {
                    const float limit_nm = drive_config->torque.controller.limit_nm;
                    const float clamped = fmaxf(-limit_nm, fminf(limit_nm, cmd->effort));
                    float iq = NAN;
                    ref->iq_a =
                        actuator_effort_to_current_fast(&drive_config->torque_calibration,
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
            ref->id_a = (cmd->controlword & 0x100u) ? 0.0f : cmd->id_a;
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
    if (ref->enabled && ref->sensorless && !ref->forced && !drive_state->calibrating &&
        !drive_state->torque.zero.active) {
        if ((drive_state->sample.sensorless.hfi.valid ||
             drive_state->sample.sensorless.hfi.axis_valid) &&
            isfinite(drive_state->sample.sensorless.angle_rad)) {
            drive_state->sound_angle_rad = drive_state->sample.sensorless.angle_rad;
            drive_state->sound_angle_locked = true;
            drive_state->sound_hfi_wait_us = 0u;
        }
        const bool sound_active = drive_state->sound.duration_us != 0u ||
                                  drive_state->sound_pcm_active || cmd->sound.polyphonic ||
                                  cmd->sound.frequency_hz > 0.0f;
        const bool motion_idle = fabsf(ref->sensorless_velocity_rad_s) < 1e-3f &&
                                 fabsf(drive_state->sample.sensorless.velocity_rad_s) < 5.0f &&
                                 fabsf(cmd->id_a) < 1e-3f &&
                                 ((cmd->mode == CONTROL_MODE_CST || cmd->mode == CONTROL_MODE_PT)
                                      ? (fabsf(cmd->iq_a) < 1e-3f)
                                      : (fabsf(cmd->velocity_rad_s) < 1e-3f &&
                                         drive_state->sample.sensorless.stage < 4u));
        if (!motion_idle) {
            drive_state->sound_angle_locked = false;
            drive_state->sound_hfi_wait_us = 0u;
        } else if (sound_active) {
            const bool hfi_available = drive_config->sensorless.hfi.frequency_hz >= 500.0f &&
                                       drive_config->sensorless.hfi.voltage_v > 0.0f &&
                                       drive_config->sensorless.hfi.signal_floor_a > 0.0f;
            if (!drive_state->sound_angle_locked && hfi_available &&
                drive_state->sound_hfi_wait_us < 400000u) {
                const uint32_t step_us = drive_config->task_period_us[TASK_CONTROL]
                                             ? drive_config->task_period_us[TASK_CONTROL]
                                             : 1000u;
                drive_state->sound_hfi_wait_us += step_us;
                ref->sensorless_config.startup = 1u;
                ref->sensorless_velocity_rad_s = 0.0f;
                ref->id_a = 0.0f;
                ref->iq_a = 0.0f;
            } else {
                ref->sensorless = false;
                ref->forced = true;
                ref->sound_only = true;
                ref->id_a = 0.0f;
                ref->iq_a = 0.0f;
                ref->angle_rad =
                    drive_state->sound_angle_locked
                        ? drive_state->sound_angle_rad
                        : (isfinite(drive_state->sample.angle_rad) ? drive_state->sample.angle_rad
                                                                   : 0.0f);
                ref->electrical_velocity_rad_s = 0.0f;
            }
        }
    } else if (!ref->enabled || !ref->sound_only) {
        drive_state->sound_angle_locked = false;
        drive_state->sound_hfi_wait_us = 0u;
    }
    if (ref->enabled && (!ref->forced || ref->sound_only) && !drive_state->calibrating &&
        !drive_state->torque.zero.active)
        ref->sound = drive_state->sound;
}
