#include "torque_inertia.h"
#include <math.h>
#include <string.h>

bool torque_inertia_step(const TorqueInertiaConfig *config,
                         TorqueInertiaState *state,
                         float omega_in_rad_s,
                         float dt,
                         float *output_nm) {
    if (!config || !state || !output_nm || !isfinite(omega_in_rad_s) ||
        !isfinite(dt) || dt <= 0.0f)
        return false;
    if (config->gain == 0.0f || config->inertia_kg_m2 <= 0.0f ||
        config->stiffness_nm_rad <= 0.0f || config->limit_nm <= 0.0f) {
        state->output_nm = 0.0f;
        *output_nm = 0.0f;
        return true;
    }

    /* Bilinear (Tustin) discretization in double precision:
     * H(s) = J*s*(C_int*s + K) / (J*s^2 + (C_int + C_ext)*s + K)
     * Exact zero DC gain: b0 + b1 + b2 == 0
     */
    const double j = (double)config->inertia_kg_m2;
    const double k = (double)config->stiffness_nm_rad;
    const double c_int = (double)config->internal_damping_nm_s;
    const double c_tot = c_int + (double)config->external_damping_nm_s;
    const double g = 2.0 / (double)dt;
    const double g2 = g * g;
    const double a0 = j * g2 + c_tot * g + k;
    if (!isfinite(a0) || a0 <= 0.0)
        return false;

    const double inv_a0 = 1.0 / a0;
    const double b0 = (j * c_int * g2 + j * k * g) * inv_a0;
    const double b1 = (-2.0 * j * c_int * g2) * inv_a0;
    const double b2 = (j * c_int * g2 - j * k * g) * inv_a0;
    const double a1 = (2.0 * k - 2.0 * j * g2) * inv_a0;
    const double a2 = (j * g2 - c_tot * g + k) * inv_a0;
    const double x = (double)omega_in_rad_s;

    if (!state->ready) {
        /* Bumpless warm-start for constant initial speed x0 (y == 0):
         * z2 = b2 * x0, z1 = (b1 + b2) * x0 = -b0 * x0
         */
        memset(state->ring, 0, sizeof state->ring);
        state->head = 0u;
        state->z1 = (b1 + b2) * x;
        state->z2 = b2 * x;
        state->output_nm = 0.0f;
        state->ready = true;
        *output_nm = 0.0f;
        return true;
    }

    /* Direct Form II Transposed in double precision */
    const double y = b0 * x + state->z1;
    state->z1 = b1 * x - a1 * y + state->z2;
    state->z2 = b2 * x - a2 * y;
    if (!isfinite(y) || !isfinite(state->z1) || !isfinite(state->z2))
        return false;

    const float raw = (float)(y * (double)config->gain);
    const float clamped = fmaxf(-config->limit_nm, fminf(config->limit_nm, raw));

    /* Push into circular buffer and read aligned delay with linear fractional interpolation */
    state->ring[state->head & TORQUE_INERTIA_RING_MASK] = clamped;
    const uint32_t newest = state->head;
    state->head = (state->head + 1u) & TORQUE_INERTIA_RING_MASK;

    const float max_delay_samples = (float)(TORQUE_INERTIA_RING_SIZE - 2u);
    const float delay_samples =
        fmaxf(0.0f, fminf(max_delay_samples, config->delay_ms * 0.001f / dt));
    const uint32_t d0 = (uint32_t)delay_samples;
    const float frac = delay_samples - (float)d0;
    const float v0 = state->ring[(newest - d0) & TORQUE_INERTIA_RING_MASK];
    const float v1 = state->ring[(newest - d0 - 1u) & TORQUE_INERTIA_RING_MASK];
    const float delayed = v0 + frac * (v1 - v0);

    if (!isfinite(delayed))
        return false;
    state->output_nm = delayed;
    *output_nm = delayed;
    return true;
}
