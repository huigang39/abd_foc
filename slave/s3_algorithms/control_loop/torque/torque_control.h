#ifndef TORQUE_CONTROL_H
#define TORQUE_CONTROL_H

#include "torque_controller.h"
#include "torque_filter.h"
#include "torque_dob.h"
#include "harmonic_reducer_torque_harmonic.h"
#include "friction.h"
#include "cogging.h"
#include "torque_zero.h"
#include "torque_residual.h"
#include "torque_thermal_gradient.h"
#include <math.h>
#include <stdint.h>
#include <string.h>

#define TORQUE_LOOP_TRANSITION_S 0.05f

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
    TORQUE_FEEDBACK_THERMAL = 1024u
};

typedef struct {
    bool sensor_enabled, zero_enabled, zero_output_encoder, tracking_filter_configured;
    float sensor_gain, zero_nm, velocity_cutoff_hz, output_velocity_cutoff_hz;
    uint32_t sensor_period_us;
    TorqueControllerConfig controller;
    TorqueFilterConfig filter;
    TorqueDobConfig dob;
    HarmonicReducerTorqueHarmonicConfig harmonic_reducer_torque_harmonic;
    FrictionConfig friction;
    CoggingConfig cogging;
    TorqueZeroConfig zero;
    TorqueResidualConfig residual;
    TorqueThermalGradientConfig thermal_gradient;
} TorqueControlConfig;

typedef struct {
    TorqueControllerState controller;
    TorqueFilterState report_filter;
    TorqueFilterState feedback_notch;
    TorqueFilterState velocity_notch;
    TorqueDobState dob;
    FrictionState friction;
    float cogging_output_a;
    TorqueZeroState zero;
    TorqueZeroMotion zero_motion;
    TorqueResidualState residual;
    float harmonic_nm, thermal_nm, uncompensated_nm;
    TorqueThermalGradientState thermal_gradient;
    float previous_motor, previous_output, motor_velocity, output_velocity;
    float kv_motor_velocity, kv_output_velocity, filtered_relative_velocity;
    float observer_motor_velocity, observer_output_velocity;
    float corrected_nm, filtered_nm, reported_nm, compensation_nm, sample_dt;
    float zero_current_a;
    float reference_velocity_rad_s;
    bool motion_reference_valid;
    float last_effort_nm, last_requested_nm, transition_offset_nm, transition_remaining_s;
    uint32_t sample_us, sequence, zero_prepare_us, zero_invalid_flags, zero_encoder_faults,
        feedback_error, fault_reason;
    bool angles_ready, output_ready, sample_ready, valid, zero_requested;
    bool observer_motor_valid, observer_output_valid;
    bool last_effort_valid, transition_pending;
} TorqueControlState;
struct DriveState;
bool torque_control_validate(const TorqueControlConfig *config);
void torque_control_reset_output(TorqueControlState *state);
void torque_control_sample(struct DriveState *drive, float dt);
bool torque_control_effort(struct DriveState *drive, float effort, float dt, float *current_a);

static inline void torque_control_transition_loop(TorqueControlState *state,
                                                  const TorqueControlConfig *next) {
    if (!state || !next)
        return;
    float preload = 0.0f;
    if (next->controller.enabled && state->last_effort_valid &&
        isfinite(state->last_requested_nm)) {
        preload = state->last_requested_nm;
        if (next->controller.limit_nm > 0.0f) {
            preload = fmaxf(-next->controller.limit_nm, fminf(next->controller.limit_nm, preload));
        }
    }
    state->controller.reference_nm = preload;
    state->controller.filtered_reference_nm = preload;
    state->controller.limited = false;
    if (next->controller.enabled && !state->controller.ready && state->valid &&
        isfinite(state->filtered_nm)) {
        state->controller.measured_nm = state->filtered_nm;
        state->controller.measured_rate_nm_s = 0.0f;
        state->controller.ready = true;
    }
    state->compensation_nm = 0.0f;
    memset(&state->dob, 0, sizeof(state->dob));
    if (state->last_effort_valid && isfinite(state->last_effort_nm)) {
        state->transition_pending = true;
    } else {
        state->transition_pending = false;
        state->transition_offset_nm = 0.0f;
        state->transition_remaining_s = 0.0f;
    }
}

#endif
