#include "observer.h"

#include "math_util.h"

#include <float.h>
#include <math.h>
#include <stddef.h>
#include <string.h>

#define OBSERVER_PI 3.14159265358979323846f
#define OBSERVER_TAU 6.28318530717958647692f

static float wrap_phase(float phase)
{
    float wrapped = remainderf(phase, OBSERVER_TAU);
    return wrapped >= OBSERVER_PI ? wrapped - OBSERVER_TAU : wrapped;
}

static ObserverOutput output(const ObserverState *state, bool valid)
{
    ObserverOutput result = {0};
    if (state != NULL && state->initialized) {
        result.angle_rad = state->phase_rad;
        result.velocity_rad_s = valid ? state->velocity_rad_s : 0.0f;
        result.valid = valid;
        result.initialized = true;
    }
    return result;
}

void observer_reset(ObserverState *state)
{
    if (state == NULL) return;
    state->phase_rad = 0.0f;
    state->velocity_rad_s = 0.0f;
    state->elapsed_since_valid_s = 0.0f;
    state->initialized = false;
}

bool observer_init(ObserverState *state, const ObserverConfig *config)
{
    if (state == NULL) return false;

    ObserverConfig requested = {0};
    if (config != NULL) requested = *config;
    memset(state, 0, sizeof(*state));
    if (!isfinite(requested.bandwidth_hz) || requested.bandwidth_hz <= 0.0f ||
        requested.bandwidth_hz > FLT_MAX / OBSERVER_TAU ||
        !isfinite(requested.max_sample_interval_s) || requested.max_sample_interval_s <= 0.0f ||
        (requested.direction != 1 && requested.direction != -1)) return false;
    state->config = requested;
    state->pole_rad_s = OBSERVER_TAU * requested.bandwidth_hz;
    if (!isfinite(state->pole_rad_s)) return false;
    state->configured = true;
    return true;
}

static ObserverOutput acquire(ObserverState *state, float angle)
{
    observer_reset(state);
    state->phase_rad = angle;
    state->initialized = true;
    return output(state, false);
}

ObserverOutput observer_update(ObserverState *state, ObserverInput input)
{
    if (state == NULL || !state->configured) return (ObserverOutput){0};
    if (!isfinite(input.dt_s) || input.dt_s <= 0.0f) {
        observer_reset(state);
        return output(state, false);
    }
    const bool usable = input.valid && isfinite(input.angle_rad);
    const float measured = usable ? wrap_phase(input.angle_rad) * state->config.direction : 0.0f;
    if (!state->initialized) {
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }

    if (input.dt_s > state->config.max_sample_interval_s - state->elapsed_since_valid_s) {
        observer_reset(state);
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }
    const float interval = state->elapsed_since_valid_s + input.dt_s;
    const float advance = state->velocity_rad_s * input.dt_s;
    if (!isfinite(advance)) {
        observer_reset(state);
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }
    const float predicted = wrap_phase(state->phase_rad + advance);
    if (!usable) {
        state->phase_rad = predicted;
        state->elapsed_since_valid_s = interval;
        return output(state, false);
    }

    const float error = wrap_phase(measured - predicted);

    float exponent = state->pole_rad_s * interval;
    if (!isfinite(exponent) || exponent > 80.0f) exponent = 80.0f;
    const float one_minus_p = -expm1f(-exponent);
    const float alpha = one_minus_p * (2.0f - one_minus_p);
    const float velocity_gain = (one_minus_p / interval) * one_minus_p;
    const float velocity = state->velocity_rad_s + velocity_gain * error;
    const float phase = wrap_phase(predicted + alpha * error);
    if (!isfinite(velocity) || !isfinite(phase)) return acquire(state, wrap_phase(measured));

    state->phase_rad = phase;
    state->velocity_rad_s = velocity;
    state->elapsed_since_valid_s = 0.0f;
    return output(state, true);
}
