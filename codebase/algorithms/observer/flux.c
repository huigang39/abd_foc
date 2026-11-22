#include "observer.h"

#include "math_util.h"

#include <math.h>
#include <stddef.h>

static bool flux_finite_positive(float value)
{
    return isfinite(value) && value > 0.0f;
}

static bool flux_finite_nonnegative(float value)
{
    return isfinite(value) && value >= 0.0f;
}

bool flux_validate_config(const FluxConfig *config)
{
    if (config == NULL) return false;
    if (!flux_finite_positive(config->fs)) return false;
    if (!flux_finite_nonnegative(config->motor.rs)) return false;
    if (!isfinite(config->motor.ld) || !isfinite(config->motor.lq) || !isfinite(config->motor.psi_f)) return false;
    if (!flux_finite_positive(config->drift_cutoff_hz)) return false;
    if (config->extraction != OBSERVER_EXTRACTION_PLL && config->extraction != OBSERVER_EXTRACTION_ATAN2) return false;
    if (!flux_finite_nonnegative(config->speed_filter_hz) || !flux_finite_nonnegative(config->valid_time_s)) return false;
    if (!flux_finite_positive(config->signal_floor)) return false;
    PllConfig pll = config->pll;
    return isfinite(pll.bandwidth_hz) && pll.bandwidth_hz > 0.0f &&
        isfinite(pll.damping) && pll.damping > 0.0f &&
        isfinite(pll.speed_filter_hz) && pll.speed_filter_hz >= 0.0f;
}

bool flux_init(FluxState *state, const FluxConfig *config)
{
    if (state == NULL) return false;
    FluxConfig requested = {0};
    if (config != NULL) requested = *config;
    *state = (FluxState){0};
    if (!flux_validate_config(&requested)) return false;
    state->config = requested;
    state->drift_wc = 6.2831853f * requested.drift_cutoff_hz;
    if (!pll_init(&state->pll, &requested.pll, requested.fs)) return false;
    if (!angle_tracker_init(&state->angle, requested.speed_filter_hz, requested.fs)) return false;
    state->configured = true;
    return true;
}

void flux_reset(FluxState *state)
{
    if (state == NULL) return;
    state->stator_flux = (Ab){0};
    state->rotor_flux = (Ab){0};
    state->flux = 0.0f;
    state->target_flux = 0.0f;
    pll_reset(&state->pll);
    angle_tracker_reset(&state->angle);
    state->above_floor_s = 0.0f;
    state->elec_theta = 0.0f;
    state->elec_omega = 0.0f;
    state->valid = false;
}

static bool flux_valid_output(FluxState *state)
{
    const FluxConfig *config = &state->config;
    const bool tracked = isfinite(state->elec_theta) && isfinite(state->elec_omega);
    if (!tracked || state->flux <= config->signal_floor) {
        state->above_floor_s = 0.0f;
        state->valid = false;
        return false;
    }
    state->above_floor_s += 1.0f / config->fs;
    if (state->above_floor_s >= config->valid_time_s) state->valid = true;
    return state->valid;
}

bool flux_step(FluxState *state, Ab current, Ab voltage, FluxOutput *out)
{
    if (out != NULL) *out = (FluxOutput){0};
    if (state == NULL || out == NULL || !state->configured) return false;
    const FluxConfig *config = &state->config;
    const float dt = 1.0f / config->fs;
    if (!isfinite(current.a) || !isfinite(current.b) || !isfinite(voltage.a) || !isfinite(voltage.b)) {
        state->above_floor_s = 0.0f;
        state->valid = false;
        out->stator_flux = state->stator_flux;
        out->rotor_flux = state->rotor_flux;
        out->flux = state->flux;
        out->elec_theta = state->elec_theta;
        out->elec_omega = state->elec_omega;
        return true;
    }
    const float rotor_magnitude = hypotf(state->rotor_flux.a, state->rotor_flux.b);
    Ab correction = {0};
    const float i_d = current.a * cosf(state->pll.theta) + current.b * sinf(state->pll.theta);
    state->target_flux = config->motor.psi_f + (config->motor.ld - config->motor.lq) * i_d;
    if (state->target_flux < OBSERVER_FLUX_MIN_MAGNITUDE) state->target_flux = OBSERVER_FLUX_MIN_MAGNITUDE;
    if (rotor_magnitude > OBSERVER_FLUX_MIN_MAGNITUDE) {
        const float gain = state->drift_wc * (state->target_flux - rotor_magnitude) / rotor_magnitude;
        correction.a = gain * state->rotor_flux.a;
        correction.b = gain * state->rotor_flux.b;
    }
    state->stator_flux.a += (voltage.a - config->motor.rs * current.a + correction.a) / config->fs;
    state->stator_flux.b += (voltage.b - config->motor.rs * current.b + correction.b) / config->fs;
    state->rotor_flux.a = state->stator_flux.a - config->motor.lq * current.a;
    state->rotor_flux.b = state->stator_flux.b - config->motor.lq * current.b;
    state->flux = hypotf(state->rotor_flux.a, state->rotor_flux.b);
    if (config->extraction == OBSERVER_EXTRACTION_PLL) {
        if (state->flux > OBSERVER_FLUX_MIN_MAGNITUDE) {
            const Ab unit_flux = {.a = state->rotor_flux.a / state->flux, .b = state->rotor_flux.b / state->flux};
            pll_step_ab(&state->pll, unit_flux);
        }
        state->elec_omega = state->pll.lpf_omega;
        state->elec_theta = wrap_tau(state->pll.theta);
    } else {
        angle_tracker_step(&state->angle, atan2f(state->rotor_flux.b, state->rotor_flux.a), dt);
        state->elec_theta = state->angle.theta;
        state->elec_omega = state->angle.omega;
    }
    out->stator_flux = state->stator_flux;
    out->rotor_flux = state->rotor_flux;
    out->flux = state->flux;
    out->elec_theta = state->elec_theta;
    out->elec_omega = state->elec_omega;
    out->valid = flux_valid_output(state);
    return true;
}

static bool flux_driver_init(ObserverCore *core, const SmoConfig *smo, const FluxConfig *flux)
{
    (void)smo;
    return core != NULL && flux_init(&core->flux, flux);
}

static void flux_driver_reset(ObserverCore *core)
{
    flux_reset(&core->flux);
}

static bool flux_driver_step(ObserverCore *core, Ab current, Ab voltage, ObserverEstimate *out)
{
    FluxOutput result;
    if (!flux_step(&core->flux, current, voltage, &result)) return false;
    if (out != NULL) {
        out->elec_theta = result.elec_theta;
        out->elec_omega = result.elec_omega;
        out->valid = result.valid;
    }
    return true;
}

const ObserverDriver flux_driver = {
    .model = OBSERVER_MODEL_FLUX,
    .init = flux_driver_init,
    .reset = flux_driver_reset,
    .step = flux_driver_step,
};
