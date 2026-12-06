#include "friction_identification.h"
#include <math.h>

static float clamp(float value, float lo, float hi) {
    return fminf(hi, fmaxf(lo, value));
}

static bool positive(float value) {
    return isfinite(value) && value > 0;
}

bool friction_identification_validate(const FrictionIdentificationConfig *config) {
    return config && positive(config->current_a) && positive(config->speed_rad_s) &&
           positive(config->acceleration_rad_s2) && positive(config->travel_limit_rad) &&
           positive(config->speed_kp * 12) && isfinite(config->speed_ki * 12) && config->speed_ki >= 0 &&
           positive(config->residual_nm) && config->settle_us >= 100000u &&
           config->sample_us >= 500000u && config->timeout_us < 0x80000000u &&
           FRICTION_SPEED_SAMPLES * (config->settle_us + (uint64_t)config->sample_us) +
               FRICTION_STATIC_TRIALS * (config->settle_us + 12000000ull) < config->timeout_us;
}

static void fail(FrictionIdentificationState *state, uint8_t error) {
    state->active = state->completed = false;
    state->effort_nm = state->integral_nm = state->reference_rad_s = 0;
    state->error = error;
}

static bool valid(const FrictionIdentificationInput *input) {
    return input && input->valid && isfinite(input->position_rad) &&
           (uint32_t)(input->now_us - input->position_sample_us) <= 20000u &&
           isfinite(input->speed_rad_s) && isfinite(input->id_a) && isfinite(input->iq_a) &&
           isfinite(input->electromagnetic_nm) && isfinite(input->load_nm) &&
           isfinite(input->minimum_nm) && isfinite(input->maximum_nm) &&
           input->minimum_nm < 0 && input->maximum_nm > 0;
}

bool friction_identification_begin(const FrictionIdentificationConfig *config,
                                   FrictionIdentificationState *state,
                                   const FrictionIdentificationInput *input) {
    if (!state) return false;
    *state = (FrictionIdentificationState){0};
    if (!friction_identification_validate(config) || !valid(input) ||
        fabsf(input->speed_rad_s) > .02f || hypotf(input->id_a, input->iq_a) > .1f) {
        fail(state, 0x50u);
        return false;
    }
    state->started_us = state->previous_us = state->phase_started_us = input->now_us;
    state->origin_rad = state->previous_rad = state->rest_rad = input->position_rad;
    state->mean_speed_rad_s = input->speed_rad_s;
    state->feedback_speed_rad_s = input->speed_rad_s;
    state->filtered_speed_rad_s = input->speed_rad_s;
    state->previous_sample_us = input->position_sample_us;
    state->controller_scale = 1;
    for (unsigned i = 0; i < 6; ++i) state->controller_scales[i] = 1;
    state->fit_error = INFINITY;
    state->active = true;
    return true;
}

void friction_identification_cancel(FrictionIdentificationState *state) {
    if (state) *state = (FrictionIdentificationState){0};
}

static bool static_result(const FrictionIdentificationConfig *config,
                          FrictionIdentificationState *state) {
    for (unsigned direction = 0; direction < 2; ++direction) {
        float values[3] = {state->static_raw[direction], state->static_raw[direction + 2],
                           state->static_raw[direction + 4]};
        for (unsigned i = 0; i < 3; ++i)
            for (unsigned j = i + 1; j < 3; ++j)
                if (values[i] > values[j]) {
                    const float swap = values[i]; values[i] = values[j]; values[j] = swap;
                }
        if (values[2] - values[0] > fmaxf(2 * config->residual_nm, .25f * fabsf(values[1]))) {
            fail(state, 0x58u);
            return false;
        }
        state->static_mean[direction] = values[1];
    }
    if (state->static_mean[0] <= state->static_mean[1]) {
        fail(state, 0x55u);
        return false;
    }
    return true;
}

static bool solve(double matrix[3][4], double output[3], unsigned count) {
    for (unsigned column = 0; column < count; ++column) {
        unsigned pivot = column;
        for (unsigned row = column + 1; row < count; ++row)
            if (fabs(matrix[row][column]) > fabs(matrix[pivot][column])) pivot = row;
        if (fabs(matrix[pivot][column]) < 1e-10) return false;
        for (unsigned i = 0; i < 4; ++i) {
            const double swap = matrix[column][i];
            matrix[column][i] = matrix[pivot][i]; matrix[pivot][i] = swap;
        }
        const double divisor = matrix[column][column];
        for (unsigned i = column; i < 4; ++i) matrix[column][i] /= divisor;
        for (unsigned row = 0; row < count; ++row) {
            if (row == column) continue;
            const double scale = matrix[row][column];
            for (unsigned i = column; i < 4; ++i) matrix[row][i] -= scale * matrix[column][i];
        }
    }
    for (unsigned i = 0; i < count; ++i) output[i] = matrix[i][3];
    return true;
}

static void fit_candidate(const FrictionIdentificationConfig *config,
                          FrictionIdentificationState *state, float stribeck) {
    double matrix[3][4] = {{0}}, coefficients[3];
    float exponential[FRICTION_SPEED_SAMPLES];
    for (unsigned i = 0; i < FRICTION_SPEED_SAMPLES; ++i) {
        const float ratio = state->speed[i] / stribeck;
        exponential[i] = fabsf(ratio) < 8 ? expf(-ratio * ratio) : 0;
        const double sign = state->speed[i] > 0 ? 1 : -1;
        const double basis[3] = {sign * (1 - exponential[i]),
                                 state->speed[i] / config->speed_rad_s, 1 - exponential[i]};
        const double measured = state->torque[i] -
            state->static_mean[state->speed[i] < 0] * exponential[i];
        for (unsigned row = 0; row < 3; ++row) {
            for (unsigned col = 0; col < 3; ++col) matrix[row][col] += basis[row] * basis[col];
            matrix[row][3] += basis[row] * measured;
        }
    }
    double reduced[3][4] = {{matrix[0][0], matrix[0][2], 0, matrix[0][3]},
                            {matrix[2][0], matrix[2][2], 0, matrix[2][3]}, {0}};
    if (!solve(matrix, coefficients, 3)) return;
    if (coefficients[1] < 0) {
        double result[3];
        if (!solve(reduced, result, 2)) return;
        coefficients[0] = result[0]; coefficients[1] = 0; coefficients[2] = result[1];
    }
    const float coulomb = (float)coefficients[0];
    const float viscous = (float)coefficients[1] / config->speed_rad_s;
    const float bias = (float)coefficients[2];
    const float positive_static = state->static_mean[0] - bias;
    const float negative_static = bias - state->static_mean[1];
    if (!isfinite(coulomb) || !isfinite(viscous) || !isfinite(bias) || coulomb < 0 ||
        positive_static < coulomb || negative_static < coulomb ||
        fabsf(bias) > 3 * config->residual_nm) return;
    double square = 0;
    float maximum = 0;
    for (unsigned i = 0; i < FRICTION_SPEED_SAMPLES; ++i) {
        const float peak = state->speed[i] >= 0 ? positive_static : negative_static;
        const float predicted = copysignf(coulomb + (peak - coulomb) * exponential[i],
                                          state->speed[i]) + viscous * state->speed[i] + bias;
        const float error = state->torque[i] - predicted;
        square += error * error;
        maximum = fmaxf(maximum, fabsf(error));
    }
    const float residual = (float)sqrt(square / FRICTION_SPEED_SAMPLES);
    if (isfinite(residual) && residual < state->fit_error && maximum <= 3 * config->residual_nm) {
        state->fit_error = residual;
        state->result = (FrictionIdentificationResult){
            .coulomb_nm = coulomb, .viscous_nm_s = viscous, .bias_nm = bias,
            .residual_nm = residual, .static_positive_nm = positive_static,
            .static_negative_nm = negative_static, .stribeck_rad_s = stribeck};
    }
}

static void static_step(const FrictionIdentificationConfig *config,
                        FrictionIdentificationState *state,
                        const FrictionIdentificationInput *input, uint32_t elapsed) {
    const float dt = elapsed * 1e-6f;
    state->reference_rad_s = state->integral_nm = 0;
    if (state->phase == FRICTION_REST) {
        state->effort_nm = 0;
        if (fabs(input->position_rad - state->rest_rad) > .00001 ||
            fabsf(state->mean_speed_rad_s) > .002f || hypotf(input->id_a, input->iq_a) > .1f) {
            state->stable_us = 0;
            state->rest_rad = input->position_rad;
        } else state->stable_us += elapsed;
        if (state->stable_us < config->settle_us) return;
        if (state->trial == FRICTION_STATIC_TRIALS) {
            if (static_result(config, state)) {
                state->phase = FRICTION_SPEED;
                state->phase_started_us = input->now_us;
            }
        } else {
            state->phase = FRICTION_RAMP;
            state->phase_started_us = input->now_us;
            state->rest_rad = input->position_rad;
            state->moving_us = 0;
            state->ramp_nm = 0;
            state->measured_nm = input->electromagnetic_nm - input->load_nm;
        }
        state->stable_us = 0;
        return;
    }
    const float sign = state->trial & 1u ? -1 : 1;
    const float limit = sign > 0 ? input->maximum_nm : -input->minimum_nm;
    if (!state->moving_us) state->ramp_nm = fminf(limit, state->ramp_nm + limit * dt / 8);
    state->effort_nm = sign * state->ramp_nm;
    state->measured_nm += dt / (.01f + dt) *
        (input->electromagnetic_nm - input->load_nm - state->measured_nm);
    if (sign * (input->position_rad - state->rest_rad) > .001 &&
        sign * state->mean_speed_rad_s > .002f) {
        if (!state->moving_us) state->static_raw[state->trial] = state->measured_nm;
        state->moving_us += elapsed;
        if (state->moving_us >= 100000u) {
            ++state->trial;
            state->phase = FRICTION_REST;
            state->rest_rad = input->position_rad;
            state->effort_nm = 0;
            state->stable_us = 0;
        }
    } else state->moving_us = 0;
    if (state->phase == FRICTION_RAMP && input->now_us - state->phase_started_us > 12000000u)
        fail(state, 0x57u);
}

bool friction_identification_step(const FrictionIdentificationConfig *config,
                                  FrictionIdentificationState *state,
                                  const FrictionIdentificationInput *input) {
    if (!state || !state->active) return false;
    if (!valid(input)) { fail(state, 0x53u); return false; }
    const uint32_t elapsed = input->now_us - state->previous_us;
    state->previous_us = input->now_us;
    const double displacement = input->position_rad - state->previous_rad;
    state->previous_rad = input->position_rad;
    if (input->now_us - state->started_us >= config->timeout_us || elapsed > 20000u) {
        fail(state, 0x51u); return false;
    }
    if (fabs(input->position_rad - state->origin_rad) > config->travel_limit_rad ||
        fabsf(input->speed_rad_s) > config->speed_rad_s * 1.5f + .02f ||
        hypotf(input->id_a, input->iq_a) > config->current_a * 1.25f + .1f) {
        fail(state, 0x52u); return false;
    }
    if (!elapsed) return false;
    const float dt = (float)elapsed * 1e-6f;
    const uint32_t position_elapsed = input->position_sample_us - state->previous_sample_us;
    if (!position_elapsed && displacement != 0) { fail(state, 0x53u); return false; }
    if (position_elapsed) {
        if (position_elapsed > 20000u) { fail(state, 0x53u); return false; }
        state->feedback_speed_rad_s = (float)(displacement / (position_elapsed * 1e-6));
        state->previous_sample_us = input->position_sample_us;
    }
    state->mean_speed_rad_s += dt / (.1f + dt) *
        (state->feedback_speed_rad_s - state->mean_speed_rad_s);
    state->filtered_speed_rad_s += dt / (.002f + dt) *
        (state->feedback_speed_rad_s - state->filtered_speed_rad_s);
    if (state->phase == FRICTION_REST || state->phase == FRICTION_RAMP) {
        state->speed_window_us = input->now_us;
        state->speed_window_rad = input->position_rad;
        state->speed_window_ready = false;
        static_step(config, state, input, elapsed);
        return false;
    }
    if (state->phase == FRICTION_FIT) {
        const float fraction = (float)state->fit_index / (FRICTION_FIT_STEPS - 1);
        fit_candidate(config, state, state->fit_min_rad_s *
            powf(state->fit_max_rad_s / state->fit_min_rad_s, fraction));
        if (++state->fit_index < FRICTION_FIT_STEPS) return false;
        if (!isfinite(state->fit_error)) { fail(state, 0x55u); return false; }
        if (state->fit_error > config->residual_nm) { fail(state, 0x56u); return false; }
        state->active = false;
        state->completed = true;
        return true;
    }
    const float levels[6] = {.02f, .05f, .1f, .2f, .5f, 1};
    const float sign = (state->plateau / 6) & 1u ? -1 : 1;
    const float target = state->phase == FRICTION_STOP ? 0 :
        sign * config->speed_rad_s * levels[5 - state->plateau % 6];
    const float step = config->acceleration_rad_s2 * dt;
    state->reference_rad_s += clamp(target - state->reference_rad_s, -step, step);
    if (state->reference_rad_s != target) {
        state->speed_window_us = input->now_us;
        state->speed_window_rad = input->position_rad;
        state->speed_window_ready = false;
    } else if (input->now_us - state->speed_window_us >= 1000000u) {
        state->settled_speed_rad_s = (float)((input->position_rad - state->speed_window_rad) /
            ((input->now_us - state->speed_window_us) * 1e-6));
        state->speed_window_us = input->now_us;
        state->speed_window_rad = input->position_rad;
        state->speed_window_ready = true;
    }
    const float error = state->reference_rad_s - state->filtered_speed_rad_s;
    const uint32_t adjustment_us = (uint32_t)fmaxf(10000000.f,
        3.f * config->settle_us + 2.f * config->sample_us);
    if (!state->sampling && input->now_us - state->phase_started_us > adjustment_us) {
        if (state->controller_scale >= 12) { fail(state, 0x54u); return false; }
        state->controller_scale = fminf(12, state->controller_scale * 1.5f);
        state->integral_nm = clamp(state->effort_nm -
            config->speed_kp * state->controller_scale * error, input->minimum_nm, input->maximum_nm);
        state->phase_started_us = input->now_us;
        state->stable_us = 0;
    }
    const float kp = config->speed_kp * state->controller_scale;
    const float ki = config->speed_ki * sqrtf(state->controller_scale);
    const float increment = (float)(ki * (state->reference_rad_s * dt - displacement));
    const float integral = clamp(state->integral_nm + increment, input->minimum_nm, input->maximum_nm);
    const float effort = kp * error + integral;
    if (!((effort > input->maximum_nm && increment > 0) ||
          (effort < input->minimum_nm && increment < 0))) state->integral_nm = integral;
    state->effort_nm = clamp(kp * error + state->integral_nm,
                             input->minimum_nm, input->maximum_nm);
    const float tolerance = state->phase == FRICTION_STOP ? .001f :
        fmaxf(.00001f, fabsf(target) * .15f);
    const bool settled = state->reference_rad_s == target && state->speed_window_ready &&
                         fabsf(state->settled_speed_rad_s - target) <= tolerance &&
                         state->effort_nm > input->minimum_nm * .95f &&
                         state->effort_nm < input->maximum_nm * .95f;
    if (!settled && !state->sampling) {
        state->stable_us = 0;
        return false;
    }
    if (state->phase == FRICTION_STOP) {
        state->stable_us += elapsed;
        if (state->stable_us < config->settle_us) return false;
        state->phase = FRICTION_FIT;
        state->effort_nm = state->integral_nm = 0;
        state->fit_min_rad_s = config->speed_rad_s;
        state->fit_max_rad_s = 0;
        for (unsigned i = 0; i < FRICTION_SPEED_SAMPLES; ++i) {
            state->fit_min_rad_s = fminf(state->fit_min_rad_s, fabsf(state->speed[i]));
            state->fit_max_rad_s = fmaxf(state->fit_max_rad_s, fabsf(state->speed[i]));
        }
        state->fit_min_rad_s *= .125f;
        state->fit_max_rad_s *= 2;
        return false;
    }
    if (!state->sampling) {
        state->stable_us += elapsed;
        if (state->stable_us < config->settle_us) return false;
        state->sampling = true;
        state->sample_started_us = input->now_us;
        state->sample_rad = input->position_rad;
        state->count = 0;
        state->speed_mean = state->torque_mean = state->speed_square = state->torque_square = 0;
        state->have_sequence = false;
    }
    if (!state->have_sequence || state->sequence != input->sequence) {
        state->have_sequence = true;
        state->sequence = input->sequence;
        ++state->count;
        const double speed_delta = state->filtered_speed_rad_s - state->speed_mean;
        state->speed_mean += speed_delta / state->count;
        state->speed_square += speed_delta * (state->filtered_speed_rad_s - state->speed_mean);
        const double torque = input->electromagnetic_nm - input->load_nm;
        const double torque_delta = torque - state->torque_mean;
        state->torque_mean += torque_delta / state->count;
        state->torque_square += torque_delta * (torque - state->torque_mean);
    }
    const uint32_t duration = input->now_us - state->sample_started_us;
    if (duration < config->sample_us) return false;
    const float measured_speed = (float)((input->position_rad - state->sample_rad) / (duration * 1e-6));
    if (state->count < 50 || !isfinite(state->torque_mean)) {
        fail(state, 0x54u); return false;
    }
    if (fabsf(measured_speed - target) > tolerance ||
        sqrt(state->torque_square / state->count) > config->residual_nm * 2 ||
        sqrt(state->speed_square / state->count) > fmaxf(.001f, 2 * tolerance)) {
        if (state->controller_scale >= 12) { fail(state, 0x54u); return false; }
        state->sampling = false;
        state->stable_us = 0;
        state->phase_started_us = input->now_us - adjustment_us;
        return false;
    }
    state->speed[state->plateau] = measured_speed;
    state->torque[state->plateau] = (float)state->torque_mean;
    state->controller_scales[state->plateau % 6] = state->controller_scale;
    if (++state->plateau == FRICTION_SPEED_SAMPLES) state->phase = FRICTION_STOP;
    state->controller_scale = state->controller_scales[state->plateau % 6];
    state->integral_nm = clamp(state->effort_nm - config->speed_kp * state->controller_scale *
        (state->reference_rad_s - state->filtered_speed_rad_s), input->minimum_nm, input->maximum_nm);
    state->sampling = false;
    state->stable_us = 0;
    state->speed_window_us = input->now_us;
    state->speed_window_rad = input->position_rad;
    state->speed_window_ready = false;
    state->phase_started_us = input->now_us;
    return false;
}

uint32_t friction_identification_progress(const FrictionIdentificationState *state) {
    const uint32_t fraction = state->completed ? 1000u :
        (state->trial + state->plateau) * 1000u / (FRICTION_STATIC_TRIALS + FRICTION_SPEED_SAMPLES + 1);
    const uint32_t stage = state->error ? 0x5fu : state->completed ? 0x5eu :
        state->phase == FRICTION_REST ? 0x53u : state->phase == FRICTION_RAMP ? 0x54u :
        state->phase == FRICTION_FIT ? 0x55u : state->phase == FRICTION_STOP ? 0x5du :
        state->sampling ? 0x52u : 0x51u;
    return ((uint32_t)state->error << 24) | (stage << 16) | fraction;
}
