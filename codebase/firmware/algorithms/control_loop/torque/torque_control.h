#ifndef ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_CONTROL_H
#define ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_CONTROL_H

#include "torque_controller.h"
#include "torque_filter.h"
#include "report_harmonics.h"
#include "torque_dob.h"
#include "torque_harmonic.h"
#include "friction.h"
#include "torque_zero.h"
#include "torque_residual.h"
#include "vibration_damping.h"
#include <stdint.h>

enum {
    TORQUE_FEEDBACK_MISSING = 1u,
    TORQUE_FEEDBACK_NUMBER = 2u,
    TORQUE_FEEDBACK_TIME = 4u,
    TORQUE_FEEDBACK_MOTOR = 8u,
    TORQUE_FEEDBACK_OUTPUT = 16u,
    TORQUE_FEEDBACK_HARMONIC = 32u,
    TORQUE_FEEDBACK_FILTER = 64u,
    TORQUE_FEEDBACK_CONTROLLER = 128u,
    TORQUE_FEEDBACK_CONVERSION = 256u,
    TORQUE_FEEDBACK_DOB = 512u,
    TORQUE_FEEDBACK_VIBRATION = 1024u
};

typedef struct {
    bool sensor_enabled, zero_enabled, zero_output_encoder, tracking_filter_configured;
    float sensor_gain, zero_nm, velocity_cutoff_hz, output_velocity_cutoff_hz;
    uint32_t sensor_period_us;
    TorqueControllerConfig controller;
    TorqueFilterConfig filter;
    TorqueDobConfig dob;
    TorqueHarmonicConfig harmonic;
    FrictionConfig friction;
    TorqueZeroConfig zero;
    TorqueResidualConfig residual;
    VibrationDampingConfig vibration_damping;
} TorqueControlConfig;
typedef struct {
    TorqueControllerState controller;
    TorqueFilterState filter;
    TorqueFilterState report_filter;
    TorqueDobState dob;
    FrictionState friction;
    TorqueZeroState zero;
    TorqueZeroMotion zero_motion;
    TorqueResidualState residual;
    float harmonic_nm, uncompensated_nm;
    VibrationDampingState vibration_damping;
    float previous_motor, previous_output, motor_speed, output_speed;
    float pll_speed_rad_s;
    float corrected_nm, filtered_nm, reported_nm, compensation_nm, damping_nm, sample_dt;
    ReportHarmonics report_harmonics;
    float zero_current_a;
    float reference_speed_rad_s;
    bool motion_reference_valid;
    uint32_t sample_us, sequence, zero_prepare_us, zero_invalid_flags, zero_encoder_faults, feedback_error, fault_reason;
    bool angles_ready, output_ready, sample_ready, valid, zero_requested, pll_speed_ready;
} TorqueControlState;
struct DriveState;
bool torque_control_validate(const TorqueControlConfig *config);
void torque_control_reset_output(TorqueControlState *state);
void torque_control_sample(struct DriveState *drive, float dt);
bool torque_control_effort(struct DriveState *drive, float effort, float dt, float *current_a);

#endif
