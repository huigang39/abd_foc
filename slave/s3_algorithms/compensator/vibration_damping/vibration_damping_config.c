#include "vibration_damping.h"
#include <math.h>
#include <string.h>

bool vibration_damping_validate(const VibrationDampingConfig *config) {
    if (!config)
        return false;
    if (!isfinite(config->gain) || config->gain < 0.0f || config->gain > 10.0f)
        return false;
    if (!isfinite(config->rate_gain) || config->rate_gain < 0.0f || config->rate_gain > 0.05f)
        return false;
    if (!isfinite(config->velocity_gain) || config->velocity_gain < 0.0f ||
        config->velocity_gain > 200.0f)
        return false;
    if (!isfinite(config->highpass_hz) || config->highpass_hz < 0.0f || config->highpass_hz > 20.0f)
        return false;
    if (!isfinite(config->lowpass_hz) || config->lowpass_hz < 0.0f || config->lowpass_hz > 200.0f)
        return false;
    if (config->gain > 0.0f &&
        (config->highpass_hz < 0.1f || config->lowpass_hz <= config->highpass_hz))
        return false;
    if (!isfinite(config->limit_nm) || config->limit_nm < 0.0f || config->limit_nm > 30.0f)
        return false;
    return true;
}

void vibration_damping_reset(VibrationDampingState *state) {
    if (state)
        memset(state, 0, sizeof *state);
}
