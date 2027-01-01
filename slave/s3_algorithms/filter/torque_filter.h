#ifndef TORQUE_FILTER_H
#define TORQUE_FILTER_H

#include <math.h>
#include <stdbool.h>
#include <string.h>

#define TORQUE_FILTER_NOTCHES 8u

typedef struct {
    float cutoff_hz, tracking_q;
    float motor_orders[TORQUE_FILTER_NOTCHES];
} TorqueFilterConfig;

typedef struct {
    float x1, x2, y1, y2;
    bool ready;
} TorqueNotchState;

typedef struct {
    float low_pass;
    float omega_rad_s;
    bool ready;
    TorqueNotchState tracking[TORQUE_FILTER_NOTCHES];
} TorqueFilterState;

static inline bool torque_filter_validate(const TorqueFilterConfig *config) {
    if (!config || !isfinite(config->cutoff_hz) || config->cutoff_hz < 0)
        return false;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        if (!isfinite(config->motor_orders[i]) || config->motor_orders[i] < 0 ||
            (config->motor_orders[i] > 0 &&
             (!isfinite(config->tracking_q) || config->tracking_q < 0.1f)))
            return false;
    return true;
}

static inline void torque_filter_reset(TorqueFilterState *state) {
    memset(state, 0, sizeof *state);
}

bool torque_filter_step(const TorqueFilterConfig *config,
                        TorqueFilterState *state,
                        float value,
                        float motor_velocity_rad_s,
                        float dt,
                        float *output);

#endif
