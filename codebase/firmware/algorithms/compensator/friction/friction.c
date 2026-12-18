#include "friction.h"
#include <math.h>

bool friction_step(const FrictionConfig *config,
                   FrictionState *state,
                   float output_speed_rad_s,
                   float reference_rad_s,
                   bool reference_valid,
                   float dt,
                   float *output_a) {
    if (!state || !output_a) return false;
    *output_a = 0;
    if (!friction_validate(config) || !isfinite(output_speed_rad_s) ||
        !isfinite(dt) || dt <= 0 || (reference_valid && !isfinite(reference_rad_s)) ||
        !isfinite(state->output_a) || !isfinite(state->bristle_a)) {
        *state = (FrictionState){0};
        return false;
    }
    if (config->gain == 0) {
        *state = (FrictionState){0};
        return true;
    }
    /* Feed the model with the motion trajectory. Using measured speed for a
     * velocity command would reinforce stick-slip and cannot start a resting axis. */
    const float v = reference_valid ? reference_rad_s : output_speed_rad_s;
    const float speed = fabsf(v);
    float magnitude = config->coulomb_a;
    if (config->stribeck_rad_s > 0) {
        const float ratio = speed / config->stribeck_rad_s;
        const float peak = v >= 0 ? config->static_positive_a : config->static_negative_a;
        if (ratio < 8) magnitude += (peak - magnitude) * expf(-ratio * ratio);
    }
    /* A legacy curve has no dynamic fit. Use one breakaway displacement
     * (1 mrad) as the characteristic distance, with no inferred damping. */
    const float sigma0 = config->sigma0_a_rad > 0 ? config->sigma0_a_rad :
        1000 * fmaxf(config->coulomb_a, fmaxf(config->static_positive_a, config->static_negative_a));
    float bristle = 0, damping = 0;
    if (speed > 0 && magnitude > 0 && sigma0 > 0) {
        /* Exact constant-velocity update of F = sigma0*z, even when dt is
         * longer than the relaxation time. Use the interval mean of dz/dt. */
        const float rate = sigma0 * dt;
        const float fraction = -expm1f(-rate * speed / magnitude);
        const float delta = (copysignf(magnitude, v) - state->bristle_a) * fraction;
        bristle = state->bristle_a + delta;
        if (rate > 0) damping = config->sigma1_a_s_rad * (delta / rate);
    }
    /* In torque mode attenuate encoder noise near rest. A deliberate stop
     * unloads the bristles, while the output still observes its slew limit. */
    const float r = reference_valid ? 1 : fminf(1, speed / config->transition_rad_s);
    const float weight = r * (1.5f - .5f * r * r);
    const float requested = config->gain *
        (weight * (bristle + damping) + config->viscous_a_s * v);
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
