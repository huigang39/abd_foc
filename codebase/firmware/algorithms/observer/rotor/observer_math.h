#ifndef ABD_ALGORITHMS_OBSERVER_MATH_H
#define ABD_ALGORITHMS_OBSERVER_MATH_H

#include <math.h>
#include <stdbool.h>
#include <stdint.h>

static inline bool observer_qualified(bool qualified,
                                      uint32_t elapsed_us,
                                      uint32_t acquisition_us,
                                      uint32_t *stable_us,
                                      uint32_t *invalid_us) {
    if (qualified) {
        *invalid_us = 0;
        if (*stable_us < acquisition_us)
            *stable_us +=
                elapsed_us < acquisition_us - *stable_us ? elapsed_us : acquisition_us - *stable_us;
    } else {
        if (*invalid_us < 10000u)
            *invalid_us += elapsed_us < 10000u - *invalid_us ? elapsed_us : 10000u - *invalid_us;
        if (*invalid_us >= 10000u)
            *stable_us = 0;
        else if (*stable_us < acquisition_us)
            *stable_us = *stable_us > elapsed_us * 2u ? *stable_us - elapsed_us * 2u : 0u;
    }
    return qualified && *stable_us >= acquisition_us;
}

static inline void observer_sincos(float angle, float *sine, float *cosine) {
    const float pi = 3.14159265358979323846f;
    float x = angle;
    if (x > pi)
        x -= 2 * pi;
    if (x < -pi)
        x += 2 * pi;
    if (x < -pi || x > pi)
        x = remainderf(x, 2 * pi);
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

static inline __attribute__((always_inline)) float observer_atan2(float y, float x) {
    if (!isfinite(x) || !isfinite(y) || (x == 0 && y == 0))
        return atan2f(y, x);
    const float ax = fabsf(x), ay = fabsf(y);
    float ratio = ay > ax ? ax / ay : ay / ax;
    const bool shifted = ratio > 0.414213562373095f;
    if (shifted)
        ratio = (ratio - 1) / (ratio + 1);
    const float squared = ratio * ratio;
    float polynomial = 1.0f / 17;
    polynomial = -1.0f / 15 + squared * polynomial;
    polynomial = 1.0f / 13 + squared * polynomial;
    polynomial = -1.0f / 11 + squared * polynomial;
    polynomial = 1.0f / 9 + squared * polynomial;
    polynomial = -1.0f / 7 + squared * polynomial;
    polynomial = 1.0f / 5 + squared * polynomial;
    polynomial = -1.0f / 3 + squared * polynomial;
    float angle = ratio * (1 + squared * polynomial);
    if (shifted)
        angle += 0.7853981633974483f;
    if (ay > ax)
        angle = 1.5707963267948966f - angle;
    if (x < 0)
        angle = 3.1415926535897932f - angle;
    return copysignf(angle, y);
}

static inline __attribute__((always_inline)) float observer_decay_delta(float step) {
    if (step > 0 || step < -1)
        return expm1f(step);
    const float x = -step;
    const float squared = x * x;
    const float odd = x * (840 + 20 * squared);
    const float even = 1680 + squared * (180 + squared);
    return -2 * odd / (even + odd);
}

static inline __attribute__((always_inline)) float observer_angle_difference(float angle) {
    const float tau = 6.28318530717958647692f;
    if (angle >= -1.5f * tau && angle <= 1.5f * tau) {
        if (angle > tau * 0.5f)
            return angle - tau;
        if (angle < -tau * 0.5f)
            return angle + tau;
        return angle;
    }
    return remainderf(angle, tau);
}

static inline __attribute__((always_inline)) float observer_wrap_angle(float angle) {
    const float tau = 6.28318530717958647692f;
    if (angle >= 0 && angle < tau)
        return angle;
    if (angle >= -tau && angle < 0)
        return angle + tau;
    if (angle >= tau && angle < 2 * tau)
        return angle - tau;
    const float value = remainderf(angle, tau);
    return value < 0 ? value + tau : value;
}

#endif
