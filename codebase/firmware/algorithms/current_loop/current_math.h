#ifndef ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_MATH_H
#define ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_MATH_H

#include <math.h>

static inline float current_wrap_angle(float angle) {
    const float pi = 3.14159265358979323846f;
    if (angle >= -pi && angle <= pi)
        return angle;
    if (angle > pi && angle < 3 * pi)
        return angle - 2 * pi;
    if (angle < -pi && angle > -3 * pi)
        return angle + 2 * pi;
    return remainderf(angle, 2 * pi);
}

static inline void current_sincos(float angle, float *sine, float *cosine) {
    const float pi = 3.14159265358979323846f;
    float x = current_wrap_angle(angle);
    float sign = 1;
    if (x > pi * 0.5f) {
        x = pi - x;
        sign = -1;
    } else if (x < -pi * 0.5f) {
        x = -pi - x;
        sign = -1;
    }
    const float squared = x * x;
    *sine =
        x * (1 + squared * (-1.0f / 6 +
                            squared * (1.0f / 120 +
                                       squared * (-1.0f / 5040 + squared * (1.0f / 362880 -
                                                                            squared / 39916800)))));
    *cosine =
        sign *
        (1 + squared *
                 (-0.5f +
                  squared * (1.0f / 24 + squared * (-1.0f / 720 +
                                                    squared * (1.0f / 40320 +
                                                               squared * (-1.0f / 3628800 +
                                                                          squared / 479001600))))));
}

#endif
