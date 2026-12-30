#ifndef HARMONIC_REDUCER_TORQUE_RIPPLE_IDENTIFICATION_H
#define HARMONIC_REDUCER_TORQUE_RIPPLE_IDENTIFICATION_H

#include "harmonic_reducer_torque_harmonic_fit.h"
#include "s_curve.h"
#include <stdbool.h>
#include <stdint.h>

#define HARMONIC_REDUCER_TORQUE_RIPPLE_BINS 360u

typedef struct {
    HarmonicReducerTorqueHarmonicFit fit;
    uint32_t count[HARMONIC_REDUCER_TORQUE_RIPPLE_BINS];
    uint32_t output_sectors[2];
} HarmonicReducerTorqueRipplePass;

typedef struct {
    float current_a, velocity_rad_s, acceleration_rad_s2, velocity_kp, velocity_ki;
    float ratio, residual_nm;
    uint32_t settle_us, timeout_us;
} HarmonicReducerTorqueRippleIdentificationConfig;

typedef struct {
    uint32_t now_us, sequence;
    double position_rad;
    float phase_rad, raw_nm, velocity_rad_s, minimum_nm, maximum_nm;
    bool valid, output_valid;
    float output_phase_rad;
} HarmonicReducerTorqueRippleIdentificationInput;

typedef struct {
    SCurve trajectory;
    HarmonicReducerTorqueRipplePass pass[2];
    double sampled_travel_rad, previous_position_rad, mean_position_rad, integral;
    HarmonicReducerTorqueHarmonicConfig result;
    float release_nm;
    float reference_rad_s, mean_velocity_rad_s, effort_nm, zero_nm, residual_nm;
    uint32_t started_us, previous_us, mean_started_us, stable_us, sequence, stage, cursor, error;
    bool active, completed, sampling, use_output;
} HarmonicReducerTorqueRippleIdentificationState;

bool harmonic_reducer_torque_ripple_identification_validate(
    const HarmonicReducerTorqueRippleIdentificationConfig *config);
bool harmonic_reducer_torque_ripple_identification_begin(
    const HarmonicReducerTorqueRippleIdentificationConfig *config,
    HarmonicReducerTorqueRippleIdentificationState *state,
    const HarmonicReducerTorqueRippleIdentificationInput *input);
void harmonic_reducer_torque_ripple_identification_cancel(
    HarmonicReducerTorqueRippleIdentificationState *state);
bool harmonic_reducer_torque_ripple_identification_step(
    const HarmonicReducerTorqueRippleIdentificationConfig *config,
    HarmonicReducerTorqueRippleIdentificationState *state,
    const HarmonicReducerTorqueRippleIdentificationInput *input);
uint32_t harmonic_reducer_torque_ripple_identification_progress(
    const HarmonicReducerTorqueRippleIdentificationState *state);

#endif
