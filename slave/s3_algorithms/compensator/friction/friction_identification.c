#include "detection_limits.h"
#include "fault_bits.h"
#include "friction_identification.h"
#include "calibration.h"
#include <math.h>

static const float levels[FRICTION_LEVELS] = {.02f, .05f, .10f, .20f, .50f, 1, 2, 3.5f, 5};

static float clamp(float value, float lo, float hi) {
    return fminf(hi, fmaxf(lo, value));
}

static bool positive(float value) {
    return isfinite(value) && value > 0;
}

bool friction_identification_validate(const FrictionIdentificationConfig *config) {
    if (!config || config->model > FRICTION_MODEL_LUGRE)
        return false;
    const uint64_t static_time = config->model == FRICTION_MODEL_COULOMB_VISCOUS
                                     ? 0u
                                     : (FRICTION_STATIC_TRIALS + FRICTION_PRELOAD_TRIALS) *
                                           (config->settle_us + (uint64_t)FRICTION_RAMP_US);
    return positive(config->current_a) && positive(config->velocity_rad_s) &&
           positive(config->acceleration_rad_s2) && positive(config->velocity_kp * 12) &&
           isfinite(config->velocity_ki * 12) && config->velocity_ki >= 0 &&
           positive(config->residual_a) && config->settle_us >= 100000u &&
           config->sample_us >= 500000u && config->timeout_us < 0x80000000u &&
           FRICTION_VELOCITY_SAMPLES * (config->settle_us + (uint64_t)config->sample_us) +
                   static_time <
               config->timeout_us;
}

static void fail(FrictionIdentificationState *state, uint8_t error) {
    state->active = state->completed = false;
    state->effort_a = state->integral_a = state->reference_rad_s = 0;
    state->error = error;
}

static bool valid(const FrictionIdentificationInput *input) {
    return input && input->valid && isfinite(input->position_rad) &&
           (uint32_t)(input->now_us - input->position_sample_us) <= FRICTION_FEEDBACK_US &&
           isfinite(input->velocity_rad_s) && isfinite(input->id_a) && isfinite(input->iq_a) &&
           positive(input->limit_a);
}

bool friction_identification_begin(const FrictionIdentificationConfig *config,
                                   FrictionIdentificationState *state,
                                   const FrictionIdentificationInput *input) {
    if (!state)
        return false;
    *state = (FrictionIdentificationState){0};
    if (!friction_identification_validate(config) || !valid(input) ||
        fabsf(input->velocity_rad_s) > FRICTION_IDLE_VELOCITY ||
        hypotf(input->id_a, input->iq_a) > FRICTION_IDLE_CURRENT) {
        fail(state, CAL_REASON_FRICTION_PRECONDITION);
        return false;
    }
    state->started_us = state->previous_us = state->phase_started_us = input->now_us;
    for (unsigned i = 0; i < FRICTION_LEVELS; ++i)
        if (levels[i] <= config->velocity_rad_s)
            state->sample_count += 4;
    if (state->sample_count < 12) {
        fail(state, CAL_REASON_FRICTION_PRECONDITION);
        return false;
    }
    state->previous_rad = state->rest_rad = input->position_rad;
    state->mean_velocity_rad_s = input->velocity_rad_s;
    state->feedback_velocity_rad_s = input->velocity_rad_s;
    state->filtered_velocity_rad_s = input->velocity_rad_s;
    state->previous_sample_us = input->position_sample_us;
    state->controller_scale = 1;
    state->fit_error = INFINITY;
    state->dynamic.best = INFINITY;
    state->model = (uint8_t)config->model;
    if (config->model == FRICTION_MODEL_COULOMB_VISCOUS) {
        state->phase = FRICTION_VELOCITY;
        state->conditioned = true;
        state->trial = FRICTION_STATIC_TRIALS;
    }
    state->active = true;
    return true;
}

void friction_identification_cancel(FrictionIdentificationState *state) {
    if (state)
        *state = (FrictionIdentificationState){0};
}

static bool static_result(const FrictionIdentificationConfig *config,
                          FrictionIdentificationState *state) {
    for (unsigned direction = 0; direction < 2; ++direction) {
        float values[3] = {state->static_raw[direction],
                           state->static_raw[direction + 2],
                           state->static_raw[direction + 4]};
        for (unsigned i = 0; i < 3; ++i)
            for (unsigned j = i + 1; j < 3; ++j)
                if (values[i] > values[j]) {
                    const float swap = values[i];
                    values[i] = values[j];
                    values[j] = swap;
                }
        if (values[2] - values[0] > fmaxf(FRICTION_SPREAD_FACTOR * config->residual_a,
                                          FRICTION_SPREAD * fabsf(values[1]))) {
            fail(state, CAL_REASON_FRICTION_STATIC_SPREAD);
            return false;
        }
        state->static_mean[direction] = values[1];
    }
    if (state->static_mean[0] <= state->static_mean[1]) {
        fail(state, CAL_REASON_FRICTION_FIT);
        return false;
    }
    return true;
}

static bool solve(double matrix[5][6], double output[5], unsigned count) {
    for (unsigned column = 0; column < count; ++column) {
        unsigned pivot = column;
        for (unsigned row = column + 1; row < count; ++row)
            if (fabs(matrix[row][column]) > fabs(matrix[pivot][column]))
                pivot = row;
        if (fabs(matrix[pivot][column]) < 1e-10)
            return false;
        for (unsigned i = 0; i < 6; ++i) {
            const double swap = matrix[column][i];
            matrix[column][i] = matrix[pivot][i];
            matrix[pivot][i] = swap;
        }
        const double divisor = matrix[column][column];
        for (unsigned i = column; i < 6; ++i)
            matrix[column][i] /= divisor;
        for (unsigned row = 0; row < count; ++row) {
            if (row == column)
                continue;
            const double scale = matrix[row][column];
            for (unsigned i = column; i < 6; ++i)
                matrix[row][i] -= scale * matrix[column][i];
        }
    }
    for (unsigned i = 0; i < count; ++i)
        output[i] = matrix[i][5];
    return true;
}

static void fit_candidate(const FrictionIdentificationConfig *config,
                          FrictionIdentificationState *state,
                          float stribeck) {
    double normal[5][6] = {{0}}, coefficients[5];
    float exponential[FRICTION_VELOCITY_SAMPLES];
    for (unsigned i = 0; i < state->sample_count + 2; ++i) {
        const bool ramp = i >= state->sample_count;
        const float v = ramp ? 0 : state->velocity[i];
        const bool negative = ramp ? i != state->sample_count : v < 0;
        const float ratio = v / stribeck;
        const float e = fabsf(ratio) < 8 ? expf(-ratio * ratio) : 0;
        if (!ramp)
            exponential[i] = e;
        const double row[6] = {negative ? -1 : 1,
                               v / config->velocity_rad_s,
                               1,
                               negative ? 0 : e,
                               negative ? -e : 0,
                               ramp ? state->static_mean[negative] : state->current[i]};
        for (unsigned j = 0; j < 5; ++j)
            for (unsigned k = j; k < 6; ++k)
                normal[j][k] += row[j] * row[k];
    }
    for (unsigned j = 0; j < 5; ++j)
        for (unsigned k = 0; k < j; ++k)
            normal[j][k] = normal[k][j];
    for (unsigned pass = 0; pass < 4; ++pass) {
        double matrix[5][6];
        for (unsigned j = 0; j < 5; ++j)
            for (unsigned k = 0; k < 6; ++k)
                matrix[j][k] = normal[j][k];
        if (!solve(matrix, coefficients, 5))
            return;
        unsigned bound = 0;
        for (unsigned j = 1; j < 5; ++j)
            if (j != 2 && coefficients[j] < 0 && (!bound || coefficients[j] < coefficients[bound]))
                bound = j;
        if (!bound)
            break;
        for (unsigned j = 0; j < 5; ++j)
            normal[bound][j] = normal[j][bound] = 0;
        normal[bound][bound] = 1;
        normal[bound][5] = 0;
    }
    const float coulomb = (float)coefficients[0];
    const float viscous = (float)coefficients[1] / config->velocity_rad_s;
    const float bias = (float)coefficients[2];
    const float positive_static = coulomb + (float)coefficients[3];
    const float negative_static = coulomb + (float)coefficients[4];
    if (!isfinite(coulomb) || !isfinite(viscous) || !isfinite(bias) || coulomb < 0 ||
        positive_static < coulomb || negative_static < coulomb ||
        fabsf(bias) > FRICTION_PEAK_FACTOR * config->residual_a)
        return;
    const float ep = positive_static + bias - state->static_mean[0];
    const float en = -negative_static + bias - state->static_mean[1];
    double square = ep * ep + en * en;
    float maximum = fmaxf(fabsf(ep), fabsf(en));
    for (unsigned i = 0; i < state->sample_count; ++i) {
        const float peak = state->velocity[i] >= 0 ? positive_static : negative_static;
        const float predicted =
            copysignf(coulomb + (peak - coulomb) * exponential[i], state->velocity[i]) +
            viscous * state->velocity[i] + bias;
        const float error = state->current[i] - predicted;
        square += error * error;
        maximum = fmaxf(maximum, fabsf(error));
    }
    const float residual = (float)sqrt(square / (state->sample_count + 2));
    if (isfinite(residual) && residual < state->fit_error &&
        maximum <= FRICTION_PEAK_FACTOR * config->residual_a) {
        state->fit_error = residual;
        state->result = (FrictionIdentificationResult){.coulomb_a = coulomb,
                                                       .viscous_a_s = viscous,
                                                       .bias_a = bias,
                                                       .residual_a = residual,
                                                       .static_positive_a = positive_static,
                                                       .static_negative_a = negative_static,
                                                       .stribeck_rad_s = stribeck};
    }
}

static void fit_coulomb_viscous(const FrictionIdentificationConfig *config,
                                FrictionIdentificationState *state) {
    double normal[5][6] = {{0}}, coefficients[5] = {0};
    for (unsigned i = 0; i < state->sample_count; ++i) {
        const float v = state->velocity[i];
        const double row[3] = {v < 0 ? -1 : 1, v / config->velocity_rad_s, 1};
        for (unsigned j = 0; j < 3; ++j) {
            for (unsigned k = j; k < 3; ++k)
                normal[j][k] += row[j] * row[k];
            normal[j][5] += row[j] * state->current[i];
        }
    }
    for (unsigned j = 0; j < 3; ++j)
        for (unsigned k = 0; k < j; ++k)
            normal[j][k] = normal[k][j];
    for (unsigned pass = 0; pass < 2; ++pass) {
        double matrix[5][6];
        for (unsigned j = 0; j < 5; ++j)
            for (unsigned k = 0; k < 6; ++k)
                matrix[j][k] = normal[j][k];
        if (!solve(matrix, coefficients, 3))
            return;
        if (coefficients[1] >= 0)
            break;
        for (unsigned j = 0; j < 3; ++j)
            normal[1][j] = normal[j][1] = 0;
        normal[1][1] = 1;
        normal[1][5] = 0;
    }
    const float coulomb = (float)coefficients[0];
    const float viscous = (float)coefficients[1] / config->velocity_rad_s;
    const float bias = (float)coefficients[2];
    if (!isfinite(coulomb) || !isfinite(viscous) || !isfinite(bias) || coulomb < 0 || viscous < 0 ||
        fabsf(bias) > FRICTION_PEAK_FACTOR * config->residual_a)
        return;
    double square = 0;
    float maximum = 0;
    for (unsigned i = 0; i < state->sample_count; ++i) {
        const float predicted =
            copysignf(coulomb, state->velocity[i]) + viscous * state->velocity[i] + bias;
        const float error = state->current[i] - predicted;
        square += error * error;
        maximum = fmaxf(maximum, fabsf(error));
    }
    const float residual = (float)sqrt(square / state->sample_count);
    if (isfinite(residual) && maximum <= FRICTION_PEAK_FACTOR * config->residual_a) {
        state->fit_error = residual;
        state->result = (FrictionIdentificationResult){
            .coulomb_a = coulomb, .viscous_a_s = viscous, .bias_a = bias, .residual_a = residual};
    }
}

static void capture_interval(FrictionIdentificationState *state,
                             const FrictionIdentificationInput *input,
                             uint32_t elapsed) {
    state->current_integral += input->iq_a * elapsed;
    state->interval_us += elapsed;
    if (state->interval_us < 4000u)
        return;
    FrictionTransient *trace = &state->transient[state->trial];
    const float dt = state->interval_us * 1e-6f;
    trace->samples[trace->next] =
        (FrictionInterval){dt,
                           (float)((input->position_rad - state->interval_rad) / dt),
                           state->current_integral / state->interval_us};
    trace->next = (trace->next + 1) % FRICTION_TRANSIENT_SAMPLES;
    if (trace->count < FRICTION_TRANSIENT_SAMPLES)
        ++trace->count;
    state->interval_us = 0;
    state->current_integral = 0;
    state->interval_rad = input->position_rad;
}

static void static_step(const FrictionIdentificationConfig *config,
                        FrictionIdentificationState *state,
                        const FrictionIdentificationInput *input,
                        uint32_t elapsed) {
    const float dt = elapsed * 1e-6f;
    state->reference_rad_s = state->integral_a = 0;
    if (state->phase == FRICTION_REST) {
        state->effort_a = 0;
        if (fabs(input->position_rad - state->rest_rad) > .00001 ||
            fabsf(state->mean_velocity_rad_s) > .002f || hypotf(input->id_a, input->iq_a) > .1f) {
            state->stable_us = 0;
            state->rest_rad = input->position_rad;
        } else
            state->stable_us += elapsed;
        if (state->stable_us < config->settle_us)
            return;
        if (state->trial == FRICTION_STATIC_TRIALS) {
            if (static_result(config, state)) {
                state->phase = FRICTION_VELOCITY;
                state->phase_started_us = input->now_us;
            }
        } else {
            state->phase = FRICTION_RAMP;
            state->phase_started_us = input->now_us;
            state->rest_rad = input->position_rad;
            state->moving_us = 0;
            state->ramp_a = 0;
            state->measured_a = input->iq_a;
            state->interval_rad = input->position_rad;
            state->current_integral = 0;
            state->interval_us = 0;
        }
        state->stable_us = 0;
        return;
    }
    const float sign = state->trial & 1u ? -1 : 1;
    const float limit = fminf(input->limit_a, config->current_a);
    capture_interval(state, input, elapsed);
    if (!state->moving_us)
        state->ramp_a = fminf(limit, state->ramp_a + limit * dt / 8);
    state->effort_a = sign * state->ramp_a;
    state->measured_a += dt / (.01f + dt) * (input->iq_a - state->measured_a);
    const double travel = sign * (input->position_rad - state->rest_rad);
    if (!state->moving_us && travel > FRICTION_START_RAD + state->recoil_rad &&
        sign * state->mean_velocity_rad_s > FRICTION_START_VELOCITY &&
        sign * state->measured_a > 0) {
        state->static_raw[state->trial] = state->measured_a;
        state->release_travel_rad = (float)travel;
        state->moving_us = elapsed;
        state->sample_started_us = input->position_sample_us;
    } else if (state->moving_us) {
        const uint32_t coast_us = input->position_sample_us - state->sample_started_us;
        state->effort_a *= 1 - calibration_blend(coast_us / 16000.f);
        if (coast_us < 16000u)
            return;
        const bool settled = coast_us >= 48000u;
        if (settled || travel < .0001)
            state->recoil_rad = fmaxf(state->recoil_rad,
                                      clamp(state->release_travel_rad - (float)travel, 0, .0015f));
        if (travel < .0001 || (settled && travel < .0003)) {
            state->moving_us = 0;
            state->ramp_a = 0;
            state->rest_rad = state->interval_rad = input->position_rad;
            state->current_integral = 0;
            state->interval_us = 0;
            state->transient[state->trial].count = state->transient[state->trial].next = 0;
        } else if (settled) {
            ++state->trial;
            if (!state->conditioned && state->trial == FRICTION_PRELOAD_TRIALS) {
                state->conditioned = true;
                state->trial = 0;
                for (unsigned i = 0; i < FRICTION_PRELOAD_TRIALS; ++i)
                    state->transient[i].count = state->transient[i].next = 0;
            }
            state->phase = FRICTION_REST;
            state->rest_rad = input->position_rad;
            state->stable_us = 0;
        }
    }
    if (state->phase == FRICTION_RAMP && input->now_us - state->phase_started_us > FRICTION_RAMP_US)
        fail(state, CAL_REASON_FRICTION_STATIC_TIMEOUT);
}

bool friction_identification_step(const FrictionIdentificationConfig *config,
                                  FrictionIdentificationState *state,
                                  const FrictionIdentificationInput *input) {
    if (!state || !state->active)
        return false;
    if (!valid(input)) {
        fail(state, CAL_REASON_FRICTION_FEEDBACK);
        return false;
    }
    const uint32_t elapsed = input->now_us - state->previous_us;
    state->previous_us = input->now_us;
    const double displacement = input->position_rad - state->previous_rad;
    state->previous_rad = input->position_rad;
    if (input->now_us - state->started_us >= config->timeout_us || elapsed > FRICTION_STEP_US) {
        fail(state, CAL_REASON_FRICTION_TIMEOUT);
        return false;
    }
    const float limit_a = fminf(input->limit_a, config->current_a);
    const float current_norm = hypotf(input->id_a, input->iq_a);
    const float soft_limit = limit_a * 1.15f + fminf(0.35f, 0.35f * limit_a);
    const float hard_limit = limit_a * 1.5f + fminf(1.0f, limit_a);
    if (fabsf(input->velocity_rad_s) >
            config->velocity_rad_s * FRICTION_VELOCITY_FACTOR + FRICTION_VELOCITY_MARGIN ||
        current_norm > hard_limit) {
        fail(state, CAL_REASON_FRICTION_LIMIT);
        return false;
    }
    if (current_norm > soft_limit) {
        state->overcurrent_us += elapsed;
        if (state->overcurrent_us >= 5000u) {
            fail(state, CAL_REASON_FRICTION_LIMIT);
            return false;
        }
    } else {
        state->overcurrent_us = 0u;
    }
    if (!elapsed)
        return false;
    const float dt = (float)elapsed * 1e-6f;
    const uint32_t position_elapsed = input->position_sample_us - state->previous_sample_us;
    if (!position_elapsed && displacement != 0) {
        fail(state, CAL_REASON_FRICTION_FEEDBACK);
        return false;
    }
    if (position_elapsed) {
        if (position_elapsed > FRICTION_FEEDBACK_US) {
            fail(state, CAL_REASON_FRICTION_FEEDBACK);
            return false;
        }
        state->feedback_velocity_rad_s = (float)(displacement / (position_elapsed * 1e-6));
        state->previous_sample_us = input->position_sample_us;
    }
    state->mean_velocity_rad_s +=
        dt / (.1f + dt) * (state->feedback_velocity_rad_s - state->mean_velocity_rad_s);
    state->filtered_velocity_rad_s +=
        dt / (.002f + dt) * (state->feedback_velocity_rad_s - state->filtered_velocity_rad_s);
    if (state->phase == FRICTION_REST || state->phase == FRICTION_RAMP) {
        state->velocity_window_us = input->now_us;
        state->velocity_window_rad = input->position_rad;
        state->velocity_window_ready = false;
        static_step(config, state, input, elapsed);
        return false;
    }
    if (state->phase == FRICTION_FIT && config->model == FRICTION_MODEL_COULOMB_VISCOUS) {
        fit_coulomb_viscous(config, state);
        if (!isfinite(state->fit_error)) {
            fail(state, CAL_REASON_FRICTION_FIT);
            return false;
        }
        if (state->fit_error > config->residual_a) {
            fail(state, CAL_REASON_FRICTION_RESIDUAL);
            return false;
        }
        state->active = false;
        state->completed = true;
        return true;
    }
    if (state->phase == FRICTION_FIT && state->fit_index < FRICTION_FIT_STEPS) {
        const float fraction = (float)state->fit_index / (FRICTION_FIT_STEPS - 1);
        fit_candidate(config,
                      state,
                      state->fit_min_rad_s *
                          powf(state->fit_max_rad_s / state->fit_min_rad_s, fraction));
        if (++state->fit_index < FRICTION_FIT_STEPS)
            return false;
        if (!isfinite(state->fit_error)) {
            fail(state, CAL_REASON_FRICTION_FIT);
            return false;
        }
        if (state->fit_error > config->residual_a) {
            fail(state, CAL_REASON_FRICTION_RESIDUAL);
            return false;
        }
        if (config->model == FRICTION_MODEL_STRIBECK) {
            state->active = false;
            state->completed = true;
            return true;
        }
        return false;
    }
    if (state->phase == FRICTION_FIT) {
        if (!friction_dynamic_fit_step(state, config->residual_a))
            return false;
        state->active = false;
        state->completed = true;
        return true;
    }
    const bool stopping = state->phase == FRICTION_STOP;
    const float target = stopping ? 0
                                  : (state->plateau & 1u ? -1 : 1) *
                                        levels[(state->plateau / 2) % (state->sample_count / 4)];
    state->reference_rad_s = s_curve_ramp(&state->trajectory,
                                          state->reference_rad_s,
                                          target,
                                          config->acceleration_rad_s2,
                                          config->acceleration_rad_s2,
                                          .25,
                                          dt);
    if (stopping && !state->trajectory.count && state->reference_rad_s == 0) {
        if (!state->stable_us)
            state->stop_current_a = state->effort_a;
        state->stable_us += elapsed;
        const float u = fminf(1, state->stable_us / 150000.f);
        state->effort_a = state->stop_current_a * (1 - calibration_blend(u));
        if (u < 1 || fabsf(state->filtered_velocity_rad_s) > .01f)
            return false;
        state->phase = FRICTION_FIT;
        state->effort_a = state->integral_a = 0;
        state->reference_rad_s = 0;
        state->fit_min_rad_s = config->velocity_rad_s;
        state->fit_max_rad_s = 0;
        for (unsigned i = 0; i < state->sample_count; ++i) {
            state->fit_min_rad_s = fminf(state->fit_min_rad_s, fabsf(state->velocity[i]));
            state->fit_max_rad_s = fmaxf(state->fit_max_rad_s, fabsf(state->velocity[i]));
        }
        state->fit_min_rad_s *= .125f;
        state->fit_max_rad_s *= 2;
        return false;
    }
    if (state->trajectory.count || state->reference_rad_s != target) {
        state->velocity_window_us = input->now_us;
        state->velocity_window_rad = input->position_rad;
        state->velocity_window_ready = false;
    } else if (input->now_us - state->velocity_window_us >= 1000000u) {
        state->settled_velocity_rad_s =
            (float)((input->position_rad - state->velocity_window_rad) /
                    ((input->now_us - state->velocity_window_us) * 1e-6));
        state->velocity_window_us = input->now_us;
        state->velocity_window_rad = input->position_rad;
        state->velocity_window_ready = true;
    }
    const float error = state->reference_rad_s - state->filtered_velocity_rad_s;
    const uint32_t adjustment_us = (uint32_t)fmaxf(
        FRICTION_ADJUST_US, 3.f * (3.f * config->settle_us + 2.f * config->sample_us));
    if (!state->sampling && input->now_us - state->phase_started_us > adjustment_us) {
        fail(state, CAL_REASON_FRICTION_STABILITY);
        return false;
    }
    const float scale = clamp(sqrtf(.25f / fmaxf(.02f, fabsf(state->reference_rad_s))), 1, 4);
    const float kp = config->velocity_kp * scale;
    const float ki = config->velocity_ki * scale * scale * sqrtf(scale);
    state->integral_a =
        clamp(state->integral_a + config->velocity_kp * (state->controller_scale - scale) * error,
              -limit_a,
              limit_a);
    state->controller_scale = scale;
    const float increment = (float)(ki * (state->reference_rad_s * dt - displacement));
    const float integral = clamp(state->integral_a + increment, -limit_a, limit_a);
    const float effort = kp * error + integral;
    if (!((effort > limit_a && increment > 0) || (effort < -limit_a && increment < 0)))
        state->integral_a = integral;
    state->effort_a = clamp(kp * error + state->integral_a, -limit_a, limit_a);
    if (stopping)
        return false;
    const float tolerance = fabsf(target) * FRICTION_VELOCITY_TOLERANCE;
    const bool settled = state->reference_rad_s == target && state->velocity_window_ready &&
                         fabsf(state->settled_velocity_rad_s - target) <= tolerance &&
                         fabsf(state->effort_a) < limit_a * .95f;
    if (!settled && !state->sampling) {
        state->stable_us = 0;
        return false;
    }
    if (!state->sampling) {
        state->stable_us += elapsed;
        if (state->stable_us < config->settle_us)
            return false;
        state->sampling = true;
        state->sample_started_us = input->now_us;
        state->sample_rad = input->position_rad;
        state->count = 0;
        state->velocity_mean = state->current_mean = state->velocity_square =
            state->current_square = 0;
        state->have_sequence = false;
    }
    if (!state->have_sequence || state->sequence != input->sequence) {
        state->have_sequence = true;
        state->sequence = input->sequence;
        ++state->count;
        const double velocity_delta = state->filtered_velocity_rad_s - state->velocity_mean;
        state->velocity_mean += velocity_delta / state->count;
        state->velocity_square +=
            velocity_delta * (state->filtered_velocity_rad_s - state->velocity_mean);
        const double current = input->iq_a;
        const double current_delta = current - state->current_mean;
        state->current_mean += current_delta / state->count;
        state->current_square += current_delta * (current - state->current_mean);
    }
    const uint32_t duration = input->now_us - state->sample_started_us;
    if (duration < config->sample_us)
        return false;
    const float measured_velocity =
        (float)((input->position_rad - state->sample_rad) / (duration * 1e-6));
    if (state->count < FRICTION_MIN_SAMPLES || !isfinite(state->current_mean)) {
        fail(state, CAL_REASON_FRICTION_STABILITY);
        return false;
    }
    if (fabsf(measured_velocity - target) > tolerance ||
        sqrt(state->current_square / state->count) >
            config->residual_a * FRICTION_DEVIATION_FACTOR) {
        state->sampling = false;
        state->stable_us = 0;
        return false;
    }
    state->velocity[state->plateau] = measured_velocity;
    state->current[state->plateau] = (float)state->current_mean;
    if (++state->plateau == state->sample_count)
        state->phase = FRICTION_STOP;
    state->sampling = false;
    state->stable_us = 0;
    state->velocity_window_us = input->now_us;
    state->velocity_window_rad = input->position_rad;
    state->velocity_window_ready = false;
    state->phase_started_us = input->now_us;
    return false;
}

uint32_t friction_identification_progress(const FrictionIdentificationState *state) {
    const uint32_t done =
        state->model == FRICTION_MODEL_COULOMB_VISCOUS
            ? state->plateau
            : state->trial + state->plateau + (state->conditioned ? FRICTION_PRELOAD_TRIALS : 0);
    const uint32_t total =
        state->model == FRICTION_MODEL_COULOMB_VISCOUS
            ? state->sample_count + 1
            : FRICTION_PRELOAD_TRIALS + FRICTION_STATIC_TRIALS + state->sample_count + 1;
    const uint32_t fraction = state->completed ? 1000u : done * 1000u / total;
    const uint32_t stage = state->error                    ? 0x5fu
                           : state->completed              ? 0x5eu
                           : state->phase == FRICTION_REST ? 0x53u
                           : state->phase == FRICTION_RAMP ? 0x54u
                           : state->phase == FRICTION_FIT  ? 0x55u
                           : state->phase == FRICTION_STOP ? 0x5du
                           : state->sampling               ? 0x52u
                                                           : 0x51u;
    return (stage << 16) | fraction;
}
