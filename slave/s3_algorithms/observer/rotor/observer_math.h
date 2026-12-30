#ifndef OBSERVER_MATH_H
#define OBSERVER_MATH_H

#include "angle_math.h"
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
    return (qualified && *stable_us >= acquisition_us) ||
           (acquisition_us > 0u && *stable_us >= acquisition_us && *invalid_us < 2000u);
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
        angle += MATH_QUARTER_PI;
    if (ay > ax)
        angle = MATH_HALF_PI - angle;
    if (x < 0)
        angle = MATH_PI - angle;
    return copysignf(angle, y);
}

static inline __attribute__((always_inline)) float observer_asin(float x) {
    const float ax = fabsf(x);
    if (ax >= 1.0f)
        return copysignf(MATH_HALF_PI, x);
    const bool high = ax > 0.5f;
    const float u = high ? sqrtf(0.5f * (1.0f - ax)) : ax;
    const float u2 = u * u;
    const float poly =
        u * (1.0f + u2 * (0.16666667f + u2 * (0.075f + u2 * (0.044642857f + u2 * 0.030381944f))));
    const float res = high ? (MATH_HALF_PI - 2.0f * poly) : poly;
    return copysignf(res, x);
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

static inline __attribute__((always_inline)) float observer_wrap_angle(float angle) {
    if (angle >= 0 && angle < MATH_TAU)
        return angle;
    if (angle >= -MATH_TAU && angle < 0)
        return angle + MATH_TAU;
    if (angle >= MATH_TAU && angle < 2 * MATH_TAU)
        return angle - MATH_TAU;
    const float value = remainderf(angle, MATH_TAU);
    return value < 0 ? value + MATH_TAU : value;
}

#endif
