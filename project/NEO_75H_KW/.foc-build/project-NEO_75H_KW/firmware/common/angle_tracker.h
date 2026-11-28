#ifndef ANGLE_TRACKER_H
#define ANGLE_TRACKER_H

#include <stdbool.h>

typedef struct {
    float theta, omega, prev_theta;
    float lpf_alpha, lpf_beta;
    bool ready;
} AngleTrackerState;

bool angle_tracker_init(AngleTrackerState *state, float speed_filter_hz, float fs);
void angle_tracker_reset(AngleTrackerState *state);
void angle_tracker_step(AngleTrackerState *state, float theta_raw, float dt_s);
#endif
