#include "drive.h"
#include <math.h>
#include <stddef.h>
#include <string.h>

static bool positive(float value) {
    return isfinite(value) && value > 0.0f;
}

bool drive_init(DriveState *drive_state, const DriveConfig *drive_config) {
    if (drive_state == NULL)
        return false;
    memset(drive_state, 0, sizeof(*drive_state));
    drive_state->previous_output.duty[0] = drive_state->previous_output.duty[1] =
        drive_state->previous_output.duty[2] = 0.5f;
    if (drive_config == NULL || !current_controller_validate(&drive_config->current) ||
        !actuator_torque_validate(&drive_config->torque_calibration) ||
        !actuator_stall_validate(&drive_config->stall_curve) ||
        !torque_control_validate(&drive_config->torque) ||
        !isfinite(drive_config->position_offset_rad) ||
        (torque_controller_configured(&drive_config->torque.controller) &&
         !drive_config->torque_calibration.count) ||
        ((drive_config->friction_configured || drive_config->friction_identification_enabled) &&
         !positive(drive_config->torque.velocity_cutoff_hz)) ||
        !positive(drive_config->pole_pairs) || drive_config->pole_pairs > 65535.0f ||
        floorf(drive_config->pole_pairs) != drive_config->pole_pairs ||
        !positive(drive_config->ratio) || !positive(drive_config->calibration_current_a) ||
        drive_config->calibration_current_a > drive_config->current.current_limit_a ||
        !isfinite(drive_config->adc_offset_tolerance) ||
        drive_config->adc_offset_tolerance < 0.0f ||
        drive_config->adc_offset_tolerance >= 0.5f - drive_config->adc_rail ||
        drive_config->offset_samples == 0 || drive_config->offset_samples > 65536u ||
        drive_config->sample_period_us == 0 || drive_config->sample_period_us > 1000000u ||
        drive_config->current_divider == 0 || drive_config->current_divider > 65536u ||
        ((drive_config->fault_enabled_mask & FAULT_COMMAND) &&
         drive_config->command_timeout_us == 0) ||
        drive_config->command_timeout_us >= 0x80000000u || !isfinite(drive_config->bus_min_v) ||
        drive_config->bus_min_v < 0.0f || !positive(drive_config->bus_max_v) ||
        drive_config->bus_max_v <= drive_config->bus_min_v ||
        modulation_voltage_limit(&drive_config->modulation, 1.0f) <= 0.0f ||
        (drive_config->angle_source != ANGLE_FORCED &&
         drive_config->angle_source != ANGLE_ENCODER &&
         !(drive_config->angle_source == ANGLE_SENSORLESS && drive_config->sensorless.source &&
           (drive_config->fault_enabled_mask & FAULT_SENSORLESS_CONTROL))) ||
        (drive_config->phase_loss_enabled &&
         (!drive_config->selected_fault_policies || !drive_config->phase_loss_latched ||
          drive_config->phase_loss_duration_us == 0 ||
          drive_config->phase_loss_duration_us > 10000000u)) ||
        (drive_config->overvelocity_enabled &&
         (!drive_config->selected_fault_policies || !drive_config->overvelocity_latched ||
          !positive(drive_config->overvelocity_limit_rad_s) ||
          drive_config->overvelocity_limit_rad_s > 10000.0f ||
          drive_config->overvelocity_duration_us < 1000u ||
          drive_config->overvelocity_duration_us > 10000000u)) ||
        (drive_config->oscillation_enabled &&
         (!drive_config->selected_fault_policies || !drive_config->oscillation_latched ||
          !positive(drive_config->oscillation_amplitude_a) ||
          drive_config->oscillation_amplitude_a > 500.0f || drive_config->oscillation_cycles < 2u ||
          drive_config->oscillation_cycles > 32u || drive_config->oscillation_window_us < 20000u ||
          drive_config->oscillation_window_us > 10000000u)) ||
        (drive_config->stall_enabled &&
         (!drive_config->selected_fault_policies || drive_config->stall_curve.count == 0u)))
        return false;
    if ((drive_config->fault_enabled_mask & ~(uint32_t)FAULT_ALL) ||
        ((drive_config->fault_warning_mask | drive_config->fault_brake_mask |
          drive_config->fault_latched_mask) &
         ~drive_config->fault_enabled_mask) ||
        (drive_config->fault_restart_mask & ~drive_config->fault_latched_mask) ||
        (drive_config->fault_warning_mask & drive_config->fault_brake_mask) ||
        !fault_word_bits_valid(drive_config->fault_word_bits) ||
        !positive(drive_config->adc_rail) || drive_config->adc_rail >= 0.5f ||
        drive_config->control_interval_limit_us < drive_config->sample_period_us ||
        !drive_config->control_budget_us ||
        drive_config->control_budget_us > drive_config->sample_period_us)
        return false;
    if (((drive_config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) &&
         !temperature_validate(&drive_config->motor_temperature)) ||
        ((drive_config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) &&
         !temperature_validate(&drive_config->inverter_temperature)))
        return false;
    if (!calibration_validate(&drive_config->calibration))
        return false;
    if (drive_config->friction_identification_enabled &&
        (!friction_identification_validate(&drive_config->friction_identification) ||
         !drive_config->friction_configured || drive_config->angle_source == ANGLE_FORCED ||
         drive_config->friction_identification.current_a > drive_config->current.current_limit_a ||
         drive_config->friction_identification.velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s))
        return false;
    if (drive_config->torque_ripple_identification_enabled &&
        (!torque_ripple_identification_validate(&drive_config->torque_ripple_identification) ||
         !drive_config->harmonic_configured || !drive_config->torque.sensor_enabled ||
         drive_config->torque_ripple_identification.current_a >
             drive_config->current.current_limit_a ||
         drive_config->torque_ripple_identification.velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s))
        return false;
    if (drive_config->encoder_calibration_enabled &&
        (!positive(drive_config->encoder_calibration_current_a) ||
         drive_config->encoder_calibration_current_a > drive_config->current.current_limit_a ||
         !positive(drive_config->encoder_calibration_velocity_rad_s)))
        return false;
    if (drive_config->encoder_calibration_observer &&
        (!drive_config->encoder_calibration_enabled ||
         drive_config->encoder_calibration_observer > ROTOR_OBSERVER_SLIDING_MODE ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX &&
          !drive_config->flux_observer_enabled) ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE &&
          !drive_config->sliding_mode_observer_enabled)))
        return false;
    if (drive_config->pd_enabled && (!isfinite(drive_config->pd_kp) || drive_config->pd_kp < 0.0f ||
                                     !isfinite(drive_config->pd_kd) || drive_config->pd_kd < 0.0f))
        return false;
    if (drive_config->supported_modes & ~CONTROL_MODE_ALL)
        return false;
    if ((drive_config->supported_modes &
         (CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_PV))) &&
        (!positive(drive_config->profile.acceleration) ||
         !positive(drive_config->profile.deceleration)))
        return false;
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_PP)) &&
        !positive(drive_config->profile.velocity_limit))
        return false;
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_PT)) &&
        !positive(drive_config->profile.effort_slope))
        return false;
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_HM)) &&
        (drive_config->profile.homing_method != 37 || !isfinite(drive_config->profile.home_offset)))
        return false;
    if ((drive_config->supported_modes &
         (CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_CSP))) &&
        (!isfinite(drive_config->position.kp) || drive_config->position.kp < 0 ||
         !isfinite(drive_config->position.ki) || drive_config->position.ki < 0 ||
         !isfinite(drive_config->position.kd) || drive_config->position.kd < 0))
        return false;
    if (drive_config->position.full_closed_loop &&
        !(drive_config->position_output_axis || drive_config->torque.zero_output_encoder))
        return false;
    if ((drive_config->supported_modes &
         (CONTROL_MODE_BIT(CONTROL_MODE_IF) | CONTROL_MODE_BIT(CONTROL_MODE_VF))) &&
        (!positive(drive_config->open_loop.acceleration) ||
         !positive(drive_config->open_loop.velocity_limit_rad_s)))
        return false;
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_IF)) &&
        (!positive(drive_config->open_loop.current_a) ||
         drive_config->open_loop.current_a > drive_config->current.current_limit_a))
        return false;
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_VF)) &&
        (!positive(drive_config->open_loop.volts_per_hz) ||
         !isfinite(drive_config->open_loop.boost_v) || drive_config->open_loop.boost_v < 0))
        return false;
    for (unsigned i = 0; i < 3; ++i)
        if (!positive(drive_config->adc_current_scale_a[i]))
            return false;
    for (unsigned i = 0; i < TASK_COUNT; ++i)
        if (!drive_config->task_period_us[i] || drive_config->task_period_us[i] >= 0x80000000u ||
            !drive_config->task_priority[i] || drive_config->task_priority[i] > 15u)
            return false;
    drive_state->config = *drive_config;
    if (drive_state->config.detection_limits.phase_min_window_us == 0u)
        drive_state->config.detection_limits = detection_limits_defaults();
    runtime_detection_limits = drive_state->config.detection_limits;
    drive_state->encoder_direction = 1.0f;
    drive_state->output_encoder_direction = 1.0f;
#include "composition/drive_init_feedback_init.inc"
    drive_state->configured = true;
    return true;
}
