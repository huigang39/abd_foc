#include "torque_zero.h"
#include <math.h>

static float clamp(float value, float minimum, float maximum) {
    return fminf(maximum, fmaxf(minimum, value));
}

static bool positive(float value) {
    return isfinite(value) && value > 0;
}

bool torque_zero_validate(const TorqueZeroConfig *config) {
    if (!config || !config->samples || config->samples > 65536u ||
        !config->timeout_us || config->timeout_us >= 0x80000000u ||
        !config->settle_us || !config->sample_us ||
        config->settle_us >= config->timeout_us || config->sample_us >= config->timeout_us ||
        config->pairs < 2u || config->pairs > 8u || config->warmup_cycles > 20u)
        return false;
    return positive(config->max_speed_rad_s) && positive(config->max_std_nm) &&
           positive(config->max_drift_nm) && positive(config->travel_rad) &&
           positive(config->travel_limit_rad) &&
           config->travel_rad < config->travel_limit_rad &&
           positive(config->velocity_rad_s) && positive(config->acceleration_rad_s2) &&
           positive(config->position_tolerance_rad) &&
           config->position_tolerance_rad < config->travel_rad * .25f &&
           positive(config->sample_current_a) && positive(config->speed_kp) &&
           isfinite(config->speed_ki) && config->speed_ki >= 0 &&
           positive(config->pair_gap_nm) && positive(config->repeat_nm) &&
           positive(config->direction_repeat_nm) &&
           2ull * config->pairs * (config->settle_us + (uint64_t)config->sample_us) < config->timeout_us;
}

bool torque_zero_stationary(const TorqueZeroConfig *config, TorqueZeroMotion *state,
                            float motor_speed_rad_s, float output_speed_rad_s,
                            bool motor_valid, bool output_valid, float dt_s) {
    if (!motor_valid || !isfinite(motor_speed_rad_s) ||
        (output_valid && !isfinite(output_speed_rad_s)) || !positive(dt_s)) {
        *state = (TorqueZeroMotion){0};
        return false;
    }
    const float alpha = dt_s / (.02f + dt_s);
    state->motor_speed_rad_s += alpha * (motor_speed_rad_s - state->motor_speed_rad_s);
    state->output_speed_rad_s = output_valid
        ? state->output_speed_rad_s + alpha * (output_speed_rad_s - state->output_speed_rad_s) : 0;
    return fabsf(state->motor_speed_rad_s) <= config->max_speed_rad_s &&
           fabsf(state->output_speed_rad_s) <= config->max_speed_rad_s &&
           fabsf(motor_speed_rad_s) <= 10 * config->max_speed_rad_s;
}

static void fail(TorqueZeroState *state, uint8_t error) {
    state->active = state->driving = state->completed = false;
    state->effort = state->velocity = state->integral = 0;
    state->failed = true;
    state->error = error;
}

static bool feedback_valid(const TorqueZeroInput *input) {
    return input && input->valid && isfinite(input->position_rad) &&
           isfinite(input->speed_rad_s) && isfinite(input->raw_nm) &&
           isfinite(input->id_a) && isfinite(input->iq_a) &&
           isfinite(input->minimum_effort) && isfinite(input->maximum_effort) &&
           input->minimum_effort < 0 && input->maximum_effort > 0;
}

static bool unpowered(const TorqueZeroConfig *config, const TorqueZeroState *state,
                      const TorqueZeroInput *input) {
    return !input->pwm_enabled && input->stationary &&
           state->current_square_a2 <= config->sample_current_a * config->sample_current_a &&
           hypotf(input->id_a, input->iq_a) <= 3 * config->sample_current_a;
}

bool torque_zero_begin(const TorqueZeroConfig *config, TorqueZeroState *state,
                       const TorqueZeroInput *input) {
    if (!state) return false;
    *state = (TorqueZeroState){0};
    if (input) state->current_square_a2 = input->id_a * input->id_a + input->iq_a * input->iq_a;
    if (!torque_zero_validate(config) || !feedback_valid(input) || !unpowered(config, state, input)) {
        fail(state, 0x40u);
        return false;
    }
    state->started_us = state->previous_us = input->now_us;
    state->origin = input->position_rad;
    state->stage = config->warmup_cycles ? TORQUE_ZERO_WARMUP : TORQUE_ZERO_PREPARE;
    state->active = true;
    return true;
}

void torque_zero_cancel(TorqueZeroState *state) {
    *state = (TorqueZeroState){0};
}

static void move(const TorqueZeroConfig *config, TorqueZeroState *state,
                 const TorqueZeroInput *input, float dt) {
    const float offset = state->stage == TORQUE_ZERO_WARMUP
        ? (state->warmup_leg & 1u ? -config->travel_rad : config->travel_rad)
        : state->stage == TORQUE_ZERO_PREPARE
            ? (state->direction ? config->travel_rad : -config->travel_rad) : 0;
    const float error = state->origin + offset - input->position_rad;
    const float tolerance = state->stage == TORQUE_ZERO_APPROACH
        ? .5f * config->position_tolerance_rad
        : fminf(.0001f, .2f * config->position_tolerance_rad);
    float target = 0;
    if (fabsf(error) > tolerance) {
        const float velocity = fminf(config->velocity_rad_s,
            fminf(sqrtf(2 * config->acceleration_rad_s2 * fabsf(error)), 10 * fabsf(error)));
        target = copysignf(velocity, error);
    }
    const float step = config->acceleration_rad_s2 * dt;
    state->velocity += clamp(target - state->velocity, -step, step);
    const float arrival_speed = fminf(config->velocity_rad_s,
        sqrtf(2 * config->acceleration_rad_s2 * config->position_tolerance_rad));
    if (fabsf(error) <= tolerance && fabsf(input->speed_rad_s) <= arrival_speed) {
        if (state->stage == TORQUE_ZERO_WARMUP) {
            if (++state->warmup_leg == 2u * config->warmup_cycles)
                state->stage = TORQUE_ZERO_PREPARE;
        } else if (state->stage == TORQUE_ZERO_PREPARE) {
            state->stage = TORQUE_ZERO_APPROACH;
        } else {
            state->stage = TORQUE_ZERO_SETTLE;
            state->settled_us = 0;
            state->driving = false;
            state->effort = state->integral = 0;
            return;
        }
    }
    const float velocity_error = state->velocity - input->speed_rad_s;
    const float integral = clamp(state->integral + config->speed_ki * velocity_error * dt,
                                 input->minimum_effort, input->maximum_effort);
    const float output = config->speed_kp * velocity_error + integral;
    if (!isfinite(output)) { fail(state, 0x40u); return; }
    if (!((output > input->maximum_effort && velocity_error > 0) ||
          (output < input->minimum_effort && velocity_error < 0))) state->integral = integral;
    state->effort = clamp(config->speed_kp * velocity_error + state->integral,
                           input->minimum_effort, input->maximum_effort);
    state->driving = true;
}

static bool pair_complete(const TorqueZeroConfig *config, TorqueZeroState *state, float *zero_nm) {
    const float middle = .5f * state->means[0] + .5f * state->means[1];
    if (!isfinite(middle)) { fail(state, 0x43u); return false; }
    if (fabsf(state->means[0] - state->means[1]) > config->pair_gap_nm) {
        fail(state, 0x46u); return false;
    }
    if (state->pair == config->pairs) {
        for (unsigned pair = 1; pair < state->pair; ++pair)
            for (unsigned direction = 0; direction < 2; ++direction)
                state->pair_means[pair - 1][direction] = state->pair_means[pair][direction];
        --state->pair;
    }
    for (unsigned direction = 0; direction < 2; ++direction) {
        state->pair_means[state->pair][direction] = state->means[direction];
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
            state->direction_min[direction] = fminf(state->direction_min[direction], state->pair_means[pair][direction]);
            state->direction_max[direction] = fmaxf(state->direction_max[direction], state->pair_means[pair][direction]);
        }
    }
    bool consistent = state->result_max - state->result_min <= config->repeat_nm;
    for (unsigned i = 0; i < 2; ++i)
        consistent = consistent &&
            state->direction_max[i] - state->direction_min[i] <= config->direction_repeat_nm;
    state->repeat_pending = state->pair == config->pairs && !consistent;
    if (state->pair == config->pairs && consistent) {
        *zero_nm = (float)(state->result_sum / config->pairs);
        state->active = state->driving = false;
        state->completed = true;
        state->stage = TORQUE_ZERO_COMPLETE;
        return true;
    }
    state->direction = 0;
    state->stage = TORQUE_ZERO_PREPARE;
    return false;
}

bool torque_zero_step(const TorqueZeroConfig *config, TorqueZeroState *state,
                      const TorqueZeroInput *input, float *zero_nm) {
    if (!state || !state->active || !zero_nm) return false;
    if (!feedback_valid(input)) { fail(state, 0x43u); return false; }
    const uint32_t elapsed = input->now_us - state->previous_us;
    state->previous_us = input->now_us;
    if (input->now_us - state->started_us >= config->timeout_us) {
        fail(state, state->repeat_pending ? 0x47u : 0x41u); return false;
    }
    if (elapsed > 20000u) { fail(state, 0x41u); return false; }
    if (fabsf(input->position_rad - state->origin) > config->travel_limit_rad) {
        fail(state, 0x42u); return false;
    }
    if (!elapsed) return false;
    const float alpha = (float)elapsed / (20000.0f + (float)elapsed);
    const float square = input->id_a * input->id_a + input->iq_a * input->iq_a;
    state->current_square_a2 += alpha * (square - state->current_square_a2);
    if (state->stage <= TORQUE_ZERO_APPROACH) {
        move(config, state, input, (float)elapsed * 1e-6f);
        return false;
    }
    state->driving = false;
    state->effort = state->velocity = state->integral = 0;
    if (state->stage == TORQUE_ZERO_SETTLE) {
        state->settled_us = unpowered(config, state, input) ? state->settled_us + elapsed : 0;
        if (state->settled_us < config->settle_us) return false;
        if (fabsf(input->position_rad - state->origin) > config->position_tolerance_rad) {
            fail(state, 0x42u); return false;
        }
        state->stage = TORQUE_ZERO_SAMPLE;
        state->sample_started_us = state->last_sample_us = input->now_us;
        state->count = 0;
        state->mean = state->square = state->time_mean = state->time_square = state->time_torque = 0;
        state->have_sequence = false;
    }
    if (!unpowered(config, state, input)) {
        if (input->pwm_enabled ||
            state->current_square_a2 > config->sample_current_a * config->sample_current_a ||
            hypotf(input->id_a, input->iq_a) > 3 * config->sample_current_a) {
            fail(state, 0x48u);
        } else {
            state->stage = TORQUE_ZERO_SETTLE;
            state->settled_us = state->count = 0;
        }
        return false;
    }
    if (fabsf(input->position_rad - state->origin) > config->position_tolerance_rad) {
        fail(state, 0x42u); return false;
    }
    if (state->have_sequence && input->sequence == state->previous_sequence) {
        if (input->now_us - state->last_sample_us > 20000u) fail(state, 0x43u);
        return false;
    }
    state->previous_sequence = input->sequence;
    state->last_sample_us = input->now_us;
    state->have_sequence = true;
    const double seconds = (double)(input->now_us - state->sample_started_us) * 1e-6;
    const double torque_delta = input->raw_nm - state->mean;
    const double time_delta = seconds - state->time_mean;
    state->mean += torque_delta / (double)++state->count;
    state->time_mean += time_delta / (double)state->count;
    state->square += torque_delta * (input->raw_nm - state->mean);
    state->time_square += time_delta * (seconds - state->time_mean);
    state->time_torque += time_delta * (input->raw_nm - state->mean);
    if (input->now_us - state->sample_started_us < config->sample_us || state->count < config->samples)
        return false;
    const double variance = state->count > 1 ? state->square / (state->count - 1u) : 0;
    const double drift = state->time_square > 0 ? state->time_torque / state->time_square : 0;
    if (!isfinite(variance) || variance > (double)config->max_std_nm * config->max_std_nm) {
        fail(state, 0x44u); return false;
    }
    if (!isfinite(drift) || fabs(drift) > config->max_drift_nm) {
        fail(state, 0x45u); return false;
    }
    state->means[state->direction] = (float)state->mean;
    if (!state->direction) {
        state->direction = 1;
        state->stage = TORQUE_ZERO_PREPARE;
        return false;
    }
    return pair_complete(config, state, zero_nm);
}

uint32_t torque_zero_progress(const TorqueZeroConfig *config, const TorqueZeroState *state) {
    if (state->failed) return (uint32_t)state->error << 24;
    if (state->completed) return 1000u;
    if (!state->active) return 0;
    const uint32_t legs = 2u * (config->warmup_cycles + config->pairs);
    const uint32_t completed = state->stage == TORQUE_ZERO_WARMUP ? state->warmup_leg
        : 2u * (config->warmup_cycles + state->pair) + state->direction;
    const uint32_t progress = legs ? 1000u * completed / legs : 0;
    return ((uint32_t)state->stage << 16) | (progress < 1000u ? progress : 999u);
}
