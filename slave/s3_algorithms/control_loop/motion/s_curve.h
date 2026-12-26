#ifndef S_CURVE_H
#define S_CURVE_H

#include <stdbool.h>
#include <stdint.h>

enum {
    S_CURVE_PHASES = 1 + 3 + 3 + 1 + 3
};

typedef struct {
    double duration, end_rate;
} CurvePhase;

typedef struct {
    double target, value, rate;
    CurvePhase phases[S_CURVE_PHASES];
    uint8_t index, count;
} SCurve;

float s_curve_ramp(SCurve *curve,
                   float value,
                   float target,
                   float acceleration,
                   float deceleration,
                   double smoothing,
                   float dt);
bool s_curve_position(SCurve *curve,
                      double *position,
                      float *velocity,
                      double goal,
                      float limit,
                      float acceleration,
                      float deceleration,
                      double smoothing,
                      float dt);

#endif
