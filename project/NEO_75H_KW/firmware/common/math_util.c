#include "math_util.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

#define MATH_UTIL_PI 3.14159265358979323846f
#define MATH_UTIL_TAU 6.28318530717958647692f

bool finite_positive(float value) {
    return isfinite(value) && value > 0.0f;
}

float clampf(float value, float limit) {
    return value > limit ? limit : value < -limit ? -limit : value;
}

float wrap_pi(float angle) {
    const float wrapped = fabsf(angle) > MATH_UTIL_TAU ? fmodf(angle, MATH_UTIL_TAU) : angle;
    if (wrapped > MATH_UTIL_PI) return wrapped - MATH_UTIL_TAU;
    if (wrapped < -MATH_UTIL_PI) return wrapped + MATH_UTIL_TAU;
    return wrapped;
}

float wrap_tau(float angle) {
    const float wrapped = fabsf(angle) > MATH_UTIL_TAU ? fmodf(angle, MATH_UTIL_TAU) : angle;
    return wrapped < 0.0f ? wrapped + MATH_UTIL_TAU : wrapped;
}

void lpf_coeffs(float cutoff_hz, float fs, float *alpha, float *beta) {
    if (alpha == NULL || beta == NULL) return;
    if (isfinite(cutoff_hz) && cutoff_hz > 0.0f && isfinite(fs) && fs > 0.0f) {
        const float wc = MATH_UTIL_TAU * cutoff_hz;
        *alpha = wc / (wc + fs);
        *beta = 1.0f - *alpha;
        return;
    }
    *alpha = 1.0f;
    *beta = 0.0f;
}

bool f32_le(const uint8_t *data, float *value) {
    _Static_assert(sizeof(float) == sizeof(uint32_t), "32-bit float required");
    const uint32_t bits = (uint32_t)data[0] | ((uint32_t)data[1] << 8) |
        ((uint32_t)data[2] << 16) | ((uint32_t)data[3] << 24);
    memcpy(value, &bits, sizeof(bits));
    return isfinite(*value);
}
