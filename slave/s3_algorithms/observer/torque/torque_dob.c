#include "torque_dob.h"
#include "math_constants.h"
#include <math.h>
#include <string.h>

bool torque_dob_step(const TorqueDobConfig *config,
                     const TorqueFilterConfig *filter,
                     TorqueDobState *state,
                     float actual_nm,
                     float sensor_nm,
                     float motor_output_velocity,
                     float motor_velocity,
                     float known_friction_nm,
                     float physical_limit_nm,
                     bool limited,
                     float dt,
                     float *compensation_nm) {
    if (!config || !filter || !state || !compensation_nm)
        return false;
    *compensation_nm = 0;
    if (config->gain == 0) {
        torque_dob_reset(state);
        return true;
    }
    if (!isfinite(actual_nm) || !isfinite(sensor_nm) || !isfinite(motor_output_velocity) ||
        !isfinite(known_friction_nm) || !isfinite(physical_limit_nm) || physical_limit_nm <= 0 ||
        !isfinite(dt) || dt <= 0 || config->cutoff_hz * dt >= 0.1f)
        return false;
    const float actual = actual_nm - known_friction_nm;
    const float inertia = state->ready ? config->inertia_output_kg_m2 *
                                             (motor_output_velocity - state->previous_velocity) / dt
                                       : 0;
    state->previous_velocity = motor_output_velocity;
    if (!isfinite(actual) || !isfinite(inertia))
        return false;
    if (!state->ready) {
        state->actual_filtered = actual;
        state->sensor_filtered = sensor_nm;
        state->inertia_filtered = 0;
        state->ready = true;
        return true;
    }
    const float k = MATH_TAU * 200.0f * dt, alpha = k / (1 + k);
    state->actual_filtered += alpha * (actual - state->actual_filtered);
    state->sensor_filtered += alpha * (sensor_nm - state->sensor_filtered);
    state->inertia_filtered += alpha * (inertia - state->inertia_filtered);
    float residual = state->actual_filtered - state->sensor_filtered - state->inertia_filtered;
    TorqueFilterConfig residual_filter = *filter;
    residual_filter.cutoff_hz = 0;
    if (!torque_filter_step(
            &residual_filter, &state->notch, residual, motor_velocity, dt, &residual))
        return false;
    const float limit = fminf(config->limit_nm, physical_limit_nm);
    if (!limited) {
        const float q = MATH_TAU * config->cutoff_hz * dt;
        state->estimate_nm += q / (1 + q) * (residual - state->estimate_nm);
        state->estimate_nm = fmaxf(-limit, fminf(limit, state->estimate_nm));
    }
    const float target = limited ? 0 : config->gain * state->estimate_nm;
    const float slew_nm_s = config->slew_nm_s > 0 ? config->slew_nm_s : 0.1f * physical_limit_nm;
    const float step = slew_nm_s * dt;
    state->compensation_nm += fmaxf(-step, fminf(step, target - state->compensation_nm));
    *compensation_nm = state->compensation_nm;
    return isfinite(*compensation_nm);
}
