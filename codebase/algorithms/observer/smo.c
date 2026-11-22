#include "observer.h"

#include "math_util.h"

#include <math.h>
#include <stddef.h>

#define SMO_PI_HALF 1.5707963f

static bool smo_finite_positive(float value)
{
    return isfinite(value) && value > 0.0f;
}

static bool smo_finite_nonnegative(float value)
{
    return isfinite(value) && value >= 0.0f;
}

bool smo_validate_config(const SmoConfig *config)
{
    if (config == NULL) return false;
    if (!smo_finite_positive(config->fs)) return false;
    if (!isfinite(config->motor.rs) || config->motor.rs < 0.0f) return false;
    if (!isfinite(config->motor.ld + config->motor.lq) || config->motor.ld + config->motor.lq <= 0.0f) return false;
    if (!smo_finite_positive(config->gain) || !smo_finite_positive(config->boundary)) return false;
    if (!smo_finite_nonnegative(config->emf_filter_hz) || !smo_finite_nonnegative(config->speed_filter_hz)) return false;
    if (config->extraction != OBSERVER_EXTRACTION_PLL && config->extraction != OBSERVER_EXTRACTION_ATAN2) return false;
    if (!smo_finite_nonnegative(config->valid_time_s) || !smo_finite_positive(config->signal_floor)) return false;
    PllConfig pll = config->pll;
    return isfinite(pll.bandwidth_hz) && pll.bandwidth_hz > 0.0f &&
        isfinite(pll.damping) && pll.damping > 0.0f &&
        isfinite(pll.speed_filter_hz) && pll.speed_filter_hz >= 0.0f;
}

bool smo_init(SmoState *state, const SmoConfig *config)
{
    if (state == NULL) return false;
    SmoConfig requested = {0};
    if (config != NULL) requested = *config;
    *state = (SmoState){0};
    if (!smo_validate_config(&requested)) return false;
    state->config = requested;
    lpf_coeffs(requested.emf_filter_hz, requested.fs, &state->emf_lpf_alpha, &state->emf_lpf_beta);
    if (!pll_init(&state->pll, &requested.pll, requested.fs)) return false;
    if (!angle_tracker_init(&state->angle, requested.speed_filter_hz, requested.fs)) return false;
    state->configured = true;
    return true;
}

void smo_reset(SmoState *state)
{
    if (state == NULL) return;
    state->est_i_a = 0.0f;
    state->est_i_b = 0.0f;
    state->emf_a = 0.0f;
    state->emf_b = 0.0f;
    state->emf_lpf_a = 0.0f;
    state->emf_lpf_b = 0.0f;
    pll_reset(&state->pll);
    angle_tracker_reset(&state->angle);
    state->above_floor_s = 0.0f;
    state->elec_theta = 0.0f;
    state->elec_omega = 0.0f;
    state->valid = false;
}

static bool smo_valid_output(SmoState *state, float magnitude)
{
    const SmoConfig *config = &state->config;
    const bool tracked = isfinite(state->elec_theta) && isfinite(state->elec_omega);
    if (!tracked || magnitude <= config->signal_floor) {
        state->above_floor_s = 0.0f;
        state->valid = false;
        return false;
    }
    state->above_floor_s += 1.0f / config->fs;
    if (state->above_floor_s >= config->valid_time_s) state->valid = true;
    return state->valid;
}

bool smo_step(SmoState *state, Ab current, Ab voltage, SmoOutput *out)
{
    if (out != NULL) *out = (SmoOutput){0};
    if (state == NULL || out == NULL || !state->configured) return false;
    const SmoConfig *config = &state->config;
    const float dt = 1.0f / config->fs;
    if (!isfinite(current.a) || !isfinite(current.b) || !isfinite(voltage.a) || !isfinite(voltage.b)) {
        state->above_floor_s = 0.0f;
        state->valid = false;
        out->elec_theta = state->elec_theta;
        out->elec_omega = state->elec_omega;
        return true;
    }
    const float inductance = 0.5f * (config->motor.ld + config->motor.lq);
    state->est_i_a += (voltage.a - current.a * config->motor.rs - state->emf_a) / inductance / config->fs;
    state->est_i_b += (voltage.b - current.b * config->motor.rs - state->emf_b) / inductance / config->fs;
    const float err_a = state->est_i_a - current.a;
    const float err_b = state->est_i_b - current.b;
    state->emf_a = fabsf(err_a) > config->boundary ? copysignf(config->gain, err_a) : config->gain * err_a / config->boundary;
    state->emf_b = fabsf(err_b) > config->boundary ? copysignf(config->gain, err_b) : config->gain * err_b / config->boundary;
    state->emf_lpf_a = state->emf_lpf_alpha * state->emf_a + state->emf_lpf_beta * state->emf_lpf_a;
    state->emf_lpf_b = state->emf_lpf_alpha * state->emf_b + state->emf_lpf_beta * state->emf_lpf_b;
    const Ab emf = {.a = state->emf_lpf_a, .b = state->emf_lpf_b};
    if (config->extraction == OBSERVER_EXTRACTION_PLL) {
        pll_step_ab(&state->pll, emf);
        state->elec_omega = state->pll.lpf_omega;
        if (state->elec_omega != 0.0f) {
            state->elec_theta = wrap_tau(state->pll.theta - copysignf(SMO_PI_HALF, state->elec_omega));
        }
    } else {
        angle_tracker_step(&state->angle, atan2f(emf.b, emf.a), dt);
        state->elec_omega = state->angle.omega;
        if (state->elec_omega != 0.0f) {
            state->elec_theta = wrap_tau(state->angle.theta - copysignf(SMO_PI_HALF, state->elec_omega));
        }
    }
    const float magnitude = hypotf(state->emf_lpf_a, state->emf_lpf_b);
    out->elec_theta = state->elec_theta;
    out->elec_omega = state->elec_omega;
    out->valid = smo_valid_output(state, magnitude);
    return true;
}

static bool smo_driver_init(ObserverCore *core, const SmoConfig *smo, const FluxConfig *flux)
{
    (void)flux;
    return core != NULL && smo_init(&core->smo, smo);
}

static void smo_driver_reset(ObserverCore *core)
{
    smo_reset(&core->smo);
}

static bool smo_driver_step(ObserverCore *core, Ab current, Ab voltage, ObserverEstimate *out)
{
    SmoOutput result;
    if (!smo_step(&core->smo, current, voltage, &result)) return false;
    if (out != NULL) {
        out->elec_theta = result.elec_theta;
        out->elec_omega = result.elec_omega;
        out->valid = result.valid;
    }
    return true;
}

const ObserverDriver smo_driver = {
    .model = OBSERVER_MODEL_SMO,
    .init = smo_driver_init,
    .reset = smo_driver_reset,
    .step = smo_driver_step,
};
