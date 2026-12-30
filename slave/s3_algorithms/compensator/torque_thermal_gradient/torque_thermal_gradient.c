#include "torque_thermal_gradient.h"
#include <math.h>

bool torque_thermal_gradient_step(const TorqueThermalGradientConfig *config,
                                  TorqueThermalGradientState *state,
                                  bool motor_temp_valid,
                                  float motor_temp_c,
                                  float output_velocity_rad_s,
                                  float dt,
                                  float *output_nm) {
    if (!config || !state || !output_nm || !isfinite(output_velocity_rad_s) || !isfinite(dt) ||
        dt <= 0.0f)
        return false;

    float stator_drift_nm = 0.0f;
    if (config->conduction_tau_s >= 5.0f) {
        if (motor_temp_valid && isfinite(motor_temp_c)) {
            if (!state->temp_ready || !isfinite(state->outer_temp_c) ||
                !isfinite(state->inner_temp_c)) {
                state->outer_temp_c = motor_temp_c;
                state->inner_temp_c = motor_temp_c;
                state->temp_ready = true;
            } else {
                const float a_out = dt / (2.0f + dt);
                const float a_in = dt / (config->conduction_tau_s + dt);
                state->outer_temp_c += a_out * (motor_temp_c - state->outer_temp_c);
                state->inner_temp_c += a_in * (state->outer_temp_c - state->inner_temp_c);
            }
        }
        if (state->temp_ready)
            stator_drift_nm =
                config->temp_gain_nm_per_c * (state->inner_temp_c - state->outer_temp_c);
    } else {
        state->temp_ready = false;
        state->outer_temp_c = 0.0f;
        state->inner_temp_c = 0.0f;
    }

    if (config->friction_tau_s >= 10.0f) {
        if (!isfinite(state->friction_drift_nm))
            state->friction_drift_nm = 0.0f;
        const float w_clamped = fmaxf(-100.0f, fminf(100.0f, output_velocity_rad_s));
        const float w2 = w_clamped * w_clamped;
        const float a_mech = dt / (config->friction_tau_s + dt);
        state->friction_drift_nm +=
            a_mech * (config->friction_gain * w2 - state->friction_drift_nm);
    } else {
        state->friction_drift_nm = 0.0f;
    }

    if (config->gain <= 0.0f || config->limit_nm <= 0.0f) {
        state->output_nm = 0.0f;
        *output_nm = 0.0f;
        return true;
    }

    const float raw = config->gain * (stator_drift_nm + state->friction_drift_nm);
    if (!isfinite(raw))
        return false;
    const float clamped = fmaxf(-config->limit_nm, fminf(config->limit_nm, raw));
    state->output_nm = clamped;
    *output_nm = clamped;
    return isfinite(clamped);
}
