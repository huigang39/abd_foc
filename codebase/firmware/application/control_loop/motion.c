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

void motion_position(
    MotionState *motion_state, const ProfileConfig *loop_config, float limit, float dt, bool halt) {
    const double distance = motion_state->goal - motion_state->position;

    const double a = loop_config->deceleration, t = dt;
    const float stopping = (float)(sqrt(a * a * t * t + 2.0 * a * fabs((double)distance)) - a * t);
    const float wanted = halt ? 0.0f : copysignf(fminf(limit, stopping), distance);
    const float old = motion_state->velocity;
    motion_state->velocity =
        motion_ramp(old, wanted, loop_config->acceleration, loop_config->deceleration, dt);
    motion_state->position += ((double)old + motion_state->velocity) * 0.5 * dt;
    if (!halt && fabs(motion_state->goal - motion_state->position) < 1e-6 &&
        fabsf(old) <= loop_config->deceleration * dt &&
        fabsf(motion_state->velocity) < loop_config->deceleration * dt) {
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
