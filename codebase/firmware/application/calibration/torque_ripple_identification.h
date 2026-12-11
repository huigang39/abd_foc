#ifndef ABD_APPLICATION_CALIBRATION_TORQUE_RIPPLE_IDENTIFICATION_H
#define ABD_APPLICATION_CALIBRATION_TORQUE_RIPPLE_IDENTIFICATION_H

#include <stdbool.h>
#include <stdint.h>
#include "torque_harmonic.h"

#define TORQUE_RIPPLE_BINS 360u

typedef struct {
    float current_a, speed_rad_s, acceleration_rad_s2, speed_kp, speed_ki;
    float ratio, residual_nm;
    uint32_t settle_us, timeout_us;
} TorqueRippleIdentificationConfig;

typedef struct {
    uint32_t now_us, sequence;
    double position_rad;
    float phase_rad, raw_nm, speed_rad_s, minimum_nm, maximum_nm;
    bool valid;
} TorqueRippleIdentificationInput;

typedef struct {
    double sum[2][TORQUE_RIPPLE_BINS];
    uint32_t count[2][TORQUE_RIPPLE_BINS];
    double sampled_travel_rad, previous_position_rad, mean_position_rad, integral;
    double dc_nm, square_nm, model_square_nm;
    TorqueHarmonicConfig result;
    float reference_rad_s, mean_speed_rad_s, effort_nm, zero_nm, residual_nm;
    uint32_t started_us, previous_us, mean_started_us, stable_us, sequence, stage, cursor, error;
    bool active, completed, sampling;
} TorqueRippleIdentificationState;

bool torque_ripple_identification_validate(const TorqueRippleIdentificationConfig *config);
bool torque_ripple_identification_begin(const TorqueRippleIdentificationConfig *config,
                                        TorqueRippleIdentificationState *state,
                                        const TorqueRippleIdentificationInput *input);
void torque_ripple_identification_cancel(TorqueRippleIdentificationState *state);
bool torque_ripple_identification_step(const TorqueRippleIdentificationConfig *config,
                                       TorqueRippleIdentificationState *state,
                                       const TorqueRippleIdentificationInput *input);
uint32_t torque_ripple_identification_progress(const TorqueRippleIdentificationState *state);

#endif
