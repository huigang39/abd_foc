#ifndef MOTION_H
#define MOTION_H

#include "s_curve.h"
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float acceleration, deceleration, effort_slope, velocity_limit;
    float position_window, velocity_window, effort_window;
    uint32_t target_time_us, smoothing_us;
    int32_t homing_method;
    float home_offset;
    bool trapezoid_forced;
} ProfileConfig;

typedef struct {
    float kp, ki, kd;
    bool full_closed_loop;
} PositionConfig;

typedef struct {
    float velocity_limit_rad_s;
} OpenLoopConfig;

typedef struct {
    SCurve curve;
    double position, goal, queued_goal;
    float velocity, effort;
    float position_integral, forced_velocity;
    uint32_t reached_us, setpoint_sequence;
    bool initialized, busy, queued, acknowledged, homed, homing_error;
} MotionState;

float motion_ramp(float value, float target, float acceleration, float deceleration, float dt);
float motion_velocity(
    MotionState *state, const ProfileConfig *config, float target, float dt, bool halt);
float motion_effort(
    MotionState *state, const ProfileConfig *config, float target, float dt, bool halt);
void motion_position(
    MotionState *state, const ProfileConfig *config, float limit, float dt, bool halt);
bool motion_position_loop(const PositionConfig *config,
                          MotionState *state,
                          double target,
                          double position,
                          float velocity_ff,
                          float velocity,
                          float limit,
                          float dt,
                          float *output);

#endif
