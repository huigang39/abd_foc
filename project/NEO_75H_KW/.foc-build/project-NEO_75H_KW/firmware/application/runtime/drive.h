#ifndef DRIVE_H
#define DRIVE_H
#include <stdbool.h>
#include <stdint.h>
#include "features.h"
#include "current.h"
#include "modulation.h"
#include "faults.h"
#include "scheduler.h"
#include "calibration.h"
#include "temperature.h"
#include "feedback.h"
#if ABD_ENABLE_SPEED
#include "observer.h"
#include "speed.h"
#endif

typedef enum { MODE_CURRENT = 0, MODE_SPEED = 1 } Mode;
typedef struct {
    CalibrationConfig calibration;
    TemperatureProtection motor_temperature, inverter_temperature;
    uint32_t control_interval_limit_us, control_budget_us;
    uint32_t fault_enabled_mask;
    uint32_t task_period_us[TASK_COUNT];
    float adc_rail;
    bool calibration_enabled, default_speed_mode;
    CurrentConfig current;
    ModulationConfig modulation;
    float adc_current_scale_a[3];
    float adc_offset_tolerance;
    uint32_t offset_samples;
    uint32_t sample_period_us, current_divider, command_timeout_us;
    float bus_min_v, bus_max_v, pole_pairs, ratio, calibration_current_a;
    bool bus_protection_enabled, phase_current_protection_enabled;
    bool selected_fault_policies, bus_fault_latched, current_fault_latched;
    bool offset_fault_enabled, offset_fault_latched;
    bool phase_loss_enabled, phase_loss_latched, electrical_fault_enabled, electrical_fault_latched;
    uint32_t phase_loss_duration_us;
    AngleSource angle_source;
#if ABD_ENABLE_SPEED
    ObserverConfig speed_observer;
    SpeedConfig speed;
    bool speed_output_axis;
#endif
} DriveConfig;

typedef struct {
    float phase_adc[3], bus_v, motor_angle_rad, output_angle_rad;
    float inverter_temperature_c, motor_temperature_c;
    bool inverter_temperature_valid, motor_temperature_valid;
    bool motor_valid, output_valid, hardware_fault;
    float load_torque_nm;
    bool load_torque_valid;
    uint32_t now_us, source_faults;
    uint32_t motor_encoder_faults, output_encoder_faults;
} DriveFrame;
typedef struct {
    bool valid, enable, reset_fault, calibrate;
    Mode mode;
    float id_a, iq_a, speed_rad_s, forced_angle_rad;
    uint32_t issued_us;
} DriveCommand;
typedef struct {
    float duty[3], id_a, iq_a, speed_rad_s;

    float motor_direction, output_direction;
    uint32_t faults, warnings, calibration_progress;
    bool gate_enabled, offset_ready, alignment_ready, calibrating, output_direction_ready;
} DriveOutput;
typedef struct {
    float bus_min_v, bus_max_v, adc_min, adc_max, phase_peak_a;
    uint32_t events;
    bool sampled;
} DriveMonitor;
typedef struct {
    DriveFrame frame;
    DriveOutput output;
    float phase_a[3], offset[3], angle_rad;
    uint32_t elapsed_us, reset_sequence, parameter_revision;
    bool offset_fault;
} DriveSample;
typedef struct {
    CurrentConfig current;
    ModulationConfig modulation;
    DriveOutput status;
    float id_a, iq_a, angle_rad, electrical_offset_rad, encoder_direction;
    uint32_t reset_sequence, mode_sequence, parameter_revision;
    bool enabled, forced, output_feedback_required;
} DriveSetpoint;
typedef struct {
    CurrentState current;
    DriveConfig config;
    DriveSample sample;
    DriveMonitor monitor;
    double offset_sum[3];
    float offset[3], current_dt_s;
    uint32_t offset_count, previous_us, divider_count, reset_sequence, mode_sequence,
        pending_faults;
    bool have_time, offset_fault;
} DriveRealtime;

typedef struct {
    DriveConfig config;
    DriveRealtime realtime;
    DriveSample sample;
    DriveCommand command;
    float calibration_time_s, calibration_angle_rad, calibration_id_a;
    float calibration_start_motor, calibration_previous_motor, calibration_motion;
    float calibration_previous_output, calibration_output_motion, output_encoder_direction;
    double calibration_sin_sum, calibration_cos_sum;
    float calibration_reference, calibration_reverse_reference;
    uint32_t calibration_cycles, calibration_error;
    float electrical_offset_rad, encoder_direction, held_iq_a;
    uint32_t faults, policy_faults, reset_sequence, mode_sequence;
    uint32_t temperature_active, temperature_warnings;
    bool configured, aligned, calibrating, was_enable, was_calibrate, reset_pending;
    bool phase_loss_active, phase_have_angle;
    float phase_previous_angle, phase_span, phase_direction;
    double phase_square[3], phase_weighted[3], phase_sum[3], phase_weight;
    uint32_t phase_samples, phase_elapsed_us, phase_suspect_us, phase_candidate;
    bool calibration_output_valid, output_direction_ready;
    Mode previous_mode;
    DriveOutput previous_output;
#if ABD_ENABLE_SPEED
    ObserverState observer;
    SpeedState speed;
    bool speed_valid;
#endif
} DriveState;

bool drive_init(DriveState *state, const DriveConfig *config);

bool drive_set_alignment(DriveState *state, float electrical_offset_rad, int direction);
bool drive_restore_alignment(DriveState *state, float offset, float motor_direction,
                             float output_direction, float output_ready);
void drive_timing_fault(DriveState *state, DriveOutput *output);
void drive_current_step(DriveRealtime *state, const DriveFrame *frame,
                        const DriveSetpoint *setpoint);
void drive_current_timing_fault(DriveRealtime *state);
void drive_observe(DriveState *state, const DriveSample *sample);
void drive_command(DriveState *state, const DriveCommand *command);
void drive_diagnostics(DriveState *state, const DriveMonitor *monitor, uint32_t now_us,
                       uint32_t elapsed_us);
void drive_calibration(DriveState *state, uint32_t elapsed_us);
void drive_control(DriveState *state, uint32_t elapsed_us);
void drive_setpoint(DriveState *state, DriveSetpoint *setpoint);
extern const DriveConfig project_config;
#endif
