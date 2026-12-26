#ifndef ANGLE_MATH_H
#define ANGLE_MATH_H

#include <math.h>
#include <stdint.h>

#if defined(CORE_CM7) && !defined(COLD_ITCM_UNIT)
#define FAST_FUNC __attribute__((section(".ramfunc")))
#define COLD_FUNC __attribute__((section(".cold_algo"), noinline))
#elif defined(CORE_CM7)
#define FAST_FUNC
#define COLD_FUNC __attribute__((section(".cold_algo"), noinline))
#elif defined(__HPM5E3Y__) && !defined(COLD_ITCM_UNIT)
#define FAST_FUNC __attribute__((section(".fast")))
#define COLD_FUNC
#elif defined(__ARM_ARCH_8M_MAIN__) && !defined(__APPLE__) && !defined(__linux__) &&               \
    !defined(_WIN32)
#define FAST_FUNC __attribute__((section(".cy_ramfunc")))
#define COLD_FUNC
#else
#define FAST_FUNC
#define COLD_FUNC
#endif

#if defined(__GNUC__) || defined(__clang__)
#define ALWAYS_INLINE static inline __attribute__((always_inline))
#define NOINLINE __attribute__((noinline))
#else
#define ALWAYS_INLINE static inline
#define NOINLINE
#endif

ALWAYS_INLINE float angle_vector_norm(float x, float y) {
    const float largest = fmaxf(fabsf(x), fabsf(y));
    if (largest == 0.0f)
        return 0.0f;
    if (largest >= 0x1p-50f && largest <= 0x1p50f)
        return sqrtf(x * x + y * y);
    return hypotf(x, y);
}

ALWAYS_INLINE float angle_wrap_signed(float angle) {
    const float pi = 3.14159265358979323846f;
    const float tau = 6.28318530717958647692f;
    if (fabsf(angle) <= pi)
        return angle;
    if (fabsf(angle) < 9.42477796076937971539f) {
        const float delta = angle - copysignf(tau, angle);
        return delta == 0.0f ? copysignf(0.0f, angle) : delta;
    }
    return remainderf(angle, tau);
}

NOINLINE COLD_FUNC static float angle_reduce_large(float a) {
    while (fabsf(a) >= 4096.0f) {
        float scale = 1.0f;
        const float mag = fabsf(a);
        while (scale < 0x1p112f && mag >= 4096.0f * scale)
            scale *= 256.0f;
        const int32_t turns = (int32_t)(a / (6.28318530717958647692f * scale));
        if (turns == 0)
            break;
        const float tf = (float)turns;
        const float tau_hi = 6.28125f * scale;
        const float tau_md = 1.93500518798828125e-3f * scale;
        const float tau_lo = 3.019915979507459e-7f * scale;
        a = ((a - tf * tau_hi) - tf * tau_md) - tf * tau_lo;
    }
    return a;
}

ALWAYS_INLINE void angle_sincos(float angle, float *sine, float *cosine) {
    static const float inv_half_pi = 0.63661977236758134308f;
    static const float hp1 = 1.5703125f;
    static const float hp2 = 4.837512969970703e-4f;
    static const float hp3 = 7.549789948768648e-8f;
    static const float s3 = -1.0f / 6.0f;
    static const float s5 = 1.0f / 120.0f;
    static const float s7 = -1.0f / 5040.0f;
    static const float s9 = 1.0f / 362880.0f;
    static const float c4 = 1.0f / 24.0f;
    static const float c6 = -1.0f / 720.0f;
    static const float c8 = 1.0f / 40320.0f;
    float a = angle;
    if (!(fabsf(a) < 4096.0f)) {
        if (!isfinite(a)) {
            *sine = NAN;
            *cosine = NAN;
            return;
        }
        a = angle_reduce_large(a);
    }
    const float scaled = a * inv_half_pi;
    const int32_t k = (int32_t)(scaled + (scaled >= 0.0f ? 0.5f : -0.5f));
    const float kf = (float)k;
    const float r = ((a - kf * hp1) - kf * hp2) - kf * hp3;
    const float r2 = r * r;
    const float s = r * (1.0f + r2 * (s3 + r2 * (s5 + r2 * (s7 + r2 * s9))));
    const float c = 1.0f + r2 * (-0.5f + r2 * (c4 + r2 * (c6 + r2 * c8)));

    switch ((uint32_t)k & 3u) {
    case 0u:
        *sine = s;
        *cosine = c;
        break;
    case 1u:
        *sine = c;
        *cosine = -s;
        break;
    case 2u:
        *sine = -s;
        *cosine = -c;
        break;
    default:
        *sine = -c;
        *cosine = s;
        break;
    }
}

#endif
