#include "current.h"

#include <math.h>
#include <stddef.h>

bool current_calibration_validate(const CurrentCalibrationConfig *config)
{
    if (config == NULL) return false;
    if (!isfinite(config->duration_ms) || config->duration_ms <= 0.0f) return false;
    if (!isfinite(config->pwm_duty_percent) || config->pwm_duty_percent < 0.0f || config->pwm_duty_percent > 100.0f) return false;
    return true;
}

bool current_calibration_init(CurrentCalibrationState *state, const CurrentCalibrationConfig *config)
{
    if (state == NULL) return false;
    CurrentCalibrationConfig requested = {0};
    if (config != NULL) requested = *config;
    *state = (CurrentCalibrationState){0};
    if (!current_calibration_validate(&requested)) return false;
    state->config = requested;
    state->configured = true;
    return true;
}

void current_calibration_reset(CurrentCalibrationState *state)
{
    if (state == NULL) return;
    state->elapsed_ms = 0.0f;
    state->sum[0] = state->sum[1] = state->sum[2] = 0.0f;
    state->offset[0] = state->offset[1] = state->offset[2] = 0.0f;
    state->samples = 0u;
    state->active = false;
    state->done = false;
    state->failed = false;
}

bool current_calibration_begin(CurrentCalibrationState *state)
{
    if (state == NULL || !state->configured) return false;
    current_calibration_reset(state);
    state->active = true;
    return state->config.pwm_enabled;
}

void current_calibration_cancel(CurrentCalibrationState *state)
{
    if (state == NULL || !state->configured) return;
    const bool was_active = state->active;
    current_calibration_reset(state);
    if (was_active) state->failed = true;
}

bool current_calibration_active(const CurrentCalibrationState *state)
{
    return state != NULL && state->configured && state->active;
}

bool current_calibration_step(CurrentCalibrationState *state, const float current[3], float dt_s)
{
    if (state == NULL || !state->configured || !state->active || current == NULL) return false;
    if (!isfinite(dt_s) || dt_s <= 0.0f) {
        current_calibration_cancel(state);
        return false;
    }
    for (unsigned i = 0; i < 3u; ++i) {
        if (!isfinite(current[i])) {
            current_calibration_cancel(state);
            return false;
        }
        state->sum[i] += current[i];
    }
    state->samples++;
    state->elapsed_ms += dt_s * 1000.0f;
    if (state->elapsed_ms < state->config.duration_ms) return true;
    const float inverse = 1.0f / (float)state->samples;
    for (unsigned i = 0; i < 3u; ++i) state->offset[i] = state->sum[i] * inverse;
    state->active = false;
    state->done = true;
    return true;
}

bool current_calibration_result(const CurrentCalibrationState *state, float offset[3])
{
    if (state == NULL || offset == NULL || !state->done) return false;
    offset[0] = state->offset[0];
    offset[1] = state->offset[1];
    offset[2] = state->offset[2];
    return true;
}
