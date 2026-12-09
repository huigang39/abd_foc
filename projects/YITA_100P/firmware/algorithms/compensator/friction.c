#include "friction.h"
#include <math.h>

bool friction_step(const FrictionConfig *config,
                   FrictionState *state,
                   float output_speed_rad_s,
                   float reference_rad_s,
                   bool reference_valid,
                   float dt,
                   float *output_nm) {
    if (!state || !output_nm || !friction_validate(config) ||
        !isfinite(output_speed_rad_s) || !isfinite(dt) || dt <= 0 ||
        (reference_valid && !isfinite(reference_rad_s)))
        return false;
    if (config->gain == 0) {
        state->output_nm = *output_nm = 0;
        return true;
    }
    const float r = fmaxf(-1, fminf(1, output_speed_rad_s / config->transition_rad_s));
    float sign = r * (1.5f - 0.5f * r * r);
    if (reference_valid && reference_rad_s != 0) {
        const float blend = 1.0f - fabsf(r);
        sign += blend * (copysignf(1.0f, reference_rad_s) - sign);
    }
    float magnitude = config->coulomb_nm;
    if (config->stribeck_rad_s > 0) {
        const float velocity = reference_valid
            ? fmaxf(fabsf(output_speed_rad_s), fabsf(reference_rad_s))
            : fabsf(output_speed_rad_s);
        const float ratio = velocity / config->stribeck_rad_s;
        const float peak = sign >= 0 ? config->static_positive_nm : config->static_negative_nm;
        if (ratio < 8) magnitude += (peak - magnitude) * expf(-ratio * ratio);
    }
    const float requested =
        config->gain * (magnitude * sign + config->viscous_nm_s * output_speed_rad_s);
    if (!isfinite(requested))
        return false;
    const float target = fmaxf(-config->limit_nm, fminf(config->limit_nm, requested));
    const float step = config->slew_nm_s * dt;
    state->output_nm += fmaxf(-step, fminf(step, target - state->output_nm));
    *output_nm = state->output_nm;
    return isfinite(*output_nm);
}
