#include "flux_observer.h"
#include "observer_math.h"
#include <stddef.h>
#include <string.h>

COLD_FUNC bool flux_observer_validate(const FluxObserverConfig *config) {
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
        return isfinite(config->velocity_filter_hz) && config->velocity_filter_hz > 0;
    return false;
}

COLD_FUNC void flux_observer_reset(FluxObserverState *state) {
    if (state)
        memset(state, 0, sizeof(*state));
}

static bool flux_config_equal(const FluxObserverConfig *a, const FluxObserverConfig *b) {
    return a->resistance_ohm == b->resistance_ohm && a->inductance_d_h == b->inductance_d_h &&
           a->inductance_q_h == b->inductance_q_h && a->magnet_flux_wb == b->magnet_flux_wb &&
           a->drift_cutoff_hz == b->drift_cutoff_hz && a->pll_bandwidth_hz == b->pll_bandwidth_hz &&
           a->velocity_filter_hz == b->velocity_filter_hz &&
           a->signal_floor_wb == b->signal_floor_wb && a->valid_time_us == b->valid_time_us &&
           a->extraction == b->extraction;
}

COLD_FUNC bool flux_observer_seed(const FluxObserverConfig *config,
                                  FluxObserverState *state,
                                  float alpha_a,
                                  float beta_a,
                                  float angle_rad) {
    if (!state)
        return false;
    const bool config_cached =
        config && state->configuration_valid &&
        (config == &state->configuration || flux_config_equal(config, &state->configuration));
    if (config_cached)
        memset(state, 0, offsetof(FluxObserverState, configuration_valid));
    else
        flux_observer_reset(state);
    if ((!config_cached && !flux_observer_validate(config)) || !isfinite(alpha_a) ||
        !isfinite(beta_a) || !isfinite(angle_rad)) {
        if (config_cached)
            flux_observer_reset(state);
        return false;
    }
    angle_rad = observer_wrap_angle(angle_rad);
    float sine, cosine;
    angle_sincos(angle_rad, &sine, &cosine);
    const float id_a = cosine * alpha_a + sine * beta_a;
    const float active =
        config->magnet_flux_wb + (config->inductance_d_h - config->inductance_q_h) * id_a;
    if (!isfinite(active) || active <= config->signal_floor_wb) {
        if (config_cached)
            flux_observer_reset(state);
        return false;
    }
    state->stator_alpha_wb = config->inductance_q_h * alpha_a + active * cosine;
    state->stator_beta_wb = config->inductance_q_h * beta_a + active * sine;
    if (!isfinite(state->stator_alpha_wb) || !isfinite(state->stator_beta_wb)) {
        flux_observer_reset(state);
        return false;
    }
    state->previous_alpha_a = alpha_a;
    state->previous_beta_a = beta_a;
    state->previous_angle_rad = state->angle_rad = angle_rad;
    state->magnitude_mean_wb = active;
    state->initialized = state->have_angle = true;
    if (!config_cached) {
        state->configuration = *config;
        state->configuration_valid = true;
    }
    return true;
}

COLD_FUNC static bool invalid(FluxObserverState *state, FluxObserverOutput *output) {
    flux_observer_reset(state);
    if (output)
        *output = (FluxObserverOutput){0};
    return false;
}

FAST_FUNC bool flux_observer_step(const FluxObserverConfig *config,
                                  FluxObserverState *state,
                                  const FluxObserverInput *input,
                                  FluxObserverOutput *output) {
    if (!state || !output || !config || !input || !isfinite(input->current_alpha_a) ||
        !isfinite(input->current_beta_a) || !isfinite(input->voltage_alpha_v) ||
        !isfinite(input->voltage_beta_v) || !input->elapsed_us || input->elapsed_us > 1000000u)
        return invalid(state, output);
    if (!state->configuration_valid ||
        (config != &state->configuration && !flux_config_equal(config, &state->configuration))) {
        if (!flux_observer_validate(config))
            return invalid(state, output);
        state->configuration = *config;
        state->configuration_valid = true;
        state->coefficients_period_us = 0;
    }
    const float dt = (float)input->elapsed_us * 1e-6f;
    if (state->coefficients_period_us != input->elapsed_us) {
        const float drift = MATH_TAU * config->drift_cutoff_hz;
        const float bandwidth =
            MATH_TAU * (config->extraction == FLUX_EXTRACTION_PLL ? config->pll_bandwidth_hz
                                                                  : config->velocity_filter_hz);
        if (drift * dt > 0.2f || bandwidth * dt > 0.25f)
            return invalid(state, output);
        state->inverse_dt = 1 / dt;
        state->inductance_step = config->inductance_q_h / dt;
        state->drift_step = drift * dt;
        state->drift_weight = -observer_decay_delta(-state->drift_step);
        state->velocity_weight = -observer_decay_delta(-bandwidth * dt);
        state->pll_kp = 2 * bandwidth * dt;
        state->pll_ki = bandwidth * bandwidth * dt;
        state->minimum_velocity_rad_s = drift * 0.25f;
        state->minimum_emf_v = drift * config->signal_floor_wb;
        state->coefficients_period_us = input->elapsed_us;
    }
    if (!state->initialized) {
        state->previous_alpha_a = input->current_alpha_a;
        state->previous_beta_a = input->current_beta_a;
        state->stator_alpha_wb = config->inductance_q_h * input->current_alpha_a;
        state->stator_beta_wb = config->inductance_q_h * input->current_beta_a;
        state->bias_alpha_v = 0.0f;
        state->bias_beta_v = 0.0f;
        state->magnitude_mean_wb = config->magnet_flux_wb;
        state->initialized = true;
    }
    const float voltage_alpha =
        input->voltage_alpha_v -
        config->resistance_ohm * (input->current_alpha_a + state->previous_alpha_a) * 0.5f -
        state->bias_alpha_v;
    const float voltage_beta =
        input->voltage_beta_v -
        config->resistance_ohm * (input->current_beta_a + state->previous_beta_a) * 0.5f -
        state->bias_beta_v;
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
    const float mag_sq = alpha * alpha + beta * beta;
    const float magnitude = sqrtf(mag_sq);
    if (!isfinite(magnitude) || !isfinite(emf_alpha) || !isfinite(emf_beta))
        return invalid(state, output);
    const float angle = magnitude > 0 ? observer_atan2(beta, alpha) : state->angle_rad;
    const float delta_l = config->inductance_d_h - config->inductance_q_h;
    float active = config->magnet_flux_wb;
    if (delta_l != 0.0f) {
        float id_a;
        if (magnitude > 0.0f) {
            id_a = (alpha * input->current_alpha_a + beta * input->current_beta_a) / magnitude;
        } else {
            float sine, cosine;
            angle_sincos(angle, &sine, &cosine);
            id_a = cosine * input->current_alpha_a + sine * input->current_beta_a;
        }
        active += delta_l * id_a;
    }
    if (!isfinite(active) || active <= config->signal_floor_wb)
        return invalid(state, output);
    const float vel_abs = fabsf(state->velocity_rad_s);
    if (state->magnitude_mean_wb <= 0.0f || !isfinite(state->magnitude_mean_wb))
        state->magnitude_mean_wb = active;
    const float mag_ref_min_ratio = 0.60f;
    const float mag_ref_max_ratio = 1.40f;
    const float mag_track_max_weight = 0.05f;
    const float mag_track_vel_gain = 0.06f;
    const float ecc_error_limit = 1.5f;
    const float anchor_max_gain = 0.10f;
    const float anchor_vel_gain = 0.22f;
    const float center_max_gain = 0.16f;
    const float center_vel_gain = 0.50f;
    const float correction_limit = 0.24f;
    const float mag_w =
        fminf(mag_track_max_weight, state->drift_step + mag_track_vel_gain * vel_abs * dt);
    if (magnitude >= config->signal_floor_wb * 0.5f)
        state->magnitude_mean_wb += mag_w * (magnitude - state->magnitude_mean_wb);
    const float ref_mag = fmaxf(active * mag_ref_min_ratio,
                                fminf(active * mag_ref_max_ratio, state->magnitude_mean_wb));
    const float ratio_sq = mag_sq / (active * active);
    const float ecc_ratio_sq = mag_sq / (ref_mag * ref_mag);
    const float ecc_err = fmaxf(-ecc_error_limit, fminf(ecc_error_limit, 1.0f - ecc_ratio_sq));
    const float anchor_gain =
        fmaxf(state->drift_step, fminf(anchor_max_gain, anchor_vel_gain * vel_abs * dt));
    const float center_gain = fminf(center_max_gain, center_vel_gain * vel_abs * dt);
    const float correction =
        fmaxf(-correction_limit,
              fminf(correction_limit, anchor_gain * (1.0f - ratio_sq) + center_gain * ecc_err));
    state->stator_alpha_wb += correction * alpha;
    state->stator_beta_wb += correction * beta;
    const float bias_gate = fminf(1.0f, fmaxf(0.0f, (vel_abs - 20.0f) * 0.025f));
    if (bias_gate > 0.0f && magnitude >= config->signal_floor_wb) {
        const float vel_eff = fminf(vel_abs, 600.0f);
        const float bias_ki = bias_gate * 0.022f * vel_eff * vel_eff * dt;
        const float bias_lim = fmaxf(0.35f, fminf(2.5f, 0.45f * active * vel_abs));
        state->bias_alpha_v =
            fmaxf(-bias_lim, fminf(bias_lim, state->bias_alpha_v - bias_ki * ecc_err * alpha));
        state->bias_beta_v =
            fmaxf(-bias_lim, fminf(bias_lim, state->bias_beta_v - bias_ki * ecc_err * beta));
    } else if (vel_abs < 10.0f) {
        const float leak = fmaxf(0.0f, 1.0f - 0.5f * dt);
        state->bias_alpha_v *= leak;
        state->bias_beta_v *= leak;
    }
    state->emf_v +=
        (sqrtf(emf_alpha * emf_alpha + emf_beta * emf_beta) - state->emf_v) * state->drift_weight;
    float phase_error = 0;
    if (!state->have_angle) {
        state->angle_rad = observer_wrap_angle(angle);
        state->have_angle = magnitude >= config->signal_floor_wb;
    } else if (config->extraction == FLUX_EXTRACTION_PLL) {
        const float predicted = observer_wrap_angle(state->angle_rad + state->velocity_rad_s * dt);
        phase_error = angle_wrap_signed(angle - predicted);
        state->velocity_rad_s += state->pll_ki * phase_error;
        state->angle_rad = observer_wrap_angle(predicted + state->pll_kp * phase_error);
    } else {
        const float velocity =
            angle_wrap_signed(angle - state->previous_angle_rad) * state->inverse_dt;
        state->velocity_rad_s += (velocity - state->velocity_rad_s) * state->velocity_weight;
        state->angle_rad = observer_wrap_angle(angle);
    }
    state->previous_angle_rad = angle;
    if (!isfinite(state->angle_rad) || !isfinite(state->velocity_rad_s) ||
        !isfinite(state->emf_v) || !isfinite(state->bias_alpha_v) || !isfinite(state->bias_beta_v))
        return invalid(state, output);
    const float qualified_min_ratio_sq = 0.55f * 0.55f;
    const float qualified_max_ratio_sq = 1.45f * 1.45f;
    const bool qualified = magnitude >= config->signal_floor_wb &&
                           ratio_sq >= qualified_min_ratio_sq &&
                           ratio_sq <= qualified_max_ratio_sq && fabsf(phase_error) <= 0.75f &&
                           fabsf(state->velocity_rad_s) > state->minimum_velocity_rad_s &&
                           state->emf_v > state->minimum_emf_v;
    const uint32_t lock_step_us =
        !qualified ? input->elapsed_us
        : (fabsf(state->velocity_rad_s) > 180.0f && fabsf(phase_error) <= 0.45f &&
           state->emf_v > state->minimum_emf_v * 3.0f)
            ? input->elapsed_us * 8u
        : (fabsf(state->velocity_rad_s) > 80.0f && fabsf(phase_error) <= 0.55f &&
           state->emf_v > state->minimum_emf_v * 2.0f)
            ? input->elapsed_us * 4u
            : input->elapsed_us;
    output->angle_rad = state->angle_rad;
    output->velocity_rad_s = state->velocity_rad_s;
    output->magnitude_wb = magnitude;
    output->valid = observer_qualified(qualified,
                                       lock_step_us,
                                       config->valid_time_us,
                                       &state->valid_elapsed_us,
                                       &state->invalid_elapsed_us);
    return true;
}
