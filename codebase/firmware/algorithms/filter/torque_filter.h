#ifndef ABD_ALGORITHMS_FILTER_TORQUE_FILTER_H
#define ABD_ALGORITHMS_FILTER_TORQUE_FILTER_H

#include <stdbool.h>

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
    bool ready;
    TorqueNotchState tracking[TORQUE_FILTER_NOTCHES];
} TorqueFilterState;

bool torque_filter_validate(const TorqueFilterConfig *config);
void torque_filter_reset(TorqueFilterState *state);

bool torque_filter_step(const TorqueFilterConfig *config,
                        TorqueFilterState *state,
                        float value,
                        float motor_speed_rad_s,
                        float dt,
                        float *output);

#endif
