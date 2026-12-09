#ifndef ABD_APPLICATION_CALIBRATION_FRICTION_IDENTIFICATION_H
#define ABD_APPLICATION_CALIBRATION_FRICTION_IDENTIFICATION_H

#include <stdbool.h>
#include <stdint.h>

enum { FRICTION_STATIC_TRIALS = 6, FRICTION_SPEED_SAMPLES = 24, FRICTION_FIT_STEPS = 96 };
typedef enum {
    FRICTION_REST, FRICTION_RAMP, FRICTION_SPEED, FRICTION_STOP, FRICTION_FIT
} FrictionIdentificationPhase;

typedef struct {
    float current_a, speed_rad_s, acceleration_rad_s2, travel_limit_rad;
    float speed_kp, speed_ki, residual_nm;
    uint32_t settle_us, sample_us, timeout_us;
} FrictionIdentificationConfig;

typedef struct {
    uint32_t now_us, sequence, position_sample_us;
    double position_rad;
    float speed_rad_s, id_a, iq_a;
    float electromagnetic_nm, load_nm, minimum_nm, maximum_nm;
    bool valid;
} FrictionIdentificationInput;

typedef struct {
    float coulomb_nm, viscous_nm_s, bias_nm, residual_nm;
    float static_positive_nm, static_negative_nm, stribeck_rad_s;
} FrictionIdentificationResult;

typedef struct {
    uint32_t started_us, previous_us, stable_us, sample_started_us, sequence, count;
    uint32_t phase_started_us, moving_us, previous_sample_us, speed_window_us;
    unsigned plateau, trial, fit_index;
    FrictionIdentificationPhase phase;
    double origin_rad, previous_rad, rest_rad, sample_rad, speed_window_rad;
    float reference_rad_s, integral_nm, effort_nm, mean_speed_rad_s;
    float feedback_speed_rad_s, filtered_speed_rad_s, controller_scale, settled_speed_rad_s;
    float controller_scales[6];
    float ramp_nm, measured_nm, static_raw[FRICTION_STATIC_TRIALS], static_mean[2];
    float fit_min_rad_s, fit_max_rad_s, fit_error;
    double speed_mean, torque_mean, speed_square, torque_square;
    float speed[FRICTION_SPEED_SAMPLES], torque[FRICTION_SPEED_SAMPLES];
    FrictionIdentificationResult result;
    uint8_t error;
    bool active, sampling, completed, have_sequence, speed_window_ready;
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

#endif
