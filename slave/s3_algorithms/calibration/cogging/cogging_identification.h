#ifndef COGGING_IDENTIFICATION_H
#define COGGING_IDENTIFICATION_H

#include <stdbool.h>
#include <stdint.h>
#include "cogging.h"
#include "s_curve.h"

typedef struct {
    float sum_a[COGGING_MAP_SIZE];
    uint16_t count[COGGING_MAP_SIZE];
} CoggingPass;

typedef struct {
    float current_a, velocity_rad_s, acceleration_rad_s2, velocity_kp, velocity_ki;
    float ratio, residual_a;
    uint32_t settle_us, timeout_us;
} CoggingIdentificationConfig;

typedef struct {
    uint32_t now_us, sequence;
    double position_rad;
    float phase_rad, iq_a, velocity_rad_s, limit_a;
    uint8_t domain;
    bool valid;
} CoggingIdentificationInput;

typedef struct {
    SCurve trajectory;
    CoggingPass pass[2];
    double sampled_travel_rad, target_travel_rad;
    double previous_position_rad, mean_position_rad, integral_a;
    CoggingConfig result;
    float release_a, previous_phase_rad, previous_iq_a;
    float reference_rad_s, mean_velocity_rad_s, guard_velocity_rad_s, effort_a, bias_a, residual_a;
    uint32_t started_us, previous_us, mean_started_us, stable_us, overvelocity_us, sequence, stage,
        error;
    uint8_t domain;
    bool active, completed, prepared, sampling;
} CoggingIdentificationState;

bool cogging_identification_validate(const CoggingIdentificationConfig *config);
bool cogging_identification_begin(const CoggingIdentificationConfig *config,
                                  CoggingIdentificationState *state,
                                  uint8_t domain,
                                  uint32_t sweep_cycles,
                                  uint32_t now_us);
void cogging_identification_cancel(CoggingIdentificationState *state);
bool cogging_identification_step(const CoggingIdentificationConfig *config,
                                 CoggingIdentificationState *state,
                                 const CoggingIdentificationInput *input);
uint32_t cogging_identification_progress(const CoggingIdentificationState *state);

#endif
