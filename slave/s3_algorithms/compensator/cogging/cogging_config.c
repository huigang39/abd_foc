#include "cogging.h"
#include <math.h>
#include <string.h>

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
    const float inv_scale = 32767.0f / peak;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const float v = isfinite(map_a[i]) ? map_a[i] : 0.0f;
        const float scaled = fmaxf(-32767.0f, fminf(32767.0f, roundf(v * inv_scale)));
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
