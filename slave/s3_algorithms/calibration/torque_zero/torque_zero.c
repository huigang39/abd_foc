#include "detection_limits.h"
#include "fault_bits.h"
#include "torque_zero.h"
#include <math.h>

static float clamp(float value, float minimum, float maximum) {
    return fminf(maximum, fmaxf(minimum, value));
}

static bool positive(float value) {
    return isfinite(value) && value > 0;
}

bool torque_zero_validate(const TorqueZeroConfig *config) {
    if (!config || !config->samples || config->samples > 65536u || !config->timeout_us ||
        config->timeout_us >= 0x80000000u || !config->settle_us || !config->sample_us ||
        config->settle_us >= config->timeout_us || config->sample_us >= config->timeout_us ||
        config->pairs < 2u || config->pairs > 8u || config->warmup_cycles > 20u)
        return false;
    return isfinite(config->output_step_rad) && config->output_step_rad >= 0 &&
           positive(config->max_velocity_rad_s) && positive(config->max_std_nm) &&
           positive(config->max_drift_nm) && positive(config->travel_rad) &&
           positive(config->velocity_rad_s) && positive(config->acceleration_rad_s2) &&
           positive(config->position_tolerance_rad) &&
           config->position_tolerance_rad < config->travel_rad * .25f &&
           positive(config->sample_current_a) && positive(config->velocity_kp) &&
           isfinite(config->velocity_ki) && config->velocity_ki >= 0 &&
           positive(config->pair_gap_nm) && positive(config->repeat_nm) &&
           positive(config->direction_repeat_nm) &&
           2ull * config->pairs * (config->settle_us + (uint64_t)config->sample_us) <
               config->timeout_us;
}

bool torque_zero_stationary(const TorqueZeroConfig *config,
                            TorqueZeroMotion *state,
                            float motor_velocity_rad_s,
                            float output_velocity_rad_s,
                            bool motor_valid,
                            bool output_valid,
                            float dt_s) {
    if (!motor_valid || !isfinite(motor_velocity_rad_s) ||
        (output_valid && !isfinite(output_velocity_rad_s)) || !positive(dt_s)) {
        *state = (TorqueZeroMotion){0};
        return false;
    }
    const float alpha = dt_s / (.02f + dt_s);
    state->motor_velocity_rad_s += alpha * (motor_velocity_rad_s - state->motor_velocity_rad_s);
    state->output_velocity_rad_s =
        output_valid ? state->output_velocity_rad_s +
                           alpha * (output_velocity_rad_s - state->output_velocity_rad_s)
                     : 0;
    return fabsf(state->motor_velocity_rad_s) <= config->max_velocity_rad_s &&
           fabsf(state->output_velocity_rad_s) <= config->max_velocity_rad_s &&
           fabsf(motor_velocity_rad_s) <= ZERO_VELOCITY_PEAK * config->max_velocity_rad_s;
}

static void fail(TorqueZeroState *state, uint8_t error) {
    state->active = state->driving = state->completed = false;
    state->effort = state->velocity = state->integral = 0;
    state->failed = true;
    state->error = error;
}

static bool feedback_valid(const TorqueZeroInput *input) {
    return input && input->valid && isfinite(input->position_rad) &&
           isfinite(input->velocity_rad_s) && isfinite(input->measured_nm) &&
           isfinite(input->sensor_gain) && input->sensor_gain != 0 && isfinite(input->id_a) &&
           isfinite(input->iq_a) && isfinite(input->minimum_effort) &&
           isfinite(input->maximum_effort) && input->minimum_effort < 0 &&
           input->maximum_effort > 0;
}

static bool unpowered(const TorqueZeroConfig *config,
                      const TorqueZeroState *state,
                      const TorqueZeroInput *input) {
    return !input->pwm_enabled && input->stationary &&
           state->current_square_a2 <= config->sample_current_a * config->sample_current_a &&
           hypotf(input->id_a, input->iq_a) <= ZERO_CURRENT_PEAK * config->sample_current_a;
}

bool torque_zero_begin(const TorqueZeroConfig *config,
                       TorqueZeroState *state,
                       const TorqueZeroInput *input) {
    if (!state)
        return false;
    *state = (TorqueZeroState){0};
    if (input)
        state->current_square_a2 = input->id_a * input->id_a + input->iq_a * input->iq_a;
    if (feedback_valid(input) && !input->stationary) {
        fail(state, CAL_REASON_TORQUE_ZERO_MOVING);
        return false;
    }
    if (!torque_zero_validate(config) || !feedback_valid(input) ||
        !unpowered(config, state, input)) {
        fail(state, CAL_REASON_TORQUE_ZERO_PRECONDITION);
        return false;
    }
    state->started_us = state->previous_us = input->now_us;
    state->sensor_gain = input->sensor_gain;
    state->origin = input->position_rad;
    state->stage = config->warmup_cycles ? TORQUE_ZERO_WARMUP : TORQUE_ZERO_PREPARE;
    state->active = true;
    return true;
}

void torque_zero_cancel(TorqueZeroState *state) {
    *state = (TorqueZeroState){0};
}

static void sample_reversal(const TorqueZeroConfig *config,
                            TorqueZeroState *state,
                            const TorqueZeroInput *input) {
    TorqueReversalFit *fit = &state->reversal;
    if (!state->pair || !config->output_step_rad || fit->finished ||
        input->sequence == fit->sequence)
        return;
    fit->sequence = input->sequence;
    const unsigned d = state->direction;
    const float *last = state->pair_means[state->pair - 1];
    const float gap = last[d] - last[1 - d];
    if (fabsf(gap) <= 2 * config->max_std_nm)
        return;
    const float x = (d ? -1.f : 1.f) * (float)(input->position_rad - fit->start_rad);
    if (x < 0 && !fit->count)
        fit->start_rad = input->position_rad;
    if (x <= 0 || x < fit->last_rad + .5f * config->output_step_rad)
        return;
    const float y = (input->measured_nm - last[1 - d]) * copysignf(1, gap);
    if (x > .25f * config->travel_rad || y > .9f * fabsf(gap)) {
        fit->finished = true;
        return;
    }
    if (y < .1f * fabsf(gap))
        return;
    if (!fit->count) {
        fit->first_rad = x;
        fit->first_nm = y;
    }
    fit->last_rad = x;
    fit->last_nm = y;
    const float dx = x - fit->mean_x, dy = y - fit->mean_y;
    fit->mean_x += dx / (float)++fit->count;
    fit->mean_y += dy / (float)fit->count;
    fit->xx += dx * (x - fit->mean_x);
    fit->xy += dx * (y - fit->mean_y);
    fit->yy += dy * (y - fit->mean_y);
}

static float reversal_slope(const TorqueZeroConfig *config, const TorqueZeroState *state) {
    const TorqueReversalFit *fit = &state->reversal;
    if (!state->pair || fit->count < 4 ||
        fit->last_rad - fit->first_rad < 4 * config->output_step_rad)
        return 0;
    const float *last = state->pair_means[state->pair - 1];
    if (fit->last_nm - fit->first_nm < .5f * fabsf(last[0] - last[1]) || fit->xx <= 0 ||
        fit->xy <= 0 || fit->xy * fit->xy < .85f * fit->xx * fit->yy)
        return 0;
    const float slope = fit->xy / fit->xx;
    return positive(slope) && slope <= 1e6f ? slope : 0;
}

static TorqueResidualModel residual_model(const TorqueZeroConfig *config,
                                          const TorqueZeroState *state) {
    TorqueResidualModel result = {0};
    if (!config->output_step_rad)
        return result;
    float sum = 0, low = INFINITY, high = 0, slopes[2] = {0};
    unsigned count[2] = {0};
    for (unsigned i = 0; i < state->pair; ++i) {
        const float gap = state->pair_means[i][0] - state->pair_means[i][1];
        if (!gap || (i && signbit(gap) != signbit(sum)))
            return result;
        sum += gap;
        for (unsigned d = 0; d < 2; ++d) {
            const float k = state->pair_slopes[i][d];
            if (!positive(k))
                continue;
            low = fminf(low, k);
            high = fmaxf(high, k);
            slopes[d] += k;
            ++count[d];
        }
    }
    result.positive_nm = .5f * sum / (float)state->pair;
    if (count[0] && count[1] && high <= 2 * low) {
        const float k = .5f * (slopes[0] / count[0] + slopes[1] / count[1]);
        if (positive(k) && k <= 1e6f)
            result.stiffness_nm_rad = k;
    }
    return result;
}

static void move(const TorqueZeroConfig *config,
                 TorqueZeroState *state,
                 const TorqueZeroInput *input,
                 float dt) {
    const float offset = state->stage == TORQUE_ZERO_WARMUP
                             ? (state->warmup_leg & 1u ? -config->travel_rad : config->travel_rad)
                         : state->stage == TORQUE_ZERO_PREPARE
                             ? (state->direction ? config->travel_rad : -config->travel_rad)
                             : 0;
    const float error = (float)(state->origin - input->position_rad) + offset;
    const float tolerance = state->stage == TORQUE_ZERO_APPROACH
                                ? .5f * config->position_tolerance_rad
                                : fminf(.0001f, .2f * config->position_tolerance_rad);
    if (!state->planned) {
        state->planned_rad = input->position_rad;
        state->velocity = 0;
        state->trajectory = (SCurve){0};
        state->planned = true;
    }
    const bool arrived = s_curve_position(&state->trajectory,
                                          &state->planned_rad,
                                          &state->velocity,
                                          state->origin + offset,
                                          config->velocity_rad_s,
                                          config->acceleration_rad_s2,
                                          config->acceleration_rad_s2,
                                          .12,
                                          dt);
    const float tracking = (float)(state->planned_rad - input->position_rad);
    const float velocity =
        clamp(state->velocity + 8 * tracking, -config->velocity_rad_s, config->velocity_rad_s);
    const float arrival_velocity =
        fminf(config->velocity_rad_s,
              sqrtf(2 * config->acceleration_rad_s2 * config->position_tolerance_rad));
    if (arrived && fabsf(error) <= tolerance && fabsf(input->velocity_rad_s) <= arrival_velocity) {
        state->planned = false;
        if (state->stage == TORQUE_ZERO_WARMUP) {
            if (++state->warmup_leg == 2u * config->warmup_cycles)
                state->stage = TORQUE_ZERO_PREPARE;
        } else if (state->stage == TORQUE_ZERO_PREPARE) {
            state->reversal =
                (TorqueReversalFit){.start_rad = input->position_rad, .sequence = input->sequence};
            state->approach_extreme = input->position_rad;
            state->stage = TORQUE_ZERO_APPROACH;
        } else {
            state->slopes[state->direction] = reversal_slope(config, state);
            state->stage = TORQUE_ZERO_SETTLE;
            state->settled_us = 0;
            state->driving = false;
            state->effort = state->integral = 0;
            return;
        }
    }
    const float velocity_error = velocity - input->velocity_rad_s;
    const float integral = clamp(state->integral + config->velocity_ki * velocity_error * dt,
                                 input->minimum_effort,
                                 input->maximum_effort);
    const float output = config->velocity_kp * velocity_error + integral;
    if (!isfinite(output)) {
        fail(state, CAL_REASON_TORQUE_ZERO_PRECONDITION);
        return;
    }
    if (!((output > input->maximum_effort && velocity_error > 0) ||
          (output < input->minimum_effort && velocity_error < 0)))
        state->integral = integral;
    state->effort = clamp(config->velocity_kp * velocity_error + state->integral,
                          input->minimum_effort,
                          input->maximum_effort);
    state->driving = true;
}

static bool correct_recoil(const TorqueZeroConfig *config,
                           TorqueZeroState *state,
                           TorqueResidualModel *model,
                           float *zero) {
    const float k = model->stiffness_nm_rad;
    if (k == 0 || model->positive_nm == 0)
        return true;
    const float signed_k = copysignf(k, model->positive_nm);
    double sum = 0, gap_sum = 0;
    float lo = INFINITY, hi = -INFINITY;
    for (unsigned i = 0; i < state->pair; ++i) {
        const float plus = state->pair_means[i][0] + signed_k * state->pair_recoil_rad[i][0];
        const float minus = state->pair_means[i][1] - signed_k * state->pair_recoil_rad[i][1];
        const float gap = plus - minus;
        if (fabsf(gap) > config->pair_gap_nm ||
            k * fmaxf(state->pair_recoil_rad[i][0], state->pair_recoil_rad[i][1]) >
                ZERO_RECOIL * fabsf(gap))
            return false;
        const float mean = .5f * (plus + minus);
        lo = fminf(lo, mean);
        hi = fmaxf(hi, mean);
        sum += mean;
        gap_sum += gap;
    }
    if (hi - lo > config->repeat_nm)
        return false;
    *zero = (float)(sum / state->pair);
    model->positive_nm = (float)(.5 * gap_sum / state->pair);
    return true;
}

static bool pair_complete(const TorqueZeroConfig *config, TorqueZeroState *state, float *zero_nm) {
    const float middle = .5f * state->means[0] + .5f * state->means[1];
    if (!isfinite(middle)) {
        fail(state, CAL_REASON_TORQUE_ZERO_FEEDBACK);
        return false;
    }
    if (fabsf(state->means[0] - state->means[1]) > config->pair_gap_nm) {
        fail(state, CAL_REASON_TORQUE_ZERO_GAP);
        return false;
    }
    if (state->pair == config->pairs) {
        for (unsigned pair = 1; pair < state->pair; ++pair)
            for (unsigned direction = 0; direction < 2; ++direction) {
                state->pair_means[pair - 1][direction] = state->pair_means[pair][direction];
                state->pair_slopes[pair - 1][direction] = state->pair_slopes[pair][direction];
                state->pair_recoil_rad[pair - 1][direction] =
                    state->pair_recoil_rad[pair][direction];
            }
        --state->pair;
    }
    for (unsigned direction = 0; direction < 2; ++direction) {
        state->pair_means[state->pair][direction] = state->means[direction];
        state->pair_slopes[state->pair][direction] = state->slopes[direction];
        state->pair_recoil_rad[state->pair][direction] = state->recoil_rad[direction];
        state->direction_min[direction] = state->direction_max[direction] = state->means[direction];
    }
    ++state->pair;
    state->result_min = state->result_max = middle;
    state->result_sum = 0;
    for (unsigned pair = 0; pair < state->pair; ++pair) {
        const float value = .5f * state->pair_means[pair][0] + .5f * state->pair_means[pair][1];
        state->result_min = fminf(state->result_min, value);
        state->result_max = fmaxf(state->result_max, value);
        state->result_sum += value;
        for (unsigned direction = 0; direction < 2; ++direction) {
            state->direction_min[direction] =
                fminf(state->direction_min[direction], state->pair_means[pair][direction]);
            state->direction_max[direction] =
                fmaxf(state->direction_max[direction], state->pair_means[pair][direction]);
        }
    }
    bool consistent = state->result_max - state->result_min <= config->repeat_nm;
    for (unsigned i = 0; i < 2; ++i)
        consistent = consistent && state->direction_max[i] - state->direction_min[i] <=
                                       config->direction_repeat_nm;
    state->repeat_pending = state->pair == config->pairs && !consistent;
    if (state->pair == config->pairs && consistent) {
        float zero = (float)(state->result_sum / config->pairs);
        TorqueResidualModel model = residual_model(config, state);
        if (!correct_recoil(config, state, &model, &zero)) {
            fail(state, CAL_REASON_TORQUE_ZERO_RECOIL);
            return false;
        }
        if (!isfinite(zero) || fabsf(zero) > 1e6f || !isfinite(model.positive_nm) ||
            fabsf(model.positive_nm) > 1e6f) {
            fail(state, CAL_REASON_TORQUE_ZERO_FEEDBACK);
            return false;
        }
        *zero_nm = zero;
        state->model = model;
        state->active = state->driving = false;
        state->completed = true;
        state->stage = TORQUE_ZERO_COMPLETE;
        return true;
    }
    state->direction = 0;
    state->stage = TORQUE_ZERO_PREPARE;
    return false;
}

bool torque_zero_step(const TorqueZeroConfig *config,
                      TorqueZeroState *state,
                      const TorqueZeroInput *input,
                      float *zero_nm) {
    if (!state || !state->active || !zero_nm)
        return false;
    if (!feedback_valid(input) || input->sensor_gain != state->sensor_gain) {
        fail(state, CAL_REASON_TORQUE_ZERO_FEEDBACK);
        return false;
    }
    const uint32_t elapsed = input->now_us - state->previous_us;
    state->previous_us = input->now_us;
    if (input->now_us - state->started_us >= config->timeout_us) {
        fail(state,
             state->repeat_pending ? CAL_REASON_TORQUE_ZERO_REPEAT
                                   : CAL_REASON_TORQUE_ZERO_TIMEOUT);
        return false;
    }
    if (elapsed > ZERO_STEP_US) {
        fail(state, CAL_REASON_TORQUE_ZERO_TIMEOUT);
        return false;
    }
    if (!elapsed)
        return false;
    const float alpha = (float)elapsed / (20000.0f + (float)elapsed);
    const float square = input->id_a * input->id_a + input->iq_a * input->iq_a;
    state->current_square_a2 += alpha * (square - state->current_square_a2);
    if (state->stage >= TORQUE_ZERO_APPROACH && config->output_step_rad > 0)
        state->approach_extreme = state->direction
                                      ? fmin(state->approach_extreme, input->position_rad)
                                      : fmax(state->approach_extreme, input->position_rad);
    if (state->stage <= TORQUE_ZERO_APPROACH) {
        if (state->stage == TORQUE_ZERO_APPROACH)
            sample_reversal(config, state, input);
        move(config, state, input, (float)elapsed * 1e-6f);
        return false;
    }
    state->driving = false;
    state->effort = state->velocity = state->integral = 0;
    if (state->stage == TORQUE_ZERO_SETTLE) {
        state->settled_us = unpowered(config, state, input) ? state->settled_us + elapsed : 0;
        if (state->settled_us < config->settle_us)
            return false;
        if (fabs(input->position_rad - state->origin) > config->position_tolerance_rad) {
            fail(state, CAL_REASON_TORQUE_ZERO_POSITION);
            return false;
        }
        state->stage = TORQUE_ZERO_SAMPLE;
        state->sample_position = input->position_rad;
        state->sample_started_us = state->last_sample_us = input->now_us;
        state->count = 0;
        state->mean = state->square = state->time_mean = state->time_square = state->time_torque =
            0;
        state->have_sequence = false;
    }
    if (!unpowered(config, state, input)) {
        if (input->pwm_enabled ||
            state->current_square_a2 > config->sample_current_a * config->sample_current_a ||
            hypotf(input->id_a, input->iq_a) > ZERO_CURRENT_PEAK * config->sample_current_a) {
            fail(state, CAL_REASON_TORQUE_ZERO_POWERED);
        } else {
            state->stage = TORQUE_ZERO_SETTLE;
            state->settled_us = state->count = 0;
        }
        return false;
    }
    if (fabs(input->position_rad - state->origin) > config->position_tolerance_rad) {
        fail(state, CAL_REASON_TORQUE_ZERO_POSITION);
        return false;
    }
    if (config->output_step_rad > 0 &&
        fabs(input->position_rad - state->sample_position) >= 8 * config->output_step_rad) {
        state->stage = TORQUE_ZERO_SETTLE;
        state->settled_us = state->count = 0;
        return false;
    }
    if (state->have_sequence && input->sequence == state->previous_sequence) {
        if (input->now_us - state->last_sample_us > ZERO_FRAME_US)
            fail(state, CAL_REASON_TORQUE_ZERO_FEEDBACK);
        return false;
    }
    state->previous_sequence = input->sequence;
    state->last_sample_us = input->now_us;
    state->have_sequence = true;
    const double seconds = (double)(input->now_us - state->sample_started_us) * 1e-6;
    const double torque_delta = input->measured_nm - state->mean;
    const double time_delta = seconds - state->time_mean;
    state->mean += torque_delta / (double)++state->count;
    state->time_mean += time_delta / (double)state->count;
    state->square += torque_delta * (input->measured_nm - state->mean);
    state->time_square += time_delta * (seconds - state->time_mean);
    state->time_torque += time_delta * (input->measured_nm - state->mean);
    if (input->now_us - state->sample_started_us < config->sample_us ||
        state->count < config->samples)
        return false;
    const double variance = state->count > 1 ? state->square / (state->count - 1u) : 0;
    const double drift = state->time_square > 0 ? state->time_torque / state->time_square : 0;
    if (!isfinite(variance) || variance > (double)config->max_std_nm * config->max_std_nm) {
        fail(state, CAL_REASON_TORQUE_ZERO_STD);
        return false;
    }
    if (!isfinite(drift) || fabs(drift) > config->max_drift_nm) {
        fail(state, CAL_REASON_TORQUE_ZERO_DRIFT);
        return false;
    }
    state->means[state->direction] = (float)state->mean;
    const float recoil = (float)fabs(input->position_rad - state->approach_extreme);
    state->recoil_rad[state->direction] =
        config->output_step_rad > 0 && recoil >= 2 * config->output_step_rad ? recoil : 0;
    if (!state->direction) {
        state->direction = 1;
        state->stage = TORQUE_ZERO_PREPARE;
        return false;
    }
    return pair_complete(config, state, zero_nm);
}

uint32_t torque_zero_progress(const TorqueZeroConfig *config, const TorqueZeroState *state) {
    if (state->failed)
        return 0;
    if (state->completed)
        return 1000u;
    if (!state->active)
        return 0;
    const uint32_t legs = 2u * (config->warmup_cycles + config->pairs);
    const uint32_t completed = state->stage == TORQUE_ZERO_WARMUP
                                   ? state->warmup_leg
                                   : 2u * (config->warmup_cycles + state->pair) + state->direction;
    const uint32_t progress = legs ? 1000u * completed / legs : 0;
    return ((uint32_t)state->stage << 16) | (progress < 1000u ? progress : 999u);
}
