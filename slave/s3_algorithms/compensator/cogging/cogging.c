#include "cogging.h"
#include <math.h>

#define TAU 6.28318530717958647692f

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
    float wrapped = fmodf(phase_rad, TAU);
    if (wrapped < 0.0f)
        wrapped += TAU;
    float pos = wrapped * ((float)COGGING_MAP_SIZE / TAU) - 0.5f;
    if (pos < 0.0f)
        pos += (float)COGGING_MAP_SIZE;
    unsigned idx0 = (unsigned)pos;
    if (idx0 >= COGGING_MAP_SIZE)
        idx0 = 0u;
    const float frac = fmaxf(0.0f, fminf(1.0f, pos - (float)idx0));
    const unsigned idx1 = (idx0 + 1u) & (COGGING_MAP_SIZE - 1u);
    const float scale = config->scale_a * (1.0f / 32767.0f);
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
