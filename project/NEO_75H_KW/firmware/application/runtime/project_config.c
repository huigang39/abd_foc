#include "drive.h"

const DriveConfig project_config = {
    .current = {
    .kp_d = 5.513495107e-1f,
    .kp_q = 5.937610115e-1f,
    .ki = 4.712388980e2f,
    .current_limit_a = 3.323400000e1f,
    .feedforward = false,
    .resistance_ohm = 1.500000000e-1f,
    .inductance_d_h = 1.755000000e-4f,
    .inductance_q_h = 1.890000000e-4f,
    .flux_wb = 7.977000000e-3f,
    .angle_delay_cycles = 0.000000000e0f
},
    .modulation = {
    .duty_min = 4.000000000e-2f,
    .duty_max = 9.600000000e-1f
},
    .adc_current_scale_a = {1.320000000e2f, 1.320000000e2f, 1.320000000e2f},
    .adc_offset_tolerance = 2.500000000e-2f,
    .offset_samples = 1000,
    .sample_period_us = 50,
    .current_divider = 1,
    .bus_min_v = 2.400000000e1f,
    .bus_max_v = 6.000000000e1f,
    .pole_pairs = 1.000000000e1f,
    .ratio = 5.100000000e1f,
    .calibration_current_a = 1.000000000e0f,
    .bus_protection_enabled = true,
    .phase_current_protection_enabled = true,
    .angle_source = ANGLE_ENCODER,
    .selected_fault_policies = true,
    .offset_fault_enabled = true,
    .phase_loss_enabled = false,
    .electrical_fault_enabled = true,
    .phase_loss_duration_us = 0.000000000e0f,
    .current_fault_latched = true,
    .bus_fault_latched = true,
    .offset_fault_latched = false,
    .phase_loss_latched = false,
    .electrical_fault_latched = true,
    .speed_observer = {
    .bandwidth_hz = 5.000000000e1f,
    .max_sample_interval_s = 2.500000000e-4f,
    .direction = 1
},
    .speed = {
    .kp = 4.000000000e-1f,
    .ki = 5.000000000e-2f,
    .kd = 0.000000000e0f,
    .current_limit_a = 3.323400000e1f,
    .speed_limit_rad_s = 1.960784314e1f
},
    .speed_output_axis = false,
    .speed_divider = 100,
    .command_timeout_us = 10050
};
