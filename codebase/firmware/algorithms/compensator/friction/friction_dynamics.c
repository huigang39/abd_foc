#include "friction_identification.h"
#include <math.h>

/* A steady sliding curve contains no information about sigma0 or sigma1.
 * Replay the last part of each ramp and the unpowered release instead. For
 * fixed sigma0 the two remaining terms are linear in bristle damping and
 * reflected inertia (in current units). Inertia is not friction feedforward. */
static void accumulate(FrictionDynamicFit *fit, const FrictionIdentificationResult *curve,
                       const FrictionTransient *trace, unsigned direction, float sigma0) {
    if (trace->count < 12) return;
    unsigned index = (trace->next + FRICTION_TRANSIENT_SAMPLES - trace->count) %
                     FRICTION_TRANSIENT_SAMPLES;
    const FrictionInterval *prev = &trace->samples[index];
    if (fabsf(prev->velocity) > .01f) return;
    /* The slow lead-in is approximately in equilibrium with measured Iq. */
    float force = prev->current - curve->bias_a - curve->viscous_a_s * prev->velocity;
    if ((direction ? -force : force) <= 0) return;
    fit->directions |= 1u << direction;
    for (unsigned i = 1; i + 1 < trace->count; ++i) {
        index = (index + 1) % FRICTION_TRANSIENT_SAMPLES;
        const FrictionInterval *sample = &trace->samples[index];
        const FrictionInterval *next = &trace->samples[(index + 1) % FRICTION_TRANSIENT_SAMPLES];
        const float v = sample->velocity;
        const float peak = v < 0 ? curve->static_negative_a : curve->static_positive_a;
        const float r = v / curve->stribeck_rad_s;
        const float envelope = curve->coulomb_a +
            (peak - curve->coulomb_a) * (fabsf(r) < 8 ? expf(-r * r) : 0);
        const float h = sigma0 * sample->dt;
        const float decay = h * fabsf(v) / fmaxf(envelope, 1e-8f);
        const float target = copysignf(envelope, v);
        const float delta = (target - force) * -expm1f(-decay);
        const float mean = decay > 1e-3f ? target - delta / decay : force + .5f * delta;
        force += delta;
        const double dz = delta / h;
        const double acceleration = (next->velocity - prev->velocity) /
            (sample->dt + .5f * (prev->dt + next->dt));
        const double y = sample->current - curve->bias_a - curve->viscous_a_s * v - mean;
        fit->zz += dz * dz;
        fit->za += dz * acceleration;
        fit->aa += acceleration * acceleration;
        fit->zy += dz * y;
        fit->ay += acceleration * y;
        fit->yy += y * y;
        ++fit->count;
        prev = sample;
    }
}

/* Limit work per calibration tick to one 32-window trace, with no heap or
 * extra motion. Leave the dynamic pair at zero for an unobservable fit. */
bool friction_dynamic_fit_step(FrictionIdentificationState *state, float residual_limit_a) {
    FrictionDynamicFit *fit = &state->dynamic;
    FrictionIdentificationResult *curve = &state->result;
    const unsigned step = state->fit_index++ - FRICTION_FIT_STEPS;
    const unsigned candidate = step / FRICTION_STATIC_TRIALS;
    const unsigned trial = step % FRICTION_STATIC_TRIALS;
    /* Search characteristic deflections from 5 mrad down to 5 microrad. */
    const float peak = fmaxf(curve->static_positive_a, curve->static_negative_a);
    const float sigma0 = 200.f * peak * powf(1000.f, (float)candidate / (FRICTION_DYNAMIC_STEPS - 1));
    if (!(sigma0 > 0) || !isfinite(sigma0)) return true;
    accumulate(fit, curve, &state->transient[trial], trial & 1u, sigma0);
    if (trial + 1 < FRICTION_STATIC_TRIALS) return false;

    const double det = fit->zz * fit->aa - fit->za * fit->za;
    float error = INFINITY;
    if (fit->directions == 3u && fit->count >= 48 && fit->zz > 1e-7 &&
        det > .01 * fit->zz * fit->aa) {
        double damping = (fit->zy * fit->aa - fit->ay * fit->za) / det;
        double inertia = (fit->ay * fit->zz - fit->zy * fit->za) / det;
        if (damping < 0) {
            damping = 0;
            inertia = fmax(0, fit->ay / fit->aa);
        } else if (inertia < 0) {
            inertia = 0;
            damping = fmax(0, fit->zy / fit->zz);
        }
        const double square = fit->yy - damping * fit->zy - inertia * fit->ay;
        if (isfinite(square)) error = (float)sqrt(fmax(0, square) / fit->count);
        if (error < fit->best) {
            fit->best = error;
            fit->sigma0 = sigma0;
            fit->sigma1 = (float)damping;
        }
    }
    if (!candidate) fit->first = error;
    if (candidate + 1 == FRICTION_DYNAMIC_STEPS) {
        /* Reject boundary optima, flat profiles and implausible damping.
         * The steady-state fit is still usable on rigid/quantized axes. */
        if (fit->best <= residual_limit_a && fit->best < .95f * fminf(fit->first, error) &&
            fit->sigma0 <= 1e6f && fit->sigma1 <= .05f * fit->sigma0) {
            curve->sigma0_a_rad = fit->sigma0;
            curve->sigma1_a_s_rad = fit->sigma1;
            curve->dynamic_residual_a = fit->best;
        }
        return true;
    }
    *fit = (FrictionDynamicFit){.first = fit->first, .best = fit->best,
                                .sigma0 = fit->sigma0, .sigma1 = fit->sigma1};
    return false;
}
