#include "observer.h"

#include "math_util.h"

#include <math.h>
#include <stddef.h>

static void pll_core(PllState *state)
{
    state->ki_out += state->ki_ts * state->theta_err;
    state->omega = state->kp * state->theta_err + state->ki_out;
    state->lpf_omega = state->lpf_alpha * state->omega + state->lpf_beta * state->lpf_omega;
    state->theta += state->omega * state->inverse_fs;
    state->theta = wrap_tau(state->theta);
}

bool pll_init(PllState *state, const PllConfig *config, float fs)
{
    if (state == NULL) return false;
    PllConfig requested = {0};
    if (config != NULL) requested = *config;
    *state = (PllState){0};
    if (!isfinite(requested.bandwidth_hz) || requested.bandwidth_hz <= 0.0f ||
        !isfinite(requested.damping) || requested.damping <= 0.0f ||
        !isfinite(requested.speed_filter_hz) || requested.speed_filter_hz < 0.0f ||
        !isfinite(fs) || fs <= 0.0f) return false;
    const float wc = 6.2831853f * requested.bandwidth_hz;
    state->kp = 2.0f * wc * requested.damping;
    state->ki = wc * wc;
    const float ffd_lpf_wc = 0.5f * 6.2831853f * requested.speed_filter_hz;
    state->fs = fs;
    state->inverse_fs = 1.0f / fs;
    state->ki_ts = state->ki * state->inverse_fs;
    lpf_coeffs(requested.speed_filter_hz, fs, &state->lpf_alpha, &state->lpf_beta);
    if (requested.speed_filter_hz > 0.0f && isfinite(ffd_lpf_wc)) {
        state->ffd_lpf_alpha = ffd_lpf_wc / (ffd_lpf_wc + fs);
        state->ffd_lpf_beta = 1.0f - state->ffd_lpf_alpha;
    } else {
        state->ffd_lpf_alpha = 1.0f;
        state->ffd_lpf_beta = 0.0f;
    }
    return true;
}

void pll_reset(PllState *state)
{
    if (state == NULL) return;
    state->theta = 0.0f;
    state->omega = 0.0f;
    state->lpf_omega = 0.0f;
    state->ki_out = 0.0f;
    state->theta_err = 0.0f;
    state->prev_theta = 0.0f;
    state->ffd_omega = 0.0f;
    state->lpf_ffd_omega = 0.0f;
}

void pll_step_ab(PllState *state, Ab signal)
{
    if (state == NULL || !isfinite(signal.a) || !isfinite(signal.b)) return;
    state->theta_err = signal.b * cosf(state->theta) - signal.a * sinf(state->theta);
    pll_core(state);
}

void pll_step_theta_err(PllState *state, float theta_err)
{
    if (state == NULL || !isfinite(theta_err)) return;
    state->theta_err = wrap_pi(theta_err);
    pll_core(state);
}

void pll_step_theta(PllState *state, float theta)
{
    if (state == NULL || !isfinite(theta)) return;
    const float delta = wrap_pi(theta - state->prev_theta);
    state->ffd_omega = delta * state->fs;
    state->prev_theta = theta;
    state->lpf_ffd_omega = state->ffd_lpf_alpha * state->ffd_omega + state->ffd_lpf_beta * state->lpf_ffd_omega;
    state->theta_err = wrap_pi(theta - state->theta);
    pll_core(state);
}
