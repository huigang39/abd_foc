#include "torque_ripple_identification.h"
#include <math.h>
#include <string.h>

static const double tau = 6.28318530717958647692;

static bool valid(const TorqueRippleIdentificationInput *input) {
    return input && input->valid && isfinite(input->position_rad) && isfinite(input->phase_rad) &&
        isfinite(input->raw_nm) && isfinite(input->speed_rad_s) &&
        isfinite(input->minimum_nm) && isfinite(input->maximum_nm) &&
        input->minimum_nm < 0 && input->maximum_nm > 0;
}

bool torque_ripple_identification_validate(const TorqueRippleIdentificationConfig *config) {
    return config && isfinite(config->current_a) && config->current_a > 0 &&
        isfinite(config->speed_rad_s) && config->speed_rad_s >= 0.01f &&
        isfinite(config->acceleration_rad_s2) && config->acceleration_rad_s2 > 0 &&
        isfinite(config->speed_kp) && config->speed_kp > 0 &&
        isfinite(config->speed_ki) && config->speed_ki > 0 &&
        isfinite(config->ratio) && config->ratio >= 1 &&
        isfinite(config->residual_nm) && config->residual_nm > 0 &&
        config->settle_us >= 100000u && config->timeout_us >= 1000000u &&
        config->timeout_us < 2000000000u;
}

static bool fail(TorqueRippleIdentificationState *state, uint32_t error) {
    state->error = error;
    state->active = false;
    state->effort_nm = 0;
    return false;
}

bool torque_ripple_identification_begin(const TorqueRippleIdentificationConfig *config,
                                        TorqueRippleIdentificationState *state,
                                        const TorqueRippleIdentificationInput *input) {
    if (!state) return false;
    memset(state, 0, sizeof(*state));
    if (!torque_ripple_identification_validate(config) || !valid(input)) return fail(state, 0x90u);
    state->started_us = state->previous_us = state->mean_started_us = input->now_us;
    state->previous_position_rad = state->mean_position_rad = input->position_rad;
    state->mean_speed_rad_s = input->speed_rad_s;
    state->sequence = input->sequence;
    state->active = true;
    return true;
}

void torque_ripple_identification_cancel(TorqueRippleIdentificationState *state) {
    if (state) {
        state->active = false;
        state->effort_nm = 0;
    }
}

bool torque_ripple_identification_step(const TorqueRippleIdentificationConfig *config,
                                       TorqueRippleIdentificationState *state,
                                       const TorqueRippleIdentificationInput *input) {
    if (!state || !state->active) return false;
    if (!valid(input)) return fail(state, 0x90u);
    const uint32_t elapsed = input->now_us - state->previous_us;
    if (!elapsed || elapsed > 20000u) return fail(state, 0x91u);
    state->previous_us = input->now_us;
    const uint32_t mean_elapsed = input->now_us - state->mean_started_us;
    if (mean_elapsed >= 1000000u) {
        state->mean_speed_rad_s = (float)((input->position_rad - state->mean_position_rad) /
                                          (mean_elapsed * 1e-6));
        state->mean_position_rad = input->position_rad;
        state->mean_started_us = input->now_us;
    }
    if (input->now_us - state->started_us > config->timeout_us) return fail(state, 0x92u);
    if (fabsf(input->speed_rad_s) > fmaxf(0.2f, config->speed_rad_s * 2.5f)) return fail(state, 0x93u);
    if (state->stage < 4u) {
        const float dt = elapsed * 1e-6f;
        const float target = state->stage == 0u ? config->speed_rad_s
            : state->stage == 2u ? -config->speed_rad_s : 0;
        const float change = config->acceleration_rad_s2 * dt;
        state->reference_rad_s += fmaxf(-change, fminf(change, target - state->reference_rad_s));
        const float proportional = config->speed_kp * (state->reference_rad_s - input->speed_rad_s);
        const double displacement = input->position_rad - state->previous_position_rad;
        const double increment = config->speed_ki * (state->reference_rad_s * (double)dt -
            displacement);
        state->previous_position_rad = input->position_rad;
        const double proposed = state->integral + increment;
        const double total = proportional + proposed;
        if ((total <= input->maximum_nm || increment < 0) && (total >= input->minimum_nm || increment > 0))
            state->integral = fmax(input->minimum_nm, fmin(input->maximum_nm, proposed));
        state->effort_nm = fmaxf(input->minimum_nm, fminf(input->maximum_nm, proportional + (float)state->integral));
        const bool settled = fabsf(state->mean_speed_rad_s - target) <= config->speed_rad_s * 0.1f &&
            fabsf(state->reference_rad_s - target) < 1e-6f;
        const bool sample_speed_valid =
            fabsf(input->speed_rad_s - target) <= config->speed_rad_s * 0.35f;
        state->stable_us = settled ? state->stable_us + elapsed : 0;
        if (state->stage & 1u) {
            if (state->stable_us >= config->settle_us && sample_speed_valid) {
                ++state->stage;
                state->stable_us = 0;
                state->sampling = false;
                if (state->stage == 4u) state->effort_nm = 0;
            }
        } else if (settled && sample_speed_valid && state->stable_us >= config->settle_us) {
            if (!state->sampling) {
                state->sampled_travel_rad = 0;
                state->sampling = true;
            }
            if (state->sequence != input->sequence) {
                double phase = fmod(input->phase_rad, tau);
                if (phase < 0) phase += tau;
                unsigned bin = (unsigned)(phase * TORQUE_RIPPLE_BINS / tau);
                if (bin >= TORQUE_RIPPLE_BINS) bin = 0;
                const unsigned direction = state->stage / 2u;
                state->sum[direction][bin] += input->raw_nm;
                ++state->count[direction][bin];
                state->sampled_travel_rad += fabs(displacement);
                state->sequence = input->sequence;
            }
            if (state->sampled_travel_rad >= tau) {
                ++state->stage;
                state->stable_us = 0;
                state->sampling = false;
            }
        }
        return false;
    }
    state->effort_nm = 0;
    if (state->cursor < TORQUE_RIPPLE_BINS) {
        const unsigned bin = state->cursor++;
        if (state->count[0][bin] < 3 || state->count[1][bin] < 3) return fail(state, 0x94u);
        const double value = (state->sum[0][bin] / state->count[0][bin] +
                              state->sum[1][bin] / state->count[1][bin]) * 0.5;
        const double phase = (bin + 0.5) * tau / TORQUE_RIPPLE_BINS;
        const unsigned orders[TORQUE_HARMONIC_ORDERS] = {1, 2, 4, 8};
        for (unsigned i = 0; i < TORQUE_HARMONIC_ORDERS; ++i) {
            state->result.cosine_nm[i] += (float)(2 * value * cos(orders[i] * phase) / TORQUE_RIPPLE_BINS);
            state->result.sine_nm[i] += (float)(2 * value * sin(orders[i] * phase) / TORQUE_RIPPLE_BINS);
        }
        state->dc_nm += value / TORQUE_RIPPLE_BINS;
        state->square_nm += value * value / TORQUE_RIPPLE_BINS;
        return false;
    }
    double amplitude = 0;
    for (unsigned i = 0; i < TORQUE_HARMONIC_ORDERS; ++i) {
        const double cosine = state->result.cosine_nm[i], sine = state->result.sine_nm[i];
        state->model_square_nm += 0.5 * (cosine * cosine + sine * sine);
        amplitude += hypot(cosine, sine);
    }
    state->residual_nm = (float)sqrt(fmax(0, state->square_nm - state->dc_nm * state->dc_nm - state->model_square_nm));
    if (!isfinite(state->residual_nm) || state->residual_nm > config->residual_nm ||
        !isfinite(amplitude) || amplitude > fmin(-input->minimum_nm, input->maximum_nm))
        return fail(state, 0x95u);
    state->result.limit_nm = fmaxf(.001f, (float)amplitude * 1.25f);
    state->zero_nm = (float)state->dc_nm;
    state->completed = true;
    state->active = false;
    return true;
}

uint32_t torque_ripple_identification_progress(const TorqueRippleIdentificationState *state) {
    if (state->completed) return 1000u | (5u << 16);
    if (state->error) return state->error << 24;
    const uint32_t travel = (uint32_t)(400 * fmin(1, state->sampled_travel_rad / tau));
    const uint32_t progress = state->stage == 0u ? travel : state->stage == 1u ? 400u :
        state->stage == 2u ? 450u + (state->sampling ? travel : 0u) : state->stage == 3u ? 850u :
        900u + state->cursor * 100u / TORQUE_RIPPLE_BINS;
    return progress | ((state->stage + 1u) << 16);
}
