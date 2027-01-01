#include "friction.h"
#include <math.h>

static float fast_one_minus_exp_neg(float x) {
    if (x >= 1.0f)
        return -expm1f(-x);
    const float squared = x * x;
    const float odd = x * (840.0f + 20.0f * squared);
    const float even = 1680.0f + squared * (180.0f + squared);
    return 2.0f * odd / (even + odd);
}

bool friction_step(const FrictionConfig *config,
                   FrictionState *state,
                   float output_velocity_rad_s,
                   float reference_rad_s,
                   bool reference_valid,
                   float dt,
                   float *output_a) {
    if (!state || !output_a)
        return false;
    *output_a = 0;
    if (!friction_validate(config) || !isfinite(output_velocity_rad_s) || !isfinite(dt) ||
        dt <= 0 || (reference_valid && !isfinite(reference_rad_s)) || !isfinite(state->output_a) ||
        !isfinite(state->bristle_a)) {
        *state = (FrictionState){0};
        return false;
    }
    if (config->gain == 0) {
        *state = (FrictionState){0};
        return true;
    }
    const float v = reference_valid ? reference_rad_s : output_velocity_rad_s;
    const float velocity = fabsf(v);
    float magnitude = config->coulomb_a;
    if (config->stribeck_rad_s > 0) {
        const float ratio = velocity / config->stribeck_rad_s;
        const float peak = v >= 0 ? config->static_positive_a : config->static_negative_a;
        if (ratio < 8)
            magnitude += (peak - magnitude) * expf(-ratio * ratio);
    }
    const float sigma0 =
        config->sigma0_a_rad > 0
            ? config->sigma0_a_rad
            : 1000 * fmaxf(config->coulomb_a,
                           fmaxf(config->static_positive_a, config->static_negative_a));
    float bristle = 0, damping = 0;
    if (velocity > 0 && magnitude > 0 && sigma0 > 0) {
        const float rate = sigma0 * dt;
        const float fraction = fast_one_minus_exp_neg(rate * velocity / magnitude);
        const float delta = (copysignf(magnitude, v) - state->bristle_a) * fraction;
        bristle = state->bristle_a + delta;
        if (rate > 0)
            damping = config->sigma1_a_s_rad * (delta / rate);
    }
    const float r = reference_valid ? 1 : fminf(1, velocity / config->transition_rad_s);
    const float weight = r * (1.5f - .5f * r * r);
    const float requested = config->gain * (weight * (bristle + damping) + config->viscous_a_s * v);
    if (!isfinite(requested) || !isfinite(bristle)) {
        *state = (FrictionState){0};
        return false;
    }
    state->bristle_a = bristle;
    const float target = fmaxf(-config->limit_a, fminf(config->limit_a, requested));
    const float step = config->slew_a_s * dt;
    state->output_a += fmaxf(-step, fminf(step, target - state->output_a));
    state->output_a = fmaxf(-config->limit_a, fminf(config->limit_a, state->output_a));
    *output_a = state->output_a;
    return isfinite(*output_a);
}
