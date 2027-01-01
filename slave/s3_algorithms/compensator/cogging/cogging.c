#include "cogging.h"
#include "math_constants.h"
#include <math.h>
#include <string.h>

#define COGGING_Q15_SCALE 32767.0f
#define COGGING_Q15_INV_SCALE (1.0f / COGGING_Q15_SCALE)
#define COGGING_BIN_CENTER_OFFSET 0.5f

bool cogging_validate(const CoggingConfig *config) {
    if (!config || !isfinite(config->gain) || config->gain < 0.0f || !isfinite(config->limit_a) ||
        config->limit_a < 0.0f || (config->gain > 0.0f && config->limit_a <= 0.0f) ||
        config->domain > COGGING_DOMAIN_ELECTRICAL)
        return false;
    if (config->valid) {
        if ((config->domain != COGGING_DOMAIN_MECHANICAL &&
             config->domain != COGGING_DOMAIN_ELECTRICAL) ||
            !isfinite(config->scale_a) || config->scale_a < 0.0f)
            return false;
    }
    return true;
}

void cogging_quantize_map(CoggingConfig *config,
                          uint8_t domain,
                          const float map_a[COGGING_MAP_SIZE]) {
    if (!config || !map_a)
        return;
    memset(config->map_q15, 0, sizeof(config->map_q15));
    float peak = 0.0f;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const float v = isfinite(map_a[i]) ? fabsf(map_a[i]) : 0.0f;
        if (v > peak)
            peak = v;
    }
    config->scale_a = peak;
    config->domain = domain;
    config->valid = true;
    if (peak <= 1e-9f)
        return;
    const float inv_scale = COGGING_Q15_SCALE / peak;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const float v = isfinite(map_a[i]) ? map_a[i] : 0.0f;
        const float scaled =
            fmaxf(-COGGING_Q15_SCALE, fminf(COGGING_Q15_SCALE, roundf(v * inv_scale)));
        config->map_q15[i] = (int16_t)scaled;
    }
}

void cogging_pack_q15(const CoggingConfig *config,
                      uint8_t out_bytes[COGGING_MAP_SIZE * 2u],
                      float *out_scale_a) {
    if (!out_bytes || !out_scale_a)
        return;
    memset(out_bytes, 0, COGGING_MAP_SIZE * 2u);
    *out_scale_a = 0.0f;
    if (!config || !config->valid || !isfinite(config->scale_a) || config->scale_a <= 1e-9f)
        return;
    *out_scale_a = config->scale_a;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const int16_t q = config->map_q15[i] < -32767 ? (int16_t)-32767 : config->map_q15[i];
        const uint16_t raw = (uint16_t)q;
        out_bytes[2u * i] = (uint8_t)(raw & 0xffu);
        out_bytes[2u * i + 1u] = (uint8_t)((raw >> 8) & 0xffu);
    }
}

bool cogging_unpack_q15(CoggingConfig *config,
                        uint8_t domain,
                        float scale_a,
                        const uint8_t in_bytes[COGGING_MAP_SIZE * 2u]) {
    if (!config || !in_bytes ||
        (domain != COGGING_DOMAIN_MECHANICAL && domain != COGGING_DOMAIN_ELECTRICAL) ||
        !isfinite(scale_a) || scale_a < 0.0f || scale_a > 1e6f)
        return false;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const uint16_t raw = (uint16_t)in_bytes[2u * i] | ((uint16_t)in_bytes[2u * i + 1u] << 8);
        config->map_q15[i] = raw == 0x8000u ? (int16_t)-32767 : (int16_t)raw;
    }
    config->scale_a = scale_a;
    config->domain = domain;
    config->valid = true;
    return true;
}

bool cogging_step(const CoggingConfig *config,
                  float phase_rad,
                  uint8_t active_domain,
                  float *output_a) {
    if (!output_a)
        return false;
    *output_a = 0.0f;
    if (!cogging_validate(config))
        return false;
    if (config->gain == 0.0f || !config->valid || config->domain == COGGING_DOMAIN_NONE ||
        active_domain == COGGING_DOMAIN_NONE || config->domain != active_domain)
        return true;
    if (!isfinite(phase_rad))
        return false;
    float wrapped = phase_rad;
    if (wrapped < 0.0f || wrapped >= MATH_TAU) {
        wrapped -= floorf(wrapped * MATH_INV_TAU) * MATH_TAU;
        if (wrapped < 0.0f)
            wrapped += MATH_TAU;
        else if (wrapped >= MATH_TAU)
            wrapped -= MATH_TAU;
    }
    float pos = wrapped * ((float)COGGING_MAP_SIZE * MATH_INV_TAU) - COGGING_BIN_CENTER_OFFSET;
    if (pos < 0.0f)
        pos += (float)COGGING_MAP_SIZE;
    unsigned idx0 = (unsigned)pos;
    if (idx0 >= COGGING_MAP_SIZE)
        idx0 = 0u;
    const float frac = fmaxf(0.0f, fminf(1.0f, pos - (float)idx0));
    const unsigned idx1 = (idx0 + 1u) & (COGGING_MAP_SIZE - 1u);
    const float scale = config->scale_a * COGGING_Q15_INV_SCALE;
    const float v0 = (float)config->map_q15[idx0] * scale;
    const float v1 = (float)config->map_q15[idx1] * scale;
    if (!isfinite(v0) || !isfinite(v1))
        return false;
    const float requested = config->gain * (v0 + frac * (v1 - v0));
    if (!isfinite(requested))
        return false;
    *output_a = fmaxf(-config->limit_a, fminf(config->limit_a, requested));
    return isfinite(*output_a);
}
