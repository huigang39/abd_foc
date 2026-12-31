#ifndef DRIVE_H
#define DRIVE_H

#include <stdbool.h>
#include <stdint.h>
#include "current_types.h"
#include "modulation.h"
#include "fault_bits.h"
#include "detection_limits.h"
#include "scheduler.h"
#include "calibration.h"
#include "friction_identification.h"
#include "friction_temperature.h"
#include "harmonic_reducer_torque_ripple_identification.h"
#include "cogging_identification.h"
#include "temperature.h"
#include "current_feedback.h"
#include "actuator.h"
#include "control_mode.h"
#include "motion.h"
#include "torque_control.h"
#include "control.h"
#include "sound.h"
#include "composition/drive_feedback_types.inc"

#if defined(CORE_CM7)
#define COLD_RAM __attribute__((section(".bss.cold_ram")))
#else
#define COLD_RAM
#endif

#define OSCILLATION_MAX_REVERSALS 64u

typedef struct OscillationTracker {
    bool initialized;
    float mean_a;
    int8_t sign;
    uint8_t head, count;
    uint32_t reversal_us[OSCILLATION_MAX_REVERSALS];
} OscillationTracker;

typedef struct DriveConfig {
    SensorlessConfig sensorless;
    CalibrationConfig calibration;
    FrictionIdentificationConfig friction_identification;
    float friction_heat_limit_a, friction_heat_rate;
    bool friction_identification_enabled, friction_configured;
    HarmonicReducerTorqueRippleIdentificationConfig harmonic_reducer_torque_ripple_identification;
    bool harmonic_reducer_torque_ripple_identification_enabled,
        harmonic_reducer_torque_harmonic_configured;
    CoggingIdentificationConfig cogging_identification;
    bool cogging_configured;
    TemperatureProtection motor_temperature, inverter_temperature;
    float motor_temperature_cutoff_hz, inverter_temperature_cutoff_hz;
    uint32_t control_interval_limit_us, control_budget_us, foc_budget_us, foc_max_overruns;
    uint32_t fault_enabled_mask, fault_warning_mask, fault_brake_mask;
    uint32_t fault_restart_mask, fault_latched_mask;
    uint8_t fault_word_bits[FAULT_CANONICAL_COUNT];
    uint8_t calibration_fault_policy[CAL_REASON_COUNT + 1u];
    uint32_t task_period_us[TASK_COUNT];
    uint8_t task_priority[TASK_COUNT];
    float adc_rail;
    bool calibration_enabled, default_velocity_mode;
    bool output_zero_enabled;
    bool position_output_axis;
    float position_offset_rad;
    bool encoder_calibration_enabled;
    RotorObserverSource encoder_calibration_observer;
    float encoder_calibration_current_a, encoder_calibration_velocity_rad_s;
    bool default_pd_mode, pd_enabled;
    uint32_t state_machine;
    uint32_t supported_modes;
    int32_t default_mode;
    ProfileConfig profile;
    PositionConfig position;
    OpenLoopConfig open_loop;
    TorqueCalibration torque_calibration;
    StallCurve stall_curve;
    TorqueControlConfig torque;
    ControlDividers loop_dividers;
    float pd_kp, pd_kd;
    CurrentControllerConfig current;
    float actuator_peak_current_a, board_peak_current_a, board_rated_current_a;
    float board_shunt_ohm, board_amp_gain, phase_scale_a, board_bus_scale;
    float board_bus_nominal_v, board_terminal_scale;
    uint32_t board_hardware_profile;
    uint32_t board_pwm_hz, board_deadtime_ns, board_adc_bits, board_adc_trigger_divider;
    uint32_t board_pwm_timer, board_pwm_pins[6];
    bool board_gain_fixed;
    uint32_t board_adc_pins[6], board_terminal_adc_pins[3];
    bool gate_driver_configurable;
    uint32_t gate_driver_model, gate_driver_enable_pin, gate_driver_enable_level;
    uint32_t gate_driver_spi_instance;
    uint32_t gate_driver_spi_sck, gate_driver_spi_nss, gate_driver_spi_mosi, gate_driver_spi_miso;
    uint32_t gate_driver_source_high_ma, gate_driver_sink_high_ma;
    uint32_t gate_driver_source_low_ma, gate_driver_sink_low_ma;
    uint32_t gate_driver_deadtime_ns, gate_driver_vds_mv, gate_driver_deglitch_us;
    uint32_t encoder_uart_instance, encoder_uart_tx, encoder_uart_rx, encoder_uart_de;
    uint32_t torque_uart_instance, torque_uart_tx, torque_uart_rx, torque_uart_de;
    uint32_t board_ntc_model, motor_fresh_timeout_us, output_fresh_timeout_us;
    float motor_ntc_divider_ohm;
    uint32_t checksum_failure_us, torque_fresh_us, torque_checksum_us;
    float actuator_rated_current_a, motor_inertia_kg_m2, motor_rated_velocity_rpm,
        motor_max_velocity_rpm;
    float rated_output_torque_nm, max_output_torque_nm;
    uint32_t motor_ntc_model, encoder_model, encoder_baud, torque_sensor_model, torque_sensor_baud;
    uint32_t encoder_motor_bits, encoder_output_bits;
    FluxObserverConfig flux_observer;
    bool flux_observer_enabled;
    SlidingModeObserverConfig sliding_mode_observer;
    bool sliding_mode_observer_enabled;
    ModulationConfig modulation;
    float adc_current_scale_a[3];
    float adc_offset_tolerance;
    uint32_t offset_samples;
    bool offset_on_enable;
    bool offset_pwm_enabled;
    float offset_pwm_duty;
    uint32_t sample_period_us, current_divider, command_timeout_us;
    float bus_min_v, bus_max_v, pole_pairs, ratio, calibration_current_a;
    float deadtime_fraction, terminal_rc_s;
    float foc_margin_percent;
    bool profiling_enabled, event_log_enabled;
    bool canfd_enabled;
    uint32_t canfd_node_id, canfd_nominal_bps, canfd_data_bps;
    DetectionLimits detection_limits;
    bool bus_protection_enabled, phase_current_protection_enabled;
    bool selected_fault_policies, current_fault_latched;
    bool offset_fault_enabled, offset_fault_latched;
    bool phase_loss_enabled, phase_loss_latched, electrical_fault_enabled, electrical_fault_latched;
    uint32_t phase_loss_duration_us;
    bool overvelocity_enabled, overvelocity_latched;
    float overvelocity_limit_rad_s;
    uint32_t overvelocity_duration_us;
    bool oscillation_enabled, oscillation_latched;
    float oscillation_amplitude_a;
    uint32_t oscillation_cycles, oscillation_window_us;
    bool stall_enabled, stall_latched;
    AngleSource angle_source;
#include "composition/drive_feedback_configuration.inc"
} DriveConfig;

typedef struct DriveCommand {
    SoundReference sound;
    bool valid, enable, reset_fault, calibrate, zero_torque, zero_position, cancel_zero;
    bool calibration_hold, calibration_commit, calibration_discard;
    bool sensorless;
    uint8_t calibration_kind, friction_points;
    ControlMode mode;
    float id_a, iq_a, velocity_rad_s, forced_angle_rad;
    float position_rad, effort, pd_kp, pd_kd;
    bool pd_override;
    uint16_t controlword;
    uint32_t setpoint_sequence;
    uint32_t issued_us;
} DriveCommand;

typedef struct DriveState {
    SoundFrame sound;
    SoundSynthesis sound_synthesis;
    StartupSoundState startup_sound;
    uint32_t sound_pcm_addr;
    bool sound_pcm_active;
    float sound_angle_rad;
    uint32_t sound_hfi_wait_us;
    bool sound_angle_locked;
    DriveConfig config;
    DriveSample sample;
    DriveCommand command;
    FrictionIdentificationState friction_identification;
    FrictionTable friction_table;
    FrictionThermal thermal;
    HarmonicReducerTorqueRippleIdentificationState harmonic_reducer_torque_ripple_identification;
    CoggingIdentificationState cogging_identification;
    double friction_sensorless_anchor_rad;
    uint32_t friction_sensorless_settle_us;
    float calibration_cogging_ff_a;
    bool friction_waiting_sensorless, cogging_captured_this_run;
    float calibration_time_s, calibration_time_comp_s, calibration_angle_rad, calibration_id_a;
    float calibration_start_angle_rad, calibration_previous_motor, calibration_motion;
    float calibration_previous_output, calibration_output_motion, output_encoder_direction;
    double calibration_sin_sum, calibration_cos_sum;
    float calibration_reference, calibration_reverse_reference;
    uint32_t calibration_cycles, calibration_error, calibration_feedback_wait_us;
    uint8_t calibration_kind;
    bool encoder_calibration_requested;
    bool encoder_calibration_ready, observer_handoff_started;
    float calibration_observer_blend, calibration_iq_a;
    uint32_t calibration_observer_elapsed_us, encoder_release_us;
    float encoder_release_iq_a;
    uint32_t encoder_calibration_progress;
    float electrical_offset_rad, encoder_direction;
    uint32_t faults, policy_faults, ignored_faults, reset_sequence, mode_sequence;
    uint32_t reason_fault_words[FAULT_WORD_COUNT], reason_warning_words[FAULT_WORD_COUNT];
    uint32_t reason_brake_words[FAULT_WORD_COUNT], reason_restart_words[FAULT_WORD_COUNT];
    uint32_t reason_warning_restart_words[FAULT_WORD_COUNT];
    uint8_t sensorless_fault_reason;
    uint32_t temperature_active, temperature_warnings;
    bool configured, aligned, calibrating, was_enable, was_calibrate, reset_pending;
    bool sensorless_active;
    uint32_t sensorless_stage;
    double sensorless_position_offset;
    bool phase_loss_active, phase_have_angle;
    float phase_previous_angle, phase_span, phase_direction;
    float phase_square[3], phase_weighted[3], phase_sum[3], phase_weight;
    uint32_t phase_samples, phase_elapsed_us, phase_suspect_us, phase_candidate;
    bool overvelocity_active, overvelocity_have_angle;
    float overvelocity_prev_angle, overvelocity_filtered_rad_s;
    uint32_t overvelocity_elapsed_us;
    bool oscillation_active;
    OscillationTracker oscillation_cmd, oscillation_meas;
    bool stall_active;
    float stall_accumulator, stall_accumulator_comp;
    bool calibration_output_valid, output_direction_ready;
    CalibrationAlignmentBackup calibration_backup;
    ControlMode previous_mode;
    DriveOutput previous_output;
    MotionState motion;
    TorqueControlState torque;
    ControlTiming control_timing;
    DriveCommand motion_request;
    bool motion_requested;
    bool position_zero_requested, position_origin_ready;
    uint32_t position_zero_wait_us;
    double position_rad, position_turn_offset_rad;
    float held_iq_a, forced_velocity_rad_s;
    uint32_t control_mode_sequence;
#include "composition/drive_feedback_state.inc"
} DriveState;

static inline void drive_kahan_add(float *sum, float *comp, float delta) {
    const float y = delta - *comp;
    const volatile float t = *sum + y;
    const float next = t;
    const volatile float diff = next - *sum;
    *comp = diff - y;
    *sum = next;
}

static inline bool drive_requests_brake(const DriveState *state, uint32_t core_faults) {
    const uint32_t core = core_faults & FAULT_CORE_MASK;
    const bool any_reason = fault_words_any(state->reason_fault_words);
    if (!core && !any_reason)
        return false;
    if (core && !fault_requests_brake(core, state->config.fault_brake_mask))
        return false;
    return !any_reason || fault_words_subset(state->reason_fault_words, state->reason_brake_words);
}

bool drive_init(DriveState *state, const DriveConfig *config);
extern const DriveConfig project_config;

#endif
