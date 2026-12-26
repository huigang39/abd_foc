#include "motion.h"
#include <assert.h>
#include <math.h>

static const ProfileConfig config = {.velocity_limit = 0.3f,
                                     .acceleration = 0.5f,
                                     .deceleration = 1.0f,
                                     .effort_slope = 0.8f,
                                     .smoothing_us = 50000};

static void position_move(double distance, double start, float velocity, float dt) {
    MotionState state = {
        .position = start, .goal = start + distance, .busy = true, .velocity = velocity};
    const double jerk_limit = config.deceleration * 1e6 / config.smoothing_us;
    double previous_rate = 0;
    for (int i = 0; i < 250000 && state.busy; ++i) {
        const double before = state.position;
        const float old = state.velocity;
        motion_position(&state, &config, config.velocity_limit, dt, false);
        assert(isfinite(state.position) && isfinite(state.velocity));
        assert(fabsf(state.velocity) <= config.velocity_limit);
        assert(fabs(state.position - before) <= config.velocity_limit * dt + 1e-8);
        const double rate = (state.velocity - old) / dt;
        assert(fabs(rate) <= config.deceleration + 1e-4);
        assert(fabs(rate - previous_rate) <= jerk_limit * dt + 2e-4);
        previous_rate = rate;
        if (velocity == 0) {
            assert((state.position - before) * distance >= -1e-10);
            assert((state.goal - state.position) * distance >= -1e-10);
            if (fabsf(state.velocity) > fabsf(old))
                assert(fabs(rate) <= config.acceleration + 1e-4);
        }
    }
    assert(!state.busy && state.velocity == 0 && state.position == state.goal);
    assert(state.curve.count == 0);
}

static void retarget_and_halt(void) {
    MotionState state = {.goal = 0.7, .busy = true};
    for (int i = 0; i < 400; ++i)
        motion_position(&state, &config, config.velocity_limit, 0.001f, false);
    const float before = state.velocity;
    state.goal = -0.5;
    motion_position(&state, &config, config.velocity_limit, 0.001f, false);
    assert(state.velocity > before && state.velocity - before <= 0.000501f);
    for (int i = 0; i < 600; ++i)
        motion_position(&state, &config, config.velocity_limit, 0.001f, false);
    assert(state.velocity < 0);
    for (int i = 0; i < 500; ++i) {
        const float old = state.velocity;
        motion_position(&state, &config, config.velocity_limit, 0.001f, true);
        assert(fabsf(state.velocity) <= fabsf(old));
    }
    assert(state.velocity == 0 && state.curve.count == 0 && state.busy);
    for (int i = 0; i < 5000 && state.busy; ++i)
        motion_position(&state, &config, config.velocity_limit, 0.001f, false);
    assert(!state.busy && state.position == -0.5);
    state.goal = state.position + 0.001;
    state.busy = true;
    for (int i = 0; i < 1000 && state.busy; ++i)
        motion_position(&state, &config, config.velocity_limit, 0.001f, false);
    assert(!state.busy && state.position == state.goal);
}

static void rate_profiles(void) {
    MotionState state = {0};
    ProfileConfig trap = config;
    trap.smoothing_us = 0;
    assert(motion_velocity(&state, &trap, 1, 0.01f, false) == 0.005f);
    assert(motion_effort(&state, &trap, 1, 0.01f, false) == trap.effort_slope * 0.01f);
    state = (MotionState){0};
    assert(fabsf(motion_velocity(&state, &config, 1, 0.01f, false) - 0.0005f) < 1e-8f);
    for (int i = 0; i < 2500; ++i) {
        const float old = state.velocity;
        const float v = motion_velocity(&state, &config, 1, 0.001f, false);
        assert(v >= old && v <= 1 && v - old <= 0.000501f);
    }
    assert(state.velocity == 1);
    for (int i = 0; i < 3500; ++i) {
        const float old = state.velocity;
        const float v = motion_velocity(&state, &config, -1, 0.001f, false);
        assert(v <= old && v >= -1);
        assert(old - v <= (old >= 0 ? 0.001001f : 0.000501f));
    }
    assert(state.velocity == -1);
    state = (MotionState){0};
    for (int i = 1; i <= 1000; ++i)
        motion_velocity(&state, &config, 0.002f * i, 0.001f, false);
    assert(state.velocity > 0.48f && state.velocity < 0.5f);
    for (int i = 0; i < 600; ++i)
        motion_velocity(&state, &config, 2, 0.001f, true);
    assert(state.velocity == 0 && state.curve.count == 0);
    assert(fabsf(motion_effort(&state, &config, 1, 0.01f, false) - 0.0008f) < 1e-8f);
    for (int i = 0; i < 2000; ++i) {
        const float old = state.effort;
        const float next = motion_effort(&state, &config, -0.5f, 0.001f, false);
        assert(fabsf(next - old) <= 0.000801f);
    }
    assert(state.effort == -0.5f);
}

static void degenerate_s_curve_guards(void) {
    SCurve curve = {0};
    float out = s_curve_ramp(&curve, 0.0f, 0.0f, 1.0f, 1.0f, 0.0, 0.001f);
    assert(isfinite(out) && isfinite(curve.rate) && curve.count == 0u);
    out = s_curve_ramp(&curve, 1.0f, NAN, 1.0f, 1.0f, 0.05, 0.001f);
    assert(isfinite(out) && isfinite(curve.rate));
    out = s_curve_ramp(&curve, 1.0f, 2.0f, 0.0f, 0.0f, 0.05, 0.001f);
    assert(isfinite(out) && isfinite(curve.rate));
}

int main(void) {
    const double lengths[] = {0, 1e-8, 0.00002, 0.005, 0.1, 0.15, 0.8, 4.0};
    for (unsigned i = 0; i < sizeof(lengths) / sizeof(*lengths); ++i) {
        position_move(lengths[i], 0, 0, 0.001f);
        position_move(-lengths[i], 3.125, 0, 0.0005f);
        position_move(lengths[i], -0.5, -0.15f, 0.0015f);
        position_move(lengths[i], 1.125, 0.15f, 0.001f);
    }
    retarget_and_halt();
    rate_profiles();
    degenerate_s_curve_guards();
    return 0;
}
