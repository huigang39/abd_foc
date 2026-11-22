#include "load_torque.h"

#include <math.h>
#include <stddef.h>

#define FILTER_TAU 6.28318530717958647692f
#define FILTER_PI 3.14159265358979323846f
#define FILTER_TAN_SERIES_LIMIT (FILTER_PI * 0.1f)
#define FILTER_MULTIPLIER_MIN 0.005f
#define FILTER_MULTIPLIER_MAX 32.0f
#define FILTER_Q_MIN 0.5f
#define FILTER_Q_MAX 20.0f
#define FILTER_MIN_HZ_FLOOR 0.1f
#define FILTER_TRACKING_HZ_MIN 0.1f
#define FILTER_TRACKING_HZ_MAX 200.0f
#define FILTER_FADE_MS_MIN 1.0f
#define FILTER_FADE_MS_MAX 2000.0f

static bool finite_positive(float value) {
    return isfinite(value) && value > 0.0f;
}

static float clamp_ratio(float value) {
    if (value <= 0.0f) return 0.0f;
    return value > 1.0f ? 1.0f : value;
}

static float stage_min_hz(const LoadTorqueFilterConfig *config) {
    return config->min_hz > 0.0f ? config->min_hz : 0.5f;
}

static float stage_tracking_hz(const LoadTorqueFilterConfig *config) {
    return config->tracking_hz > 0.0f ? config->tracking_hz : 20.0f;
}

static float stage_fade_ms(const LoadTorqueFilterConfig *config) {
    return config->fade_ms > 0.0f ? config->fade_ms : 50.0f;
}

bool load_torque_filter_validate(const LoadTorqueFilterConfig *config) {
    if (config == NULL || !finite_positive(config->fs) || !isfinite(config->cutoff_hz) || config->cutoff_hz < 0.0f) {
        return false;
    }
    if (config->cutoff_hz > 0.0f && (config->cutoff_hz >= 0.5f * config->fs)) return false;
    if (!isfinite(config->q) || config->q < FILTER_Q_MIN || config->q > FILTER_Q_MAX ||
        !isfinite(config->omega_max) || config->omega_max < 0.0f) {
        return false;
    }
    for (unsigned i = 0; i < LOAD_TORQUE_FILTER_STAGES; ++i) {
        if (!isfinite(config->multiplier[i]) || config->multiplier[i] < 0.0f ||
            (config->multiplier[i] > 0.0f &&
                (config->multiplier[i] < FILTER_MULTIPLIER_MIN || config->multiplier[i] > FILTER_MULTIPLIER_MAX))) {
            return false;
        }
    }
    const float min_hz = stage_min_hz(config);
    const float tracking_hz = stage_tracking_hz(config);
    const float fade_ms = stage_fade_ms(config);
    if (!isfinite(min_hz) || min_hz < FILTER_MIN_HZ_FLOOR || min_hz * 2.0f >= config->fs * 0.4f) return false;
    if (tracking_hz < FILTER_TRACKING_HZ_MIN || tracking_hz > FILTER_TRACKING_HZ_MAX) return false;
    return fade_ms >= FILTER_FADE_MS_MIN && fade_ms <= FILTER_FADE_MS_MAX;
}

static bool stage_coeffs(LoadTorqueStage *stage, float fs, float frequency_hz) {
    if (!isfinite(fs) || fs <= 0.0f || !isfinite(frequency_hz) || frequency_hz <= 0.0f || frequency_hz >= 0.5f * fs ||
        !finite_positive(stage->inv_q)) {
        return false;
    }
    if (stage->coeffs_ready && stage->coeff_center_hz == frequency_hz) return true;
    const float w = FILTER_PI * frequency_hz / fs;
    const float w2 = w * w;
    const float g = w <= FILTER_TAN_SERIES_LIMIT
        ? w * (1.0f + w2 * (1.0f / 3.0f + w2 * (2.0f / 15.0f + w2 * (17.0f / 315.0f))))
        : tanf(w);
    const float a1 = 1.0f / (1.0f + g * (g + stage->inv_q));
    const float a2 = g * a1;
    if (!finite_positive(g) || !finite_positive(a1) || !finite_positive(a2)) return false;
    stage->g = g;
    stage->a1 = a1;
    stage->a2 = a2;
    stage->coeff_center_hz = frequency_hz;
    stage->coeffs_ready = true;
    return true;
}

static void stage_clear(LoadTorqueStage *stage) {
    stage->band_state = 0.0f;
    stage->low_state = 0.0f;
    stage->svf_primed = false;
}

static bool stage_svf(LoadTorqueStage *stage, float fs, float input, float frequency_hz, float *output) {
    if (output != NULL) *output = 0.0f;
    if (!stage->coeffs_ready || !isfinite(input) || !isfinite(stage->band_state) || !isfinite(stage->low_state) ||
        !stage_coeffs(stage, fs, frequency_hz)) {
        stage_clear(stage);
        return false;
    }
    if (!stage->svf_primed) {
        stage->band_state = 0.0f;
        stage->low_state = input;
        stage->svf_primed = true;
    }
    const float v3 = input - stage->low_state;
    const float band = stage->a1 * stage->band_state + stage->a2 * v3;
    const float low = stage->low_state + stage->a2 * stage->band_state + stage->g * stage->a2 * v3;
    const float next_band = 2.0f * band - stage->band_state;
    const float next_low = 2.0f * low - stage->low_state;
    const float y = input - stage->inv_q * band;
    if (!isfinite(next_band) || !isfinite(next_low) || !isfinite(y)) {
        stage_clear(stage);
        return false;
    }
    stage->band_state = next_band;
    stage->low_state = next_low;
    *output = y;
    return true;
}

static bool stage_init(LoadTorqueFilterState *state, unsigned index) {
    LoadTorqueStage *stage = &state->stage[index];
    *stage = (LoadTorqueStage){0};
    const float required_hz = state->config.omega_max * state->config.multiplier[index] / FILTER_TAU;
    if (!isfinite(required_hz)) return false;
    const float min_hz = stage_min_hz(&state->config);
    stage->full_hz = required_hz < 2.0f * min_hz ? 2.0f * min_hz : required_hz;
    if (stage->full_hz > state->config.fs * 0.4f) stage->full_hz = state->config.fs * 0.4f;
    stage->max_hz = 1.125f * stage->full_hz;
    stage->inv_fade_hz = 1.0f / (stage->max_hz - stage->full_hz);
    stage->inv_q = 1.0f / state->config.q;
    return stage_coeffs(stage, state->config.fs, min_hz);
}

static bool stage_step(LoadTorqueFilterState *state, unsigned index, float torque, float omega_rad_s,
    bool input_valid, float *output) {
    LoadTorqueStage *stage = &state->stage[index];
    if (output != NULL) *output = torque;
    const float min_hz = stage_min_hz(&state->config);
    if (!input_valid || !isfinite(torque) || !isfinite(omega_rad_s) || !isfinite(stage->center_hz) ||
        !isfinite(stage->weight)) {
        stage->center_hz = 0.0f;
        stage->weight = 0.0f;
        stage->center_primed = false;
        stage_clear(stage);
        return false;
    }
    const float target_hz = fabsf(omega_rad_s) * state->config.multiplier[index] / FILTER_TAU;
    if (!isfinite(target_hz)) {
        stage->center_hz = 0.0f;
        stage->weight = 0.0f;
        stage->center_primed = false;
        stage_clear(stage);
        return false;
    }
    float bounded_hz = target_hz <= min_hz ? min_hz : target_hz;
    if (bounded_hz > stage->max_hz) bounded_hz = stage->max_hz;
    if (!stage->center_primed) {
        stage->center_hz = bounded_hz;
        stage->center_primed = true;
    }
    stage->center_hz += state->freq_alpha * (bounded_hz - stage->center_hz);
    const float low_weight = clamp_ratio((fminf(target_hz, stage->center_hz) - min_hz) * state->inv_min_hz);
    const float high_weight = clamp_ratio((stage->max_hz - fmaxf(target_hz, stage->center_hz)) * stage->inv_fade_hz);
    const float target_weight = fminf(low_weight, high_weight);
    float weight_delta = target_weight - stage->weight;
    if (weight_delta <= -state->weight_step) weight_delta = -state->weight_step;
    if (weight_delta > state->weight_step) weight_delta = state->weight_step;
    stage->weight += weight_delta;
    if (stage->weight == 0.0f && target_weight == 0.0f) {
        if (stage->svf_primed) stage_clear(stage);
        *output = torque;
        return true;
    }
    float y = 0.0f;
    if (!stage_svf(stage, state->config.fs, torque, stage->center_hz, &y)) {
        stage->center_hz = 0.0f;
        stage->weight = 0.0f;
        stage->center_primed = false;
        stage_clear(stage);
        *output = torque;
        return false;
    }
    const float out = torque + stage->weight * (y - torque);
    if (!isfinite(out)) {
        stage->center_hz = 0.0f;
        stage->weight = 0.0f;
        stage->center_primed = false;
        stage_clear(stage);
        *output = torque;
        return false;
    }
    *output = out;
    return true;
}

bool load_torque_filter_init(LoadTorqueFilterState *state, const LoadTorqueFilterConfig *config) {
    if (state == NULL || !load_torque_filter_validate(config)) return false;
    *state = (LoadTorqueFilterState){0};
    state->config = *config;
    const float wc = FILTER_TAU * stage_tracking_hz(&state->config);
    state->freq_alpha = wc / (wc + state->config.fs);
    state->weight_step = 1000.0f / (state->config.fs * stage_fade_ms(&state->config));
    if (state->weight_step > 1.0f) state->weight_step = 1.0f;
    state->inv_min_hz = 1.0f / stage_min_hz(&state->config);
    for (unsigned i = 0; i < LOAD_TORQUE_FILTER_STAGES; ++i) {
        if (state->config.multiplier[i] <= 0.0f) continue;
        if (!stage_init(state, i)) return false;
    }
    if (state->config.cutoff_hz > 0.0f) {
        const float wc_lp = FILTER_TAU * state->config.cutoff_hz;
        state->lowpass_alpha = wc_lp / (wc_lp + state->config.fs);
        state->lowpass_beta = 1.0f - state->lowpass_alpha;
        if (!finite_positive(state->lowpass_alpha)) return false;
    }
    state->configured = true;
    return true;
}

void load_torque_filter_reset(LoadTorqueFilterState *state) {
    if (state == NULL) return;
    for (unsigned i = 0; i < LOAD_TORQUE_FILTER_STAGES; ++i) {
        state->stage[i].center_hz = 0.0f;
        state->stage[i].weight = 0.0f;
        state->stage[i].center_primed = false;
        stage_clear(&state->stage[i]);
    }
    state->lowpass_state = 0.0f;
}

bool load_torque_filter_step(LoadTorqueFilterState *state, float torque, float omega_rad_s, bool input_valid,
    float *output) {
    if (output != NULL) *output = torque;
    if (state == NULL || !state->configured) return false;
    float signal = torque;
    for (unsigned i = 0; i < LOAD_TORQUE_FILTER_STAGES; ++i) {
        if (state->config.multiplier[i] <= 0.0f) continue;
        float filtered = 0.0f;
        if (stage_step(state, i, signal, omega_rad_s, input_valid, &filtered)) signal = filtered;
    }
    if (state->config.cutoff_hz > 0.0f) {
        if (!isfinite(signal)) {
            state->lowpass_state = 0.0f;
            signal = torque;
        }
        state->lowpass_state = state->lowpass_alpha * signal + state->lowpass_beta * state->lowpass_state;
        if (!isfinite(state->lowpass_state)) {
            state->lowpass_state = 0.0f;
            *output = torque;
            return false;
        }
        signal = state->lowpass_state;
    }
    *output = signal;
    return true;
}
