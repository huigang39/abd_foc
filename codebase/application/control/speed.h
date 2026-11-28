#ifndef SPEED_H
#define SPEED_H

#include <stdbool.h>

typedef struct {
    float kp;
    float ki;
    float kd;
    float current_limit_a;
    float speed_limit_rad_s;
} SpeedConfig;

typedef struct {
    float integral_a;
    float previous_measurement_rad_s;
    bool initialized;
    bool measurement_ready;
    float previous_kp, previous_kd;
    bool have_gains;
} SpeedState;

bool speed_init(const SpeedConfig *config, SpeedState *state);

void speed_reset(SpeedState *state);

bool speed_step(const SpeedConfig *config, SpeedState *state,
    float reference_rad_s, float measured_rad_s, float dt_s, bool valid, float *iq_a);

#endif
