#include "flux_observer.h"
#include "observer_math.h"
#include <string.h>

static const float tau = 6.28318530717958647692f;

bool flux_observer_validate(const FluxObserverConfig *config) {
    if (!config || !isfinite(config->resistance_ohm) || config->resistance_ohm < 0 ||
        !isfinite(config->inductance_d_h) || config->inductance_d_h <= 0 ||
        !isfinite(config->inductance_q_h) || config->inductance_q_h <= 0 ||
        !isfinite(config->magnet_flux_wb) || config->magnet_flux_wb <= 0 ||
        !isfinite(config->drift_cutoff_hz) || config->drift_cutoff_hz <= 0 ||
        !isfinite(config->signal_floor_wb) || config->signal_floor_wb <= 0 ||
        config->signal_floor_wb >= config->magnet_flux_wb || config->valid_time_us > 10000000u)
        return false;
    if (config->extraction == FLUX_EXTRACTION_PLL)
        return isfinite(config->pll_bandwidth_hz) && config->pll_bandwidth_hz > 0;
    if (config->extraction == FLUX_EXTRACTION_ATAN2)
        return isfinite(config->speed_filter_hz) && config->speed_filter_hz > 0;
    return false;
}

void flux_observer_reset(FluxObserverState *state) {
    if (state)
        memset(state, 0, sizeof(*state));
}

bool flux_observer_seed(const FluxObserverConfig *config,
                        FluxObserverState *state,
                        float alpha_a,
                        float beta_a,
                        float angle_rad) {
    if (!state)
        return false;
    flux_observer_reset(state);
    if (!flux_observer_validate(config) || !isfinite(alpha_a) || !isfinite(beta_a) ||
        !isfinite(angle_rad))
        return false;
    angle_rad = observer_wrap_angle(angle_rad);
    const float cosine = cosf(angle_rad), sine = sinf(angle_rad);
    const float id_a = cosine * alpha_a + sine * beta_a;
    const float active =
        config->magnet_flux_wb + (config->inductance_d_h - config->inductance_q_h) * id_a;
    if (!isfinite(active) || active <= config->signal_floor_wb)
        return false;
    state->stator_alpha_wb = config->inductance_q_h * alpha_a + active * cosine;
    state->stator_beta_wb = config->inductance_q_h * beta_a + active * sine;
    if (!isfinite(state->stator_alpha_wb) || !isfinite(state->stator_beta_wb)) {
        flux_observer_reset(state);
        return false;
    }
    state->previous_alpha_a = alpha_a;
    state->previous_beta_a = beta_a;
    state->previous_angle_rad = state->angle_rad = angle_rad;
    state->initialized = state->have_angle = true;
    state->configuration = *config;
    state->configuration_valid = true;
    return true;
}

static bool invalid(FluxObserverState *state, FluxObserverOutput *output) {
    flux_observer_reset(state);
    if (output)
        *output = (FluxObserverOutput){0};
    return false;
}

bool flux_observer_step(const FluxObserverConfig *config,
                        FluxObserverState *state,
                        const FluxObserverInput *input,
                        FluxObserverOutput *output) {
    if (!state || !output || !config || !input || !isfinite(input->current_alpha_a) ||
        !isfinite(input->current_beta_a) || !isfinite(input->voltage_alpha_v) ||
        !isfinite(input->voltage_beta_v) || !input->elapsed_us || input->elapsed_us > 1000000u)
        return invalid(state, output);
    if (!state->configuration_valid || memcmp(config, &state->configuration, sizeof(*config))) {
        if (!flux_observer_validate(config))
            return invalid(state, output);
        state->configuration = *config;
        state->configuration_valid = true;
        state->coefficients_period_us = 0;
    }
    const float dt = (float)input->elapsed_us * 1e-6f;
    if (state->coefficients_period_us != input->elapsed_us) {
        const float drift = tau * config->drift_cutoff_hz;
        const float bandwidth =
            tau * (config->extraction == FLUX_EXTRACTION_PLL ? config->pll_bandwidth_hz
                                                             : config->speed_filter_hz);
        if (drift * dt > 0.2f || bandwidth * dt > 0.25f)
            return invalid(state, output);
        state->inverse_dt = 1 / dt;
        state->inductance_step = config->inductance_q_h / dt;
        state->drift_step = drift * dt;
        state->drift_weight = -observer_decay_delta(-state->drift_step);
        state->speed_weight = -observer_decay_delta(-bandwidth * dt);
        state->pll_kp = 2 * bandwidth * dt;
        state->pll_ki = bandwidth * bandwidth * dt;
        state->minimum_speed_rad_s = drift * 0.25f;
        state->minimum_emf_v = drift * config->signal_floor_wb;
        state->coefficients_period_us = input->elapsed_us;
    }
    if (!state->initialized) {
        state->previous_alpha_a = input->current_alpha_a;
        state->previous_beta_a = input->current_beta_a;
        state->stator_alpha_wb = config->inductance_q_h * input->current_alpha_a;
        state->stator_beta_wb = config->inductance_q_h * input->current_beta_a;
        state->initialized = true;
    }
    const float voltage_alpha =
        input->voltage_alpha_v -
        config->resistance_ohm * (input->current_alpha_a + state->previous_alpha_a) * 0.5f;
    const float voltage_beta =
        input->voltage_beta_v -
        config->resistance_ohm * (input->current_beta_a + state->previous_beta_a) * 0.5f;
    const float emf_alpha =
        voltage_alpha - state->inductance_step * (input->current_alpha_a - state->previous_alpha_a);
    const float emf_beta =
        voltage_beta - state->inductance_step * (input->current_beta_a - state->previous_beta_a);
    state->stator_alpha_wb += voltage_alpha * dt;
    state->stator_beta_wb += voltage_beta * dt;
    state->previous_alpha_a = input->current_alpha_a;
    state->previous_beta_a = input->current_beta_a;
    const float alpha = state->stator_alpha_wb - config->inductance_q_h * input->current_alpha_a;
    const float beta = state->stator_beta_wb - config->inductance_q_h * input->current_beta_a;
    const float magnitude = sqrtf(alpha * alpha + beta * beta);
    if (!isfinite(magnitude) || !isfinite(emf_alpha) || !isfinite(emf_beta))
        return invalid(state, output);
    const float angle = magnitude > 0 ? observer_atan2(beta, alpha) : state->angle_rad;
    const float id_a =
        magnitude > 0 ? (alpha * input->current_alpha_a + beta * input->current_beta_a) / magnitude
                      : cosf(angle) * input->current_alpha_a + sinf(angle) * input->current_beta_a;
    const float active =
        config->magnet_flux_wb + (config->inductance_d_h - config->inductance_q_h) * id_a;
    if (!isfinite(active) || active <= config->signal_floor_wb)
        return invalid(state, output);
    const float ratio = magnitude / active;
    const float drift_gain =
        fmaxf(state->drift_step, fminf(0.15f, 0.10f * fabsf(state->speed_rad_s) * dt));
    const float correction = fmaxf(-0.2f, fminf(0.2f, drift_gain * (1.0f - ratio * ratio)));
    state->stator_alpha_wb += correction * alpha;
    state->stator_beta_wb += correction * beta;
    state->emf_v +=
        (sqrtf(emf_alpha * emf_alpha + emf_beta * emf_beta) - state->emf_v) * state->drift_weight;
    float phase_error = 0;
    if (!state->have_angle) {
        state->angle_rad = observer_wrap_angle(angle);
        state->have_angle = magnitude >= config->signal_floor_wb;
    } else if (config->extraction == FLUX_EXTRACTION_PLL) {
        const float predicted = observer_wrap_angle(state->angle_rad + state->speed_rad_s * dt);
        phase_error = observer_angle_difference(angle - predicted);
        state->speed_rad_s += state->pll_ki * phase_error;
        state->angle_rad = observer_wrap_angle(predicted + state->pll_kp * phase_error);
    } else {
        const float speed =
            observer_angle_difference(angle - state->previous_angle_rad) * state->inverse_dt;
        state->speed_rad_s += (speed - state->speed_rad_s) * state->speed_weight;
        state->angle_rad = observer_wrap_angle(angle);
    }
    state->previous_angle_rad = angle;
    if (!isfinite(state->angle_rad) || !isfinite(state->speed_rad_s) || !isfinite(state->emf_v))
        return invalid(state, output);
    const bool qualified = magnitude >= config->signal_floor_wb && ratio >= 0.65f &&
                           ratio <= 1.35f && fabsf(phase_error) <= 0.75f &&
                           fabsf(state->speed_rad_s) > state->minimum_speed_rad_s &&
                           state->emf_v > state->minimum_emf_v;
    const uint32_t lock_step_us =
        !qualified ? input->elapsed_us
        : (fabsf(state->speed_rad_s) > 250.0f && state->emf_v > state->minimum_emf_v * 3.0f)
            ? input->elapsed_us * 8u
        : (fabsf(state->speed_rad_s) > 120.0f && fabsf(phase_error) <= 0.65f &&
           state->emf_v > state->minimum_emf_v * 2.0f)
            ? input->elapsed_us * 4u
            : input->elapsed_us;
    output->angle_rad = state->angle_rad;
    output->speed_rad_s = state->speed_rad_s;
    output->magnitude_wb = magnitude;
    output->valid = observer_qualified(qualified,
                                       lock_step_us,
                                       config->valid_time_us,
                                       &state->valid_elapsed_us,
                                       &state->invalid_elapsed_us);
    return true;
}
