#ifndef FRICTION_IDENTIFICATION_H
#define FRICTION_IDENTIFICATION_H

#include <stdbool.h>
#include <stdint.h>
#include "s_curve.h"

enum {
    FRICTION_PRELOAD_TRIALS = 2,
    FRICTION_STATIC_TRIALS = 6,
    FRICTION_LEVELS = 9,
    FRICTION_VELOCITY_SAMPLES = 4 * FRICTION_LEVELS,
    FRICTION_FIT_STEPS = 96,
    FRICTION_TRANSIENT_SAMPLES = 32,
    FRICTION_DYNAMIC_STEPS = 41
};

typedef enum {
    FRICTION_REST,
    FRICTION_RAMP,
    FRICTION_VELOCITY,
    FRICTION_STOP,
    FRICTION_FIT
} FrictionIdentificationPhase;

typedef enum {
    FRICTION_MODEL_COULOMB_VISCOUS = 0,
    FRICTION_MODEL_STRIBECK = 1,
    FRICTION_MODEL_LUGRE = 2
} FrictionModel;

typedef struct {
    float current_a, velocity_rad_s, acceleration_rad_s2;
    float velocity_kp, velocity_ki, residual_a;
    uint32_t settle_us, sample_us, timeout_us;
    uint32_t model;
} FrictionIdentificationConfig;

typedef struct {
    uint32_t now_us, sequence, position_sample_us;
    double position_rad;
    float velocity_rad_s, id_a, iq_a, limit_a;
    bool valid;
} FrictionIdentificationInput;

typedef struct {
    float coulomb_a, viscous_a_s, bias_a, residual_a;
    float static_positive_a, static_negative_a, stribeck_rad_s;
    float sigma0_a_rad, sigma1_a_s_rad, dynamic_residual_a;
} FrictionIdentificationResult;

typedef struct {
    float dt, velocity, current;
} FrictionInterval;

typedef struct {
    FrictionInterval samples[FRICTION_TRANSIENT_SAMPLES];
    unsigned next, count;
} FrictionTransient;

typedef struct {
    double zz, za, aa, zy, ay, yy;
    unsigned count, directions;
    float best, first, sigma0, sigma1;
} FrictionDynamicFit;

typedef struct {
    uint32_t started_us, previous_us, stable_us, sample_started_us, sequence, count;
    uint32_t phase_started_us, moving_us, previous_sample_us, velocity_window_us, overcurrent_us;
    unsigned plateau, sample_count, trial, fit_index;
    SCurve trajectory;
    FrictionIdentificationPhase phase;
    double previous_rad, rest_rad, sample_rad, velocity_window_rad;
    float reference_rad_s, integral_a, effort_a, mean_velocity_rad_s;
    float feedback_velocity_rad_s, filtered_velocity_rad_s, controller_scale,
        settled_velocity_rad_s;
    float stop_current_a;
    float ramp_a, measured_a, static_raw[FRICTION_STATIC_TRIALS], static_mean[2];
    float release_travel_rad, recoil_rad;
    float fit_min_rad_s, fit_max_rad_s, fit_error;
    double velocity_mean, current_mean, velocity_square, current_square;
    float velocity[FRICTION_VELOCITY_SAMPLES], current[FRICTION_VELOCITY_SAMPLES];
    FrictionTransient transient[FRICTION_STATIC_TRIALS];
    double interval_rad;
    float current_integral;
    uint32_t interval_us;
    FrictionDynamicFit dynamic;
    FrictionIdentificationResult result;
    uint8_t error, model;
    bool active, sampling, completed, have_sequence, velocity_window_ready, conditioned;
} FrictionIdentificationState;

bool friction_identification_validate(const FrictionIdentificationConfig *config);
bool friction_identification_begin(const FrictionIdentificationConfig *config,
                                   FrictionIdentificationState *state,
                                   const FrictionIdentificationInput *input);
void friction_identification_cancel(FrictionIdentificationState *state);
bool friction_identification_step(const FrictionIdentificationConfig *config,
                                  FrictionIdentificationState *state,
                                  const FrictionIdentificationInput *input);
uint32_t friction_identification_progress(const FrictionIdentificationState *state);
bool friction_dynamic_fit_step(FrictionIdentificationState *state, float residual_limit_a);

#endif
