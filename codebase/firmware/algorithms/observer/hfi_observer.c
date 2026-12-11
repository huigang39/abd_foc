#include "hfi_observer.h"
#include "observer_math.h"
#include <string.h>

static const float tau = 6.283185307179586f;

bool hfi_observer_validate(const HfiObserverConfig *config, float period_s) {
    return config && isfinite(period_s) && period_s > 0 &&
        isfinite(config->frequency_hz) && config->frequency_hz >= 500 &&
        config->frequency_hz * period_s <= 0.125f &&
        isfinite(config->voltage_v) && config->voltage_v > 0 &&
        isfinite(config->bandwidth_hz) && config->bandwidth_hz >= 1 &&
        config->bandwidth_hz < config->frequency_hz * 0.1f &&
        isfinite(config->signal_floor_a) && config->signal_floor_a > 0 &&
        isfinite(config->polarity_current_a) && config->polarity_current_a > 0 &&
        isfinite(config->polarity_contrast) && config->polarity_contrast >= 0.02f &&
        config->polarity_contrast <= 0.5f && config->lock_us >= 50000u &&
        config->timeout_us >= 1000000u && config->timeout_us <= 10000000u;
}

bool hfi_observer_step(const HfiObserverConfig *config, HfiObserverState *state,
                      float alpha_a, float beta_a, uint32_t elapsed_us, HfiObserverOutput *output) {
    if (!state || !output) return false;
    *output = (HfiObserverOutput){0};
    const float dt = elapsed_us * 1e-6f;
    if (!config || !elapsed_us || elapsed_us > 1000000u ||
        config->frequency_hz * dt > 0.125f || !isfinite(alpha_a) || !isfinite(beta_a))
        return false;
    if (!state->configuration_valid || memcmp(config, &state->configuration, sizeof(*config))) {
        if (!hfi_observer_validate(config, dt)) return false;
        state->configuration = *config;
        state->configuration_valid = true;
    }
    if (state->error) { output->error = state->error; return false; }
    if (state->elapsed_us < 30000000u) state->elapsed_us += elapsed_us;
    if (state->stage_us < 30000000u) state->stage_us += elapsed_us;
    state->carrier_rad = observer_angle_difference(state->carrier_rad + tau * config->frequency_hz * dt);
    float sine, cosine;
    observer_sincos(state->carrier_rad, &sine, &cosine);
    const float sign = config->inverse_saliency ? -1.0f : 1.0f;
    state->sum_x += sign * (alpha_a * sine + beta_a * cosine);
    state->sum_y += sign * (beta_a * sine - alpha_a * cosine);
    state->sum_positive_x += alpha_a * sine - beta_a * cosine;
    state->sum_positive_y += alpha_a * cosine + beta_a * sine;
    state->demod_us += elapsed_us;
    ++state->demod_samples;
    state->demod_phase_rad += tau * config->frequency_hz * dt;
    state->angle_rad = observer_angle_difference(state->angle_rad + state->speed_rad_s * dt);
    const bool update = state->demod_phase_rad >= tau - 1e-5f;
    if (update) {
        const float sample_dt = state->demod_us * 1e-6f;
        const float cutoff = fminf(config->frequency_hz * 0.1f, fmaxf(20, config->bandwidth_hz * 2));
        const float k = tau * cutoff * sample_dt;
        const float weight = k / (1 + k);
        const float scale = 1.0f / state->demod_samples;
        state->demod_x += weight * (state->sum_x * scale - state->demod_x);
        state->demod_y += weight * (state->sum_y * scale - state->demod_y);
        state->positive_x += weight * (state->sum_positive_x * scale - state->positive_x);
        state->positive_y += weight * (state->sum_positive_y * scale - state->positive_y);
        state->signal_a = sqrtf(state->demod_x * state->demod_x + state->demod_y * state->demod_y);
        const float carrier_a = sqrtf(state->positive_x * state->positive_x + state->positive_y * state->positive_y);
        const bool qualified = state->signal_a >= config->signal_floor_a &&
            carrier_a >= config->signal_floor_a * 4 && state->signal_a < carrier_a * 0.5f;
        if (state->stage == 1 || state->stage == 2 ||
            (state->stage == 3 && state->stage_us < 40000u && !state->acquired)) {
            state->speed_rad_s = 0;
        } else if (qualified) {
            const float x = state->demod_x * state->positive_x - state->demod_y * state->positive_y;
            const float y = state->demod_x * state->positive_y + state->demod_y * state->positive_x;
            const float measured = 0.5f * observer_atan2(y, x) +
                state->speed_rad_s * (sample_dt * 0.5f + 1 / (tau * cutoff));
            if (!state->initialized) { state->angle_rad = measured; state->initialized = true; }
            float error = observer_angle_difference(measured - state->angle_rad);
            if (error > tau * 0.25f) error -= tau * 0.5f;
            if (error < -tau * 0.25f) error += tau * 0.5f;
            const float bandwidth = tau * config->bandwidth_hz;
            state->speed_rad_s += bandwidth * bandwidth * sample_dt * error;
            state->speed_rad_s = fmaxf(-500, fminf(500, state->speed_rad_s));
            state->angle_rad = observer_angle_difference(state->angle_rad + sample_dt *
                1.41421356f * bandwidth * error);
            state->phase_error_power += (error * error - state->phase_error_power) *
                sample_dt / (0.02f + sample_dt);
            if (state->phase_error_power < 0.0225f) {
                if (state->stable_us < config->lock_us) state->stable_us += state->demod_us;
            }
            else if (fabsf(error) > 0.5f) state->stable_us = 0;
            else state->stable_us = state->stable_us > state->demod_us * 4
                ? state->stable_us - state->demod_us * 4 : 0;
        } else {
            state->stable_us = 0;
            state->signal_a = 0;
            state->phase_error_power = 1;
        }
        state->sum_x = state->sum_y = state->sum_positive_x = state->sum_positive_y = 0;
        state->demod_phase_rad -= tau;
        state->demod_us = state->demod_samples = 0;
    }
    const bool signal = state->signal_a >= config->signal_floor_a;
    if (!state->stage && state->stable_us >= config->lock_us) {
        state->stage = 1;
        state->stage_us = 0;
    }
    if (state->stage == 1 || state->stage == 2) {
        if (state->stage_us >= 30000u) {
            const float carrier_a = sqrtf(state->positive_x * state->positive_x +
                                           state->positive_y * state->positive_y);
            if (carrier_a >= config->signal_floor_a * 4) {
                if (state->stage == 1) { state->positive_sum += carrier_a; ++state->positive_samples; }
                else { state->negative_sum += carrier_a; ++state->negative_samples; }
            }
        }
        if (state->stage_us >= 40000u) {
            ++state->stage;
            state->stage_us = 0;
            if (state->stage == 3) {
                const float positive = state->positive_samples ? state->positive_sum / state->positive_samples : 0;
                const float negative = state->negative_samples ? state->negative_sum / state->negative_samples : 0;
                const float contrast = fabsf(positive - negative) / fmaxf(positive + negative, 1e-9f);
                if (contrast < config->polarity_contrast ||
                    state->positive_samples < 100 || state->negative_samples < 100) state->error = 2;
                else if (positive < negative) {
                    state->angle_rad = observer_angle_difference(state->angle_rad + tau * 0.5f);
                    state->bias_a = -state->bias_a;
                }
                state->stable_us = 0;
            }
        }
    }
    const bool locked = state->stage == 3 && signal && state->stable_us >= config->lock_us;
    if (locked) state->acquired = true;
    if (!state->acquired && state->elapsed_us > config->timeout_us) state->error = 1;
    if (signal && state->phase_error_power < 0.0625f) state->lost_us = 0;
    else if (state->acquired) {
        state->lost_us += elapsed_us;
        if (state->lost_us > 50000u) state->error = 3;
    }
    const float bias = state->stage == 1 ? config->polarity_current_a :
                       state->stage == 2 ? -config->polarity_current_a : 0;
    const float bias_step = config->polarity_current_a * dt * 100;
    state->bias_a += fmaxf(-bias_step, fminf(bias_step, bias - state->bias_a));
    const float ramp = fminf(1, state->elapsed_us * 0.00002f);
    *output = (HfiObserverOutput){.angle_rad=state->angle_rad, .speed_rad_s=state->speed_rad_s,
        .alpha_v=config->voltage_v * ramp * cosine,
        .beta_v=config->voltage_v * ramp * sine,
        .fundamental_alpha_a=alpha_a - (state->positive_x + sign * state->demod_x) * sine
            - (state->positive_y - sign * state->demod_y) * cosine,
        .fundamental_beta_a=beta_a - (state->positive_y + sign * state->demod_y) * sine
            + (state->positive_x - sign * state->demod_x) * cosine,
        .bias_a=state->bias_a,
        .signal_a=state->signal_a, .stage=state->stage, .error=state->error,
        .valid=state->acquired && !state->error};
    return !state->error;
}
