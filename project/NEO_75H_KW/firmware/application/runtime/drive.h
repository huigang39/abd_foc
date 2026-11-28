#ifndef DRIVE_H
#define DRIVE_H
#include <stdbool.h>
#include <stdint.h>
#include "features.h"
#include "current.h"
#include "modulation.h"
#include "faults.h"
#if ABD_ENABLE_SPEED
#include "observer.h"
#include "speed.h"
#endif

typedef enum { ANGLE_FORCED = 0, ANGLE_ENCODER = 1 } AngleSource;
typedef enum { MODE_CURRENT = 0, MODE_SPEED = 1 } Mode;
typedef struct {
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
    uint32_t speed_divider;
#endif
} DriveConfig;

typedef struct {
    float phase_adc[3], bus_v, motor_angle_rad, output_angle_rad;
    float inverter_temperature_c, motor_temperature_c;
    bool inverter_temperature_valid, motor_temperature_valid;
    bool motor_valid, output_valid, hardware_fault;
    float load_torque_nm;
    bool load_torque_valid;
    uint32_t now_us;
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
    uint32_t faults, calibration_progress;
    bool gate_enabled, offset_ready, alignment_ready, calibrating, output_direction_ready;
} DriveOutput;
typedef struct {
    DriveConfig config;
    CurrentState current;
    double offset_sum[3];
    float offset[3], current_dt_s, calibration_time_s, calibration_angle_rad;
    float calibration_start_motor, calibration_previous_motor, calibration_motion;
    float calibration_previous_output, calibration_output_motion, output_encoder_direction;
    double calibration_sin_sum, calibration_cos_sum;
    float calibration_reference;
    uint32_t calibration_cycles, calibration_error;
    float electrical_offset_rad, encoder_direction, held_iq_a;
    uint32_t offset_count, previous_us, divider_count, faults, policy_faults;
    bool configured, have_time, aligned, calibrating, was_enable, was_calibrate;
    bool offset_fault_active;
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
    uint32_t speed_count;
    float speed_dt_s;
#endif
} DriveState;

bool drive_init(DriveState *state, const DriveConfig *config);

bool drive_set_alignment(DriveState *state, float electrical_offset_rad, int direction);
void drive_step(DriveState *state, const DriveFrame *frame, const DriveCommand *command, DriveOutput *output);
extern const DriveConfig project_config;
#endif
