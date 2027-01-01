#ifndef MATH_CONSTANTS_H
#define MATH_CONSTANTS_H

#include <math.h>
#include <stdbool.h>

#define MATH_QUARTER_PI 0.78539816339744830962f
#define MATH_HALF_PI 1.57079632679489661923f
#define MATH_PI 3.14159265358979323846f
#define MATH_THREE_PI 9.42477796076937971539f
#define MATH_TAU 6.28318530717958647692f
#define MATH_INV_TAU 0.15915494309189533577f
#define MATH_INV_HALF_PI 0.63661977236758134308f
#define MATH_INV_SQRT3 0.57735026918962576451f
#define MATH_HALF_SQRT3 0.86602540378443864676f
#define MATH_SQRT2 1.41421356237309504880f

#define MATH_PI_F64 3.14159265358979323846
#define MATH_TAU_F64 6.28318530717958647692

static inline float clamp_f32(float value, float minimum, float maximum) {
    return fminf(maximum, fmaxf(minimum, value));
}

static inline bool positive_f32(float value) {
    return isfinite(value) && value > 0.0f;
}

#endif
