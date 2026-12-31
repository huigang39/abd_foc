#include "sliding_mode_observer.h"
#include "observer_math.h"
#include <stddef.h>
#include <string.h>

COLD_FUNC bool sliding_mode_observer_validate(const SlidingModeObserverConfig *config) {
    return config && isfinite(config->resistance_ohm) && config->resistance_ohm >= 0 &&
           isfinite(config->inductance_d_h) && config->inductance_d_h > 0 &&
           isfinite(config->inductance_q_h) && config->inductance_q_h > 0 &&
           isfinite(config->gain_v) && config->gain_v > 0 && isfinite(config->boundary_a) &&
           config->boundary_a > 0 && isfinite(config->emf_filter_hz) && config->emf_filter_hz > 0 &&
           isfinite(config->signal_floor_v) && config->signal_floor_v > 0 &&
           config->signal_floor_v < config->gain_v && config->valid_time_us <= 10000000u &&
           ((config->extraction == 0 && isfinite(config->pll_bandwidth_hz) &&
             config->pll_bandwidth_hz > 0) ||
            (config->extraction == 1 && isfinite(config->velocity_filter_hz) &&
             config->velocity_filter_hz > 0));
}

COLD_FUNC void sliding_mode_observer_reset(SlidingModeObserverState *state) {
    if (state)
        memset(state, 0, sizeof(*state));
}

static bool smo_config_equal(const SlidingModeObserverConfig *a,
                             const SlidingModeObserverConfig *b) {
    return a->resistance_ohm == b->resistance_ohm && a->inductance_d_h == b->inductance_d_h &&
           a->inductance_q_h == b->inductance_q_h && a->gain_v == b->gain_v &&
           a->boundary_a == b->boundary_a && a->emf_filter_hz == b->emf_filter_hz &&
           a->pll_bandwidth_hz == b->pll_bandwidth_hz &&
           a->velocity_filter_hz == b->velocity_filter_hz &&
           a->signal_floor_v == b->signal_floor_v && a->valid_time_us == b->valid_time_us &&
           a->extraction == b->extraction;
}

COLD_FUNC bool sliding_mode_observer_seed(const SlidingModeObserverConfig *config,
                                          SlidingModeObserverState *state,
                                          float alpha_a,
                                          float beta_a,
                                          float angle_rad,
                                          float velocity_rad_s) {
    if (!state)
        return false;
    const bool config_cached =
        config && state->configuration_valid &&
        (config == &state->configuration || smo_config_equal(config, &state->configuration));
    if (config_cached)
        memset(state, 0, offsetof(SlidingModeObserverState, configuration_valid));
    else
        sliding_mode_observer_reset(state);
    if ((!config_cached && !sliding_mode_observer_validate(config)) || !isfinite(alpha_a) ||
        !isfinite(beta_a) || !isfinite(angle_rad) || !isfinite(velocity_rad_s)) {
        if (config_cached)
            sliding_mode_observer_reset(state);
        return false;
    }
    state->current_alpha_a = state->previous_alpha_a = alpha_a;
    state->current_beta_a = state->previous_beta_a = beta_a;
    state->angle_rad = state->previous_angle_rad = observer_wrap_angle(angle_rad);
    state->velocity_rad_s = velocity_rad_s;
    state->direction = velocity_rad_s < 0 ? -1 : 1;
    state->initialized = true;
    if (!config_cached) {
        state->configuration = *config;
        state->configuration_valid = true;
    }
    return true;
}

COLD_FUNC static bool invalid(SlidingModeObserverState *state, SlidingModeObserverOutput *output) {
    sliding_mode_observer_reset(state);
    if (output)
        *output = (SlidingModeObserverOutput){0};
    return false;
}

FAST_FUNC bool sliding_mode_observer_step(const SlidingModeObserverConfig *config,
                                          SlidingModeObserverState *state,
                                          const SlidingModeObserverInput *input,
                                          SlidingModeObserverOutput *output) {
    if (!state || !output || !config || !input || !isfinite(input->current_alpha_a) ||
        !isfinite(input->current_beta_a) || !isfinite(input->voltage_alpha_v) ||
        !isfinite(input->voltage_beta_v) || !input->elapsed_us || input->elapsed_us > 1000000u)
        return invalid(state, output);
    if (!state->configuration_valid ||
        (config != &state->configuration && !smo_config_equal(config, &state->configuration))) {
        if (!sliding_mode_observer_validate(config))
            return invalid(state, output);
        state->configuration = *config;
        state->configuration_valid = true;
        state->coefficients_period_us = 0;
    }
    const float dt = input->elapsed_us * 1e-6f;
    if (!state->initialized &&
        !sliding_mode_observer_seed(
            config, state, input->current_alpha_a, input->current_beta_a, 0, 0))
        return invalid(state, output);
    if (state->coefficients_period_us != input->elapsed_us) {
        const float filter = MATH_TAU * config->emf_filter_hz;
        const float bandwidth = MATH_TAU * (config->extraction == 0 ? config->pll_bandwidth_hz
                                                                    : config->velocity_filter_hz);
        if (filter * dt > 1 || bandwidth * dt > 0.25f)
            return invalid(state, output);
        const float delta =
            observer_decay_delta(-config->resistance_ohm * dt / config->inductance_d_h);
        state->model_decay = 1 + delta;
        state->model_response = config->resistance_ohm > 1e-6f ? -delta / config->resistance_ohm
                                                               : dt / config->inductance_d_h;
        state->correction_scale = 1 / (config->boundary_a / config->gain_v + state->model_response);
        state->filter_weight = -observer_decay_delta(-filter * dt);
        state->velocity_weight = -observer_decay_delta(-bandwidth * dt);
        state->pll_kp = 2 * bandwidth * dt;
        state->pll_ki = bandwidth * bandwidth * dt;
        state->inverse_dt = 1.0f / dt;
        state->coefficients_period_us = input->elapsed_us;
    }
    const float decay = state->model_decay;
    const float response = state->model_response;
    const float saliency =
        state->velocity_rad_s * (config->inductance_d_h - config->inductance_q_h);
    const float alpha =
        decay * state->current_alpha_a +
        response * (input->voltage_alpha_v +
                    saliency * (input->current_beta_a + state->previous_beta_a) * 0.5f);
    const float beta =
        decay * state->current_beta_a +
        response * (input->voltage_beta_v -
                    saliency * (input->current_alpha_a + state->previous_alpha_a) * 0.5f);
    const float za =
        fmaxf(-config->gain_v,
              fminf(config->gain_v, (alpha - input->current_alpha_a) * state->correction_scale));
    const float zb =
        fmaxf(-config->gain_v,
              fminf(config->gain_v, (beta - input->current_beta_a) * state->correction_scale));
    state->current_alpha_a = alpha - response * za;
    state->current_beta_a = beta - response * zb;
    state->previous_alpha_a = input->current_alpha_a;
    state->previous_beta_a = input->current_beta_a;
    const float weight = state->filter_weight;
    state->emf_alpha_v += weight * (za - state->emf_alpha_v);
    state->emf_beta_v += weight * (zb - state->emf_beta_v);
    const float magnitude =
        sqrtf(state->emf_alpha_v * state->emf_alpha_v + state->emf_beta_v * state->emf_beta_v);
    if (!isfinite(magnitude) || !isfinite(state->current_alpha_a) ||
        !isfinite(state->current_beta_a))
        return invalid(state, output);
    const float advance = state->velocity_rad_s * dt;
    float sine, cosine;
    if (fabsf(advance) <= 0.25f) {
        const float squared = advance * advance;
        sine = advance * (1 + squared * (-1.0f / 6 + squared / 120));
        cosine = 1 + squared * (-0.5f + squared * (1.0f / 24 - squared / 720));
    } else {
        angle_sincos(advance, &sine, &cosine);
    }
    const float phase_x = 1 - (1 - weight) * cosine;
    const float phase_y = (1 - weight) * sine;
    const float angle = observer_wrap_angle(
        observer_atan2(
            state->direction * (state->emf_beta_v * phase_y - state->emf_alpha_v * phase_x),
            state->direction * (state->emf_beta_v * phase_x + state->emf_alpha_v * phase_y)) +
        0.5f * advance);
    float phase_error = 0;
    if (!state->have_angle) {
        state->angle_rad = angle;
        state->have_angle = magnitude >= config->signal_floor_v;
    } else if (config->extraction == 0) {
        const float predicted = observer_wrap_angle(state->angle_rad + advance);
        phase_error = angle_wrap_signed(angle - predicted);
        state->velocity_rad_s += state->pll_ki * phase_error;
        state->angle_rad = observer_wrap_angle(predicted + state->pll_kp * phase_error);
    } else {
        const float velocity =
            angle_wrap_signed(angle - state->previous_angle_rad) * state->inverse_dt;
        state->velocity_rad_s += (velocity - state->velocity_rad_s) * state->velocity_weight;
        state->angle_rad = angle;
    }
    state->previous_angle_rad = angle;
    if (!isfinite(state->angle_rad) || !isfinite(state->velocity_rad_s))
        return invalid(state, output);
    if (magnitude >= config->signal_floor_v && state->velocity_rad_s * state->direction < -2.0f &&
        fabsf(phase_error) < 0.85f) {
        state->direction_elapsed_us += input->elapsed_us;
        const uint32_t flip_us = fabsf(state->velocity_rad_s) > 80.0f ? 8000u : 20000u;
        if (state->direction_elapsed_us >= flip_us) {
            state->direction = -state->direction;
            state->angle_rad = observer_wrap_angle(state->angle_rad + MATH_PI);
            state->previous_angle_rad = observer_wrap_angle(state->previous_angle_rad + MATH_PI);
            state->valid_elapsed_us = state->invalid_elapsed_us = state->direction_elapsed_us = 0;
        }
    } else if (magnitude < config->signal_floor_v) {
        state->direction_elapsed_us = 0;
    } else if (state->direction_elapsed_us > input->elapsed_us) {
        state->direction_elapsed_us -= input->elapsed_us;
    } else {
        state->direction_elapsed_us = 0;
    }
    const bool qualified =
        magnitude >= config->signal_floor_v && magnitude < config->gain_v * 0.95f &&
        fabsf(phase_error) < 0.45f && state->velocity_rad_s * state->direction > 0 &&
        fabsf(state->current_alpha_a - input->current_alpha_a) < config->boundary_a * 1.25f &&
        fabsf(state->current_beta_a - input->current_beta_a) < config->boundary_a * 1.25f;
    const uint32_t lock_step_us =
        !qualified ? input->elapsed_us
        : (fabsf(state->velocity_rad_s) > 180.0f && fabsf(phase_error) < 0.30f &&
           magnitude >= config->signal_floor_v * 3.0f)
            ? input->elapsed_us * 8u
        : (fabsf(state->velocity_rad_s) > 80.0f && fabsf(phase_error) < 0.35f &&
           magnitude >= config->signal_floor_v * 2.0f)
            ? input->elapsed_us * 4u
            : input->elapsed_us;
    const bool valid = observer_qualified(qualified,
                                          lock_step_us,
                                          config->valid_time_us,
                                          &state->valid_elapsed_us,
                                          &state->invalid_elapsed_us);
    *output =
        (SlidingModeObserverOutput){state->angle_rad, state->velocity_rad_s, magnitude, valid};
    return true;
}
