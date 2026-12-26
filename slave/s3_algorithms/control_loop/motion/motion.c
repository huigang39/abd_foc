#include "motion.h"
#include <math.h>

static float clamp(float x, float limit) {
    return fmaxf(-limit, fminf(x, limit));
}

float motion_ramp(float value, float target, float acceleration, float deceleration, float dt) {

    float remaining = dt;
    if (value * target < 0.0f) {
        const float stop = fabsf(value) / deceleration;
        if (stop >= dt)
            return value - copysignf(deceleration * dt, value);
        remaining -= stop;
        value = 0.0f;
    }
    const float rate = fabsf(target) > fabsf(value) ? acceleration : deceleration;
    return value + clamp(target - value, rate * remaining);
}

static float profile_ramp(SCurve *curve,
                          float value,
                          float target,
                          float up,
                          float down,
                          uint32_t smoothing_us,
                          float dt,
                          bool halt) {
    if (!smoothing_us || halt) {
        curve->count = 0;
        return motion_ramp(value, halt ? 0.0f : target, up, down, dt);
    }
    return s_curve_ramp(curve, value, target, up, down, (double)((float)smoothing_us * 1e-6f), dt);
}

float motion_velocity(
    MotionState *state, const ProfileConfig *config, float target, float dt, bool halt) {
    const uint32_t smoothing_us = config->trapezoid_forced ? 0u : config->smoothing_us;
    state->velocity = profile_ramp(&state->curve,
                                   state->velocity,
                                   target,
                                   config->acceleration,
                                   config->deceleration,
                                   smoothing_us,
                                   dt,
                                   halt);
    return state->velocity;
}

float motion_effort(
    MotionState *state, const ProfileConfig *config, float target, float dt, bool halt) {
    const uint32_t smoothing_us = config->trapezoid_forced ? 0u : config->smoothing_us;
    state->effort = profile_ramp(&state->curve,
                                 state->effort,
                                 target,
                                 config->effort_slope,
                                 config->effort_slope,
                                 smoothing_us,
                                 dt,
                                 halt);
    return state->effort;
}

void motion_position(
    MotionState *motion_state, const ProfileConfig *loop_config, float limit, float dt, bool halt) {
    const uint32_t smoothing_us = loop_config->trapezoid_forced ? 0u : loop_config->smoothing_us;
    if (smoothing_us && !halt) {
        const bool finished = s_curve_position(&motion_state->curve,
                                               &motion_state->position,
                                               &motion_state->velocity,
                                               motion_state->goal,
                                               limit,
                                               loop_config->acceleration,
                                               loop_config->deceleration,
                                               (double)((float)smoothing_us * 1e-6f),
                                               dt);
        if (finished)
            motion_state->busy = false;
        return;
    }
    motion_state->curve.count = 0;
    const double distance = motion_state->goal - motion_state->position;
    const float dist_f = (float)distance;
    const float a = loop_config->deceleration, t = dt;
    const float at = a * t;
    const float stopping = sqrtf(at * at + 2.0f * a * fabsf(dist_f)) - at;
    const float wanted = halt ? 0.0f : copysignf(fminf(limit, stopping), dist_f);
    const float old = motion_state->velocity;
    motion_state->velocity =
        motion_ramp(old, wanted, loop_config->acceleration, loop_config->deceleration, dt);
    motion_state->position += (double)((old + motion_state->velocity) * (0.5f * dt));
    if (!halt && fabs(motion_state->goal - motion_state->position) < 1e-6 && fabsf(old) <= at &&
        fabsf(motion_state->velocity) < at) {
        motion_state->position = motion_state->goal;
        motion_state->velocity = 0.0f;
        motion_state->busy = false;
    }
}

bool motion_position_loop(const PositionConfig *loop_config,
                          MotionState *motion_state,
                          double target,
                          double position,
                          float velocity_ff,
                          float velocity,
                          float limit,
                          float dt,
                          float *out) {
    const float error = (float)(target - position);
    const float integral =
        clamp(motion_state->position_integral + loop_config->ki * error * dt, limit);
    const float base =
        velocity_ff + loop_config->kp * error + loop_config->kd * (velocity_ff - velocity);
    const float candidate = base + integral;
    if (!isfinite(error) || !isfinite(candidate) || !isfinite(integral))
        return false;
    if (!((candidate > limit && error > 0) || (candidate < -limit && error < 0)))
        motion_state->position_integral = integral;
    *out = clamp(base + motion_state->position_integral, limit);
    return isfinite(*out);
}
