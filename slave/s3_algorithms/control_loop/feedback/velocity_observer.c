#include "velocity_observer.h"
#include "angle_math.h"

#include <float.h>
#include <math.h>
#include <stddef.h>
#include <string.h>

#define OBSERVER_PI 3.14159265358979323846f
#define OBSERVER_TAU 6.28318530717958647692f

static inline float wrap_phase(float phase) {
    const float wrapped = angle_wrap_signed(phase);
    return wrapped >= OBSERVER_PI ? wrapped - OBSERVER_TAU : wrapped;
}

static VelocityObserverOutput output(const VelocityObserverState *state, bool valid) {
    VelocityObserverOutput result = {0};
    if (state != NULL && state->initialized) {
        result.angle_rad = state->phase_rad;
        result.velocity_rad_s = valid ? state->velocity_rad_s : 0.0f;
        result.valid = valid;
        result.initialized = true;
    }
    return result;
}

void velocity_observer_reset(VelocityObserverState *state) {
    if (state == NULL)
        return;
    state->phase_rad = 0.0f;
    state->velocity_rad_s = 0.0f;
    state->elapsed_since_valid_s = 0.0f;
    state->rate_phase_rad = 0;
    state->rate_travel_rad = 0;
    state->rate_elapsed_s = 0;
    state->rate_velocity_rad_s = 0;
    state->active_bandwidth_hz = state->config.bandwidth_hz;
    state->initialized = false;
    state->last_sample_us = 0;
    state->sample_valid = false;
}

bool velocity_observer_init(VelocityObserverState *state, const VelocityObserverConfig *config) {
    if (state == NULL)
        return false;

    VelocityObserverConfig requested = {0};
    if (config != NULL)
        requested = *config;
    memset(state, 0, sizeof(*state));
    if (!isfinite(requested.bandwidth_hz) || requested.bandwidth_hz <= 0.0f ||
        requested.bandwidth_hz > FLT_MAX / OBSERVER_TAU || !isfinite(requested.max_sample_age_s) ||
        requested.max_sample_age_s <= 0.0f || !isfinite(requested.max_sample_interval_s) ||
        requested.max_sample_interval_s <= 0.0f ||
        (requested.direction != 1 && requested.direction != -1) || requested.method > 1u ||
        (!isfinite(requested.resolution_rad) || requested.resolution_rad <= 0))
        return false;
    state->config = requested;
    state->pole_rad_s = OBSERVER_TAU * requested.bandwidth_hz;
    if (!isfinite(state->pole_rad_s))
        return false;
    state->configured = true;
    return true;
}

static VelocityObserverOutput acquire(VelocityObserverState *state, float angle) {
    velocity_observer_reset(state);
    state->phase_rad = angle;
    state->rate_phase_rad = angle;
    state->initialized = true;
    return output(state, false);
}

VelocityObserverOutput velocity_observer_update(VelocityObserverState *state,
                                                VelocityObserverInput input) {
    if (state == NULL || !state->configured)
        return (VelocityObserverOutput){0};
    if (!isfinite(input.dt_s) || input.dt_s <= 0.0f) {
        velocity_observer_reset(state);
        return output(state, false);
    }
    const bool usable = input.valid && isfinite(input.angle_rad);
    const float measured =
        usable ? wrap_phase(input.angle_rad) * (float)state->config.direction : 0.0f;
    if (!state->initialized) {
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }

    if (input.dt_s > state->config.max_sample_interval_s - state->elapsed_since_valid_s) {
        velocity_observer_reset(state);
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }
    const float interval = state->elapsed_since_valid_s + input.dt_s;
    float pole = state->pole_rad_s;
    {
        state->rate_elapsed_s += input.dt_s;
        if (usable) {
            state->rate_travel_rad += wrap_phase(measured - state->rate_phase_rad);
            state->rate_phase_rad = measured;
            if (state->rate_elapsed_s >= 0.02f) {
                const float velocity = state->rate_travel_rad / state->rate_elapsed_s;
                const float weight = state->rate_elapsed_s / (0.02f + state->rate_elapsed_s);
                state->rate_velocity_rad_s += weight * (velocity - state->rate_velocity_rad_s);
                state->rate_elapsed_s = 0.0f;
                state->rate_travel_rad = 0.0f;
            }
        }
        const float rate = fmaxf(fabsf(state->rate_velocity_rad_s), fabsf(state->velocity_rad_s));
        const float minimum_bandwidth = fmaxf(0.5f, state->config.bandwidth_hz * 0.2f);
        state->active_bandwidth_hz =
            fminf(state->config.bandwidth_hz,
                  fmaxf(minimum_bandwidth, rate / (32.0f * state->config.resolution_rad)));
        if (usable &&
            fabsf(wrap_phase(measured - state->phase_rad)) > 32.0f * state->config.resolution_rad)
            state->active_bandwidth_hz = state->config.bandwidth_hz;
        pole = OBSERVER_TAU * state->active_bandwidth_hz;
    }
#include "composition/velocity_observer_estimation.inc"
    if (!isfinite(velocity) || !isfinite(phase))
        return acquire(state, wrap_phase(measured));

    state->phase_rad = phase;
    state->velocity_rad_s = velocity;
    state->elapsed_since_valid_s = 0.0f;
    return output(state, true);
}

VelocityObserverOutput velocity_observer_sample(VelocityObserverState *state,
                                                float angle_rad,
                                                uint32_t sample_us,
                                                uint32_t now_us,
                                                bool valid) {
    if (!state || !state->configured)
        return (VelocityObserverOutput){0};
    const uint32_t age_us = now_us - sample_us;
    if (!valid || !isfinite(angle_rad) || age_us >= UINT32_C(0x80000000) ||
        (float)age_us * 1e-6f > state->config.max_sample_age_s) {
        velocity_observer_reset(state);
        return output(state, false);
    }
    const uint32_t delta_us = sample_us - state->last_sample_us;
    if (state->initialized && !delta_us)
        return output(state, state->sample_valid);
    if (state->initialized && delta_us >= UINT32_C(0x80000000)) {
        velocity_observer_reset(state);
        return output(state, false);
    }
    const float dt_s =
        state->initialized ? (float)delta_us * 1e-6f : state->config.max_sample_interval_s;
    const VelocityObserverOutput result =
        velocity_observer_update(state, (VelocityObserverInput){angle_rad, dt_s, true});
    state->last_sample_us = sample_us;
    state->sample_valid = result.valid;
    return result;
}
