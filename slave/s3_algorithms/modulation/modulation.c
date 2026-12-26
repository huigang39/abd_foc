#include "modulation.h"
#include "angle_math.h"
#include <math.h>
#include <stddef.h>

static bool valid(const ModulationConfig *config) {
    return config != NULL && isfinite(config->duty_min) && isfinite(config->duty_max) &&
           config->duty_min >= 0.0f && config->duty_max <= 1.0f &&
           config->duty_min < config->duty_max && config->method <= MODULATION_SPWM;
}

FAST_FUNC float modulation_voltage_limit(const ModulationConfig *config, float bus_v) {
    if (!valid(config) || !isfinite(bus_v) || bus_v <= 0.0f)
        return 0.0f;
    const float scale = config->method == MODULATION_SPWM ? 0.5f : 0.5773502691896258f;
    return bus_v * (config->duty_max - config->duty_min) * scale;
}

FAST_FUNC bool modulation_step(
    const ModulationConfig *config, float alpha_v, float beta_v, float bus_v, float duty[3]) {
    if (duty == NULL)
        return false;
    duty[0] = duty[1] = duty[2] = 0.5f;
    if (!valid(config) || !isfinite(alpha_v) || !isfinite(beta_v) || !isfinite(bus_v) ||
        bus_v <= 0.0f)
        return false;
    const float phase[3] = {
        alpha_v,
        -0.5f * alpha_v + 0.8660254037844386f * beta_v,
        -0.5f * alpha_v - 0.8660254037844386f * beta_v,
    };
    const float common = config->method == MODULATION_SPWM
                             ? 0.0f
                             : -0.5f * (fmaxf(phase[0], fmaxf(phase[1], phase[2])) +
                                        fminf(phase[0], fminf(phase[1], phase[2])));
    const float center = 0.5f * (config->duty_min + config->duty_max);
    const float inv_bus_v = 1.0f / bus_v;
    for (unsigned i = 0; i < 3u; ++i) {
        const float value = center + (phase[i] + common) * inv_bus_v;
        if (!isfinite(value)) {
            duty[0] = duty[1] = duty[2] = 0.5f;
            return false;
        }
        duty[i] = fmaxf(config->duty_min, fminf(config->duty_max, value));
    }
    return true;
}
