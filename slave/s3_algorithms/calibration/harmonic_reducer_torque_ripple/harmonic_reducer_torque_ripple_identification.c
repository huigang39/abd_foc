#include "harmonic_reducer_torque_ripple_identification.h"
#include "calibration.h"
#include "detection_limits.h"
#include "fault_bits.h"
#include "math_constants.h"
#include <math.h>
#include <string.h>

static bool valid(const HarmonicReducerTorqueRippleIdentificationInput *input) {
    return input && input->valid && isfinite(input->position_rad) && isfinite(input->phase_rad) &&
           isfinite(input->raw_nm) && isfinite(input->velocity_rad_s) &&
           isfinite(input->minimum_nm) && isfinite(input->maximum_nm) && input->minimum_nm < 0 &&
           input->maximum_nm > 0;
}

bool harmonic_reducer_torque_ripple_identification_validate(
    const HarmonicReducerTorqueRippleIdentificationConfig *config) {
    return config && isfinite(config->current_a) && config->current_a > 0 &&
           isfinite(config->velocity_rad_s) && config->velocity_rad_s >= 0.01f &&
           isfinite(config->acceleration_rad_s2) && config->acceleration_rad_s2 > 0 &&
           isfinite(config->velocity_kp) && config->velocity_kp > 0 &&
           isfinite(config->velocity_ki) && config->velocity_ki >= 0 && isfinite(config->ratio) &&
           config->ratio >= 1 && isfinite(config->residual_nm) && config->residual_nm > 0 &&
           config->settle_us >= 100000u && config->timeout_us >= 1000000u &&
           config->timeout_us < 2000000000u;
}

static bool fail(HarmonicReducerTorqueRippleIdentificationState *state, uint32_t error) {
    state->error = error;
    state->active = false;
    state->effort_nm = 0;
    return false;
}

bool harmonic_reducer_torque_ripple_identification_begin(
    const HarmonicReducerTorqueRippleIdentificationConfig *config,
    HarmonicReducerTorqueRippleIdentificationState *state,
    const HarmonicReducerTorqueRippleIdentificationInput *input) {
    if (!state)
        return false;
    memset(state, 0, sizeof(*state));
    if (!harmonic_reducer_torque_ripple_identification_validate(config) || !valid(input))
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID);
    state->started_us = state->previous_us = state->mean_started_us = input->now_us;
    state->previous_position_rad = state->mean_position_rad = input->position_rad;
    state->mean_velocity_rad_s = input->velocity_rad_s;
    state->sequence = input->sequence;
    state->use_output = input->output_valid && isfinite(input->output_phase_rad) &&
                        fabsf(config->ratio - 1) > .001f && fabsf(config->ratio - 2) > .001f;
    state->active = true;
    return true;
}

void harmonic_reducer_torque_ripple_identification_cancel(
    HarmonicReducerTorqueRippleIdentificationState *state) {
    if (state) {
        state->active = false;
        state->effort_nm = 0;
    }
}

static unsigned sector(double phase, unsigned sectors) {
    phase = fmod(phase, MATH_TAU_F64);
    if (phase < 0)
        phase += MATH_TAU_F64;
    const unsigned index = (unsigned)(phase * sectors / MATH_TAU_F64);
    return index < sectors ? index : 0;
}

static unsigned columns(const HarmonicReducerTorqueRippleIdentificationState *state) {
    return 1 + 2 * (state->use_output ? HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS
                                      : HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND);
}

static void collect(HarmonicReducerTorqueRippleIdentificationState *state,
                    const HarmonicReducerTorqueRippleIdentificationInput *input) {
    HarmonicReducerTorqueRipplePass *pass = &state->pass[state->stage / 2u];
    ++pass->count[sector(input->phase_rad, HARMONIC_REDUCER_TORQUE_RIPPLE_BINS)];
    if (state->use_output) {
        const unsigned bin = sector(input->output_phase_rad, 64);
        pass->output_sectors[bin / 32] |= 1u << (bin % 32);
    }
    harmonic_reducer_torque_harmonic_observe(&pass->fit,
                                             columns(state),
                                             input->phase_rad,
                                             state->use_output ? input->output_phase_rad : NAN,
                                             input->raw_nm);
}

bool harmonic_reducer_torque_ripple_identification_step(
    const HarmonicReducerTorqueRippleIdentificationConfig *config,
    HarmonicReducerTorqueRippleIdentificationState *state,
    const HarmonicReducerTorqueRippleIdentificationInput *input) {
    if (!state || !state->active)
        return false;
    if (!valid(input))
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID);
    const uint32_t elapsed = input->now_us - state->previous_us;
    if (!elapsed || elapsed > HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US)
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_STEP);
    state->previous_us = input->now_us;
    const uint32_t mean_elapsed = input->now_us - state->mean_started_us;
    if (mean_elapsed >= 1000000u) {
        state->mean_velocity_rad_s =
            (float)((input->position_rad - state->mean_position_rad) / (mean_elapsed * 1e-6));
        state->mean_position_rad = input->position_rad;
        state->mean_started_us = input->now_us;
    }
    if (input->now_us - state->started_us > config->timeout_us)
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_TIMEOUT);
    if (fabsf(input->velocity_rad_s) >
        fmaxf(HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT,
              config->velocity_rad_s * HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR))
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY);
    if (state->stage < 4u) {
        const float dt = elapsed * 1e-6f;
        const float target = state->stage == 0u   ? config->velocity_rad_s
                             : state->stage == 2u ? -config->velocity_rad_s
                                                  : 0;
        state->reference_rad_s = s_curve_ramp(&state->trajectory,
                                              state->reference_rad_s,
                                              target,
                                              config->acceleration_rad_s2,
                                              config->acceleration_rad_s2,
                                              .25,
                                              dt);
        const float proportional =
            config->velocity_kp * (state->reference_rad_s - input->velocity_rad_s);
        const double displacement = input->position_rad - state->previous_position_rad;
        const double increment =
            config->velocity_ki * (state->reference_rad_s * (double)dt - displacement);
        state->previous_position_rad = input->position_rad;
        const double proposed = state->integral + increment;
        const double total = proportional + proposed;
        if ((total <= input->maximum_nm || increment < 0) &&
            (total >= input->minimum_nm || increment > 0))
            state->integral = fmax(input->minimum_nm, fmin(input->maximum_nm, proposed));
        state->effort_nm = fmaxf(input->minimum_nm,
                                 fminf(input->maximum_nm, proportional + (float)state->integral));
        const bool settled =
            fabsf(state->mean_velocity_rad_s - target) <=
                config->velocity_rad_s * HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO &&
            !state->trajectory.count && state->reference_rad_s == target;
        const bool sample_velocity_valid =
            fabsf(input->velocity_rad_s - target) <=
            config->velocity_rad_s * HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO;
        state->stable_us = settled ? state->stable_us + elapsed : 0;
        if (state->stage & 1u) {
            if (state->stable_us <= config->settle_us)
                state->release_nm = state->effort_nm;
            if (state->stable_us > config->settle_us) {
                const float u = (state->stable_us - config->settle_us) / 150000.f;
                state->effort_nm = state->release_nm * (1 - calibration_blend(u));
                if (u < 1 || !sample_velocity_valid)
                    return false;
                state->integral = 0;
                ++state->stage;
                state->stable_us = 0;
                state->sampling = false;
                if (state->stage == 4u)
                    state->effort_nm = 0;
            }
        } else if (settled && sample_velocity_valid && state->stable_us >= config->settle_us) {
            if (!state->sampling) {
                state->sampled_travel_rad = 0;
                state->sampling = true;
            }
            if (state->sequence != input->sequence) {
                if (config->velocity_rad_s * config->ratio * 20 * elapsed * 1e-6 >=
                    HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS * MATH_TAU_F64)
                    return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE);
                if (state->use_output &&
                    (!input->output_valid || !isfinite(input->output_phase_rad)))
                    return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID);
                collect(state, input);
                state->sampled_travel_rad += fabs(displacement);
                state->sequence = input->sequence;
            }
            if (state->sampled_travel_rad >= MATH_TAU_F64) {
                ++state->stage;
                state->stable_us = 0;
                state->sampling = false;
            }
        }
        return false;
    }
    state->effort_nm = 0;
    const unsigned n = columns(state);
    if (state->cursor < HARMONIC_REDUCER_TORQUE_RIPPLE_BINS) {
        const unsigned bin = state->cursor++;
        if (state->pass[0].count[bin] < HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES ||
            state->pass[1].count[bin] < HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES)
            return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE);
        return false;
    }
    if (state->cursor < HARMONIC_REDUCER_TORQUE_RIPPLE_BINS + n) {
        const unsigned k = state->cursor++ - HARMONIC_REDUCER_TORQUE_RIPPLE_BINS;
        for (unsigned dir = 0; dir < 2; ++dir) {
            HarmonicReducerTorqueRipplePass *pass = &state->pass[dir];
            if (state->use_output &&
                (pass->output_sectors[0] != UINT32_MAX || pass->output_sectors[1] != UINT32_MAX))
                return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE);
            if (!harmonic_reducer_torque_harmonic_eliminate(&pass->fit, k, n))
                return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE);
        }
        return false;
    }
    double mean[HARMONIC_REDUCER_TORQUE_FIT_DIM] = {0};
    double variance = 0, amplitude = 0;
    for (unsigned dir = 0; dir < 2; ++dir) {
        HarmonicReducerTorqueRipplePass *pass = &state->pass[dir];
        if (!harmonic_reducer_torque_harmonic_solve(&pass->fit, n, mean, &variance))
            return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_RESIDUAL);
    }
    for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i) {
        const double cosine = mean[1 + 2 * i], sine = mean[2 + 2 * i];
        state->result.cosine_nm[i] = (float)cosine;
        state->result.sine_nm[i] = (float)sine;
        amplitude += hypot(cosine, sine);
    }
    state->residual_nm = (float)sqrt(variance);
    if (!isfinite(state->residual_nm) || state->residual_nm > config->residual_nm ||
        !isfinite(amplitude) ||
        amplitude >
            HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE * fmin(-input->minimum_nm, input->maximum_nm))
        return fail(state, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_RESIDUAL);
    state->result.limit_nm = fmaxf(.001f, (float)amplitude * 1.25f);
    state->zero_nm = (float)mean[0];
    state->completed = true;
    state->active = false;
    return true;
}

uint32_t harmonic_reducer_torque_ripple_identification_progress(
    const HarmonicReducerTorqueRippleIdentificationState *state) {
    if (state->completed)
        return 1000u | (5u << 16);
    if (state->error)
        return 0;
    const uint32_t travel = (uint32_t)(400 * fmin(1, state->sampled_travel_rad / MATH_TAU_F64));
    const uint32_t progress =
        state->stage == 0u   ? travel
        : state->stage == 1u ? 400u
        : state->stage == 2u ? 450u + (state->sampling ? travel : 0u)
        : state->stage == 3u
            ? 850u
            : 900u + state->cursor * 99u / (HARMONIC_REDUCER_TORQUE_RIPPLE_BINS + columns(state));
    return progress | ((state->stage + 1u) << 16);
}
