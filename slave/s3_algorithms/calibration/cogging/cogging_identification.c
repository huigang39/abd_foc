#include "cogging_identification.h"
#include "angle_math.h"
#include "calibration.h"
#include "detection_limits.h"
#include "fault_bits.h"
#include <math.h>
#include <string.h>

static bool input_valid(const CoggingIdentificationInput *input, uint8_t expected_domain) {
    return input && input->valid && input->domain == expected_domain &&
           isfinite(input->position_rad) && isfinite(input->phase_rad) && isfinite(input->iq_a) &&
           isfinite(input->velocity_rad_s) && isfinite(input->limit_a) && input->limit_a > 0.0f;
}

bool cogging_identification_validate(const CoggingIdentificationConfig *config) {
    return config && isfinite(config->current_a) && config->current_a > 0.0f &&
           isfinite(config->velocity_rad_s) && config->velocity_rad_s >= 0.01f &&
           isfinite(config->acceleration_rad_s2) && config->acceleration_rad_s2 > 0.0f &&
           isfinite(config->velocity_kp) && config->velocity_kp > 0.0f &&
           isfinite(config->velocity_ki) && config->velocity_ki >= 0.0f &&
           isfinite(config->ratio) && config->ratio >= 1.0f && isfinite(config->residual_a) &&
           config->residual_a > 0.0f && config->settle_us >= 100000u &&
           config->timeout_us >= 1000000u && config->timeout_us < 2000000000u;
}

static bool fail(CoggingIdentificationState *state, uint32_t error) {
    state->error = error;
    state->active = false;
    state->effort_a = 0.0f;
    state->reference_rad_s = 0.0f;
    return false;
}

bool cogging_identification_begin(const CoggingIdentificationConfig *config,
                                  CoggingIdentificationState *state,
                                  uint8_t domain,
                                  uint32_t sweep_cycles,
                                  uint32_t now_us) {
    if (!state)
        return false;
    memset(state, 0, sizeof(*state));
    if (!cogging_identification_validate(config) ||
        (domain != COGGING_DOMAIN_MECHANICAL && domain != COGGING_DOMAIN_ELECTRICAL))
        return fail(state, CAL_REASON_FRICTION_PRECONDITION);
    const uint32_t cycles = sweep_cycles < 2u ? 2u : (sweep_cycles > 64u ? 64u : sweep_cycles);
    state->domain = domain;
    state->target_travel_rad = (double)cycles * MATH_TAU_F64;
    state->started_us = state->previous_us = state->mean_started_us = now_us;
    state->active = true;
    return true;
}

void cogging_identification_cancel(CoggingIdentificationState *state) {
    if (state) {
        state->active = false;
        state->effort_a = 0.0f;
        state->reference_rad_s = 0.0f;
    }
}

static unsigned phase_bin(float phase_rad) {
    float wrapped = fmodf(phase_rad, MATH_TAU);
    if (wrapped < 0.0f)
        wrapped += MATH_TAU;
    const unsigned index = (unsigned)(wrapped * ((float)COGGING_MAP_SIZE / MATH_TAU));
    return index < COGGING_MAP_SIZE ? index : 0u;
}

static bool fill_pass_bins(const CoggingPass *pass, float out_mean[COGGING_MAP_SIZE]) {
    unsigned valid_bins = 0u;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        if (pass->count[i] > 0u) {
            out_mean[i] = pass->sum_a[i] / (float)pass->count[i];
            ++valid_bins;
        } else {
            out_mean[i] = NAN;
        }
    }
    if (valid_bins * 5u < COGGING_MAP_SIZE * 4u)
        return false;
    if (valid_bins == COGGING_MAP_SIZE)
        return true;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        if (pass->count[i] > 0u)
            continue;
        unsigned prev_dist = 1u;
        while (prev_dist <= 12u &&
               pass->count[(i + COGGING_MAP_SIZE - prev_dist) & (COGGING_MAP_SIZE - 1u)] == 0u)
            ++prev_dist;
        unsigned next_dist = 1u;
        while (next_dist <= 12u && pass->count[(i + next_dist) & (COGGING_MAP_SIZE - 1u)] == 0u)
            ++next_dist;
        if (prev_dist > 12u || next_dist > 12u || prev_dist + next_dist > 16u)
            return false;
        const unsigned idx_prev = (i + COGGING_MAP_SIZE - prev_dist) & (COGGING_MAP_SIZE - 1u);
        const unsigned idx_next = (i + next_dist) & (COGGING_MAP_SIZE - 1u);
        const float v_prev = pass->sum_a[idx_prev] / (float)pass->count[idx_prev];
        const float v_next = pass->sum_a[idx_next] / (float)pass->count[idx_next];
        const float alpha = (float)prev_dist / (float)(prev_dist + next_dist);
        out_mean[i] = v_prev + alpha * (v_next - v_prev);
    }
    return true;
}

bool cogging_identification_step(const CoggingIdentificationConfig *config,
                                 CoggingIdentificationState *state,
                                 const CoggingIdentificationInput *input) {
    if (!state || !state->active)
        return false;
    if (!input_valid(input, state->domain))
        return fail(state, CAL_REASON_FRICTION_FEEDBACK);
    if (!state->prepared) {
        state->previous_us = state->mean_started_us = input->now_us;
        state->previous_position_rad = state->mean_position_rad = input->position_rad;
        state->previous_phase_rad = input->phase_rad;
        state->previous_iq_a = input->iq_a;
        state->mean_velocity_rad_s =
            state->domain == COGGING_DOMAIN_ELECTRICAL ? 0.0f : input->velocity_rad_s;
        state->guard_velocity_rad_s = state->mean_velocity_rad_s;
        state->overvelocity_us = 0u;
        state->stable_us = 0u;
        state->sequence = input->sequence;
        state->prepared = true;
        return false;
    }
    const uint32_t elapsed = input->now_us - state->previous_us;
    if (!elapsed || elapsed > HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US)
        return fail(state, CAL_REASON_FRICTION_TIMEOUT);
    state->previous_us = input->now_us;
    const float dt = (float)elapsed * 1e-6f;
    const double displacement = input->position_rad - state->previous_position_rad;
    const float disp_velocity_rad_s = (float)(displacement / (double)dt);
    const uint32_t mean_elapsed = input->now_us - state->mean_started_us;
    if (mean_elapsed >= 400000u) {
        state->mean_velocity_rad_s =
            (float)((input->position_rad - state->mean_position_rad) / (mean_elapsed * 1e-6));
        state->mean_position_rad = input->position_rad;
        state->mean_started_us = input->now_us;
    }
    if (input->now_us - state->started_us > config->timeout_us)
        return fail(state, CAL_REASON_FRICTION_TIMEOUT);
    state->guard_velocity_rad_s +=
        (dt / (0.025f + dt)) * (disp_velocity_rad_s - state->guard_velocity_rad_s);
    const float max_vel =
        fmaxf(2.5f, config->velocity_rad_s * HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR);
    if (fabsf(state->guard_velocity_rad_s) > max_vel) {
        state->overvelocity_us += elapsed;
        if (state->overvelocity_us >= 80000u)
            return fail(state, CAL_REASON_FRICTION_LIMIT);
    } else {
        state->overvelocity_us = 0u;
    }

    if (state->stage < 4u) {
        const float target = state->stage == 0u   ? config->velocity_rad_s
                             : state->stage == 2u ? -config->velocity_rad_s
                                                  : 0.0f;
        state->reference_rad_s = s_curve_ramp(&state->trajectory,
                                              state->reference_rad_s,
                                              target,
                                              config->acceleration_rad_s2,
                                              config->acceleration_rad_s2,
                                              0.25f,
                                              dt);
        const float limit_a = fminf(config->current_a, input->limit_a);
        const float feedback_vel = state->domain == COGGING_DOMAIN_ELECTRICAL
                                       ? state->guard_velocity_rad_s
                                       : input->velocity_rad_s;
        const float proportional = config->velocity_kp * (state->reference_rad_s - feedback_vel);
        const double increment = (double)config->velocity_ki *
                                 ((double)state->reference_rad_s * (double)dt - displacement);
        state->previous_position_rad = input->position_rad;
        const float prev_phase = state->previous_phase_rad;
        const float prev_iq = state->previous_iq_a;
        const float phase_delta = angle_wrap_signed(input->phase_rad - prev_phase);
        state->previous_phase_rad = input->phase_rad;
        state->previous_iq_a = input->iq_a;
        const double proposed = state->integral_a + increment;
        const double total = (double)proportional + proposed;
        if ((total <= (double)limit_a || increment < 0.0) &&
            (total >= -(double)limit_a || increment > 0.0))
            state->integral_a = fmax(-(double)limit_a, fmin((double)limit_a, proposed));
        state->effort_a = fmaxf(-limit_a, fminf(limit_a, proportional + (float)state->integral_a));

        const float mean_tol = fmaxf(0.05f, config->velocity_rad_s * 0.20f);
        const bool at_target = !state->trajectory.count && state->reference_rad_s == target;
        const bool settled = at_target && fabsf(state->mean_velocity_rad_s - target) <= mean_tol;

        if (state->stage & 1u) {
            state->stable_us = settled ? state->stable_us + elapsed : 0u;
            if (state->stable_us <= config->settle_us)
                state->release_a = state->effort_a;
            if (state->stable_us > config->settle_us) {
                const float u = (float)(state->stable_us - config->settle_us) / 150000.0f;
                state->effort_a = state->release_a * (1.0f - calibration_blend(u));
                if (u < 1.0f)
                    return false;
                state->integral_a = 0.0;
                ++state->stage;
                state->stable_us = 0u;
                state->sampling = false;
                if (state->stage == 4u)
                    state->effort_a = 0.0f;
            }
        } else {
            if (!state->sampling) {
                state->stable_us = settled ? state->stable_us + elapsed : 0u;
                if (state->stable_us >= config->settle_us) {
                    state->sampled_travel_rad = 0.0;
                    state->sampling = true;
                }
            }
            if (state->sampling) {
                const float track_tol = fmaxf(0.10f, config->velocity_rad_s * 0.45f);
                if (fabsf(state->mean_velocity_rad_s - target) > track_tol)
                    return fail(state, CAL_REASON_FRICTION_LIMIT);
                if (state->sequence != input->sequence) {
                    if (fabsf(phase_delta) > 0.35f * MATH_TAU)
                        return fail(state, CAL_REASON_FRICTION_STABILITY);
                    CoggingPass *pass = &state->pass[state->stage / 2u];
                    const float step_bins =
                        fabsf(phase_delta) * ((float)COGGING_MAP_SIZE / MATH_TAU);
                    unsigned steps = step_bins > 1.0f ? (unsigned)ceilf(step_bins) : 1u;
                    if (steps > 32u)
                        steps = 32u;
                    for (unsigned s = 1u; s <= steps; ++s) {
                        const float frac = (float)s / (float)steps;
                        const unsigned bin = phase_bin(prev_phase + phase_delta * frac);
                        if (pass->count[bin] < UINT16_MAX) {
                            pass->sum_a[bin] += prev_iq + (input->iq_a - prev_iq) * frac;
                            ++pass->count[bin];
                        }
                    }
                    const float dir_sign = target >= 0.0f ? 1.0f : -1.0f;
                    const float signed_step = phase_delta * dir_sign;
                    if (signed_step > -0.25f) {
                        state->sampled_travel_rad += (double)signed_step;
                        if (state->sampled_travel_rad < 0.0)
                            state->sampled_travel_rad = 0.0;
                    }
                    state->sequence = input->sequence;
                }
                if (state->sampled_travel_rad >= state->target_travel_rad) {
                    ++state->stage;
                    state->stable_us = 0u;
                    state->sampling = false;
                }
            }
        }
        if (state->stage < 4u)
            return false;
    }

    state->effort_a = 0.0f;
    state->reference_rad_s = 0.0f;
    float pos_mean[COGGING_MAP_SIZE];
    float neg_mean[COGGING_MAP_SIZE];
    if (!fill_pass_bins(&state->pass[0], pos_mean) || !fill_pass_bins(&state->pass[1], neg_mean))
        return fail(state, CAL_REASON_FRICTION_STABILITY);

    float raw[COGGING_MAP_SIZE];
    double dc_sum = 0.0;
    double diff_sum = 0.0;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        raw[i] = 0.5f * (pos_mean[i] + neg_mean[i]);
        dc_sum += (double)raw[i];
        diff_sum += 0.5 * (double)(pos_mean[i] - neg_mean[i]);
    }
    const float dc_mean = (float)(dc_sum / (double)COGGING_MAP_SIZE);
    const float friction_est = (float)(diff_sum / (double)COGGING_MAP_SIZE);
    state->bias_a = dc_mean;

    float smoothed_map[COGGING_MAP_SIZE];
    float peak_a = 0.0f;
    double residual_sq = 0.0;
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        const unsigned prev = (i + COGGING_MAP_SIZE - 1u) & (COGGING_MAP_SIZE - 1u);
        const unsigned next = (i + 1u) & (COGGING_MAP_SIZE - 1u);
        const float smoothed = 0.25f * (raw[prev] - dc_mean) + 0.5f * (raw[i] - dc_mean) +
                               0.25f * (raw[next] - dc_mean);
        smoothed_map[i] = smoothed;
        const float a = fabsf(smoothed);
        if (a > peak_a)
            peak_a = a;
        const float half_gap = 0.5f * (pos_mean[i] - neg_mean[i]) - friction_est;
        residual_sq += (double)half_gap * (double)half_gap;
    }
    state->residual_a = (float)sqrt(residual_sq / (double)COGGING_MAP_SIZE);
    const float max_allowed =
        HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE * fminf(config->current_a, input->limit_a);
    if (!isfinite(state->residual_a) || state->residual_a > config->residual_a ||
        !isfinite(peak_a) || peak_a > max_allowed)
        return fail(state, CAL_REASON_FRICTION_RESIDUAL);

    cogging_quantize_map(&state->result, state->domain, smoothed_map);
    state->result.gain = 1.0f;
    state->result.limit_a = fmaxf(0.001f, fminf(input->limit_a, peak_a * 1.25f));
    state->completed = true;
    state->active = false;
    return true;
}

uint32_t cogging_identification_progress(const CoggingIdentificationState *state) {
    if (!state)
        return 0u;
    if (state->completed)
        return 1000u | (94u << 16);
    if (state->error)
        return 95u << 16;
    const double span = state->target_travel_rad > 0.0 ? state->target_travel_rad : MATH_TAU_F64;
    const uint32_t travel =
        (uint32_t)(400.0 * fmin(1.0, fmax(0.0, state->sampled_travel_rad / span)));
    const uint32_t progress = state->stage == 0u   ? (state->sampling ? travel : 0u)
                              : state->stage == 1u ? 400u
                              : state->stage == 2u ? 450u + (state->sampling ? travel : 0u)
                              : state->stage == 3u ? 850u
                                                   : 950u;
    return progress | ((86u + state->stage) << 16);
}
