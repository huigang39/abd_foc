#include "vibration_damping.h"
#include "math_constants.h"
#include <math.h>

bool vibration_damping_step(const VibrationDampingConfig *config,
                            VibrationDampingState *state,
                            float load_torque_nm,
                            float motor_velocity_output_rad_s,
                            float dt,
                            float *output_nm) {
    if (!config || !state || !output_nm || !isfinite(load_torque_nm) ||
        !isfinite(motor_velocity_output_rad_s) || !isfinite(dt) || dt <= 0.0f)
        return false;
    if (config->gain <= 0.0f || config->limit_nm <= 0.0f || config->highpass_hz <= 0.0f ||
        config->lowpass_hz <= config->highpass_hz) {
        state->output_nm = 0.0f;
        state->ready = false;
        *output_nm = 0.0f;
        return true;
    }
    if (!state->ready) {
        state->torque_lp_hp = load_torque_nm;
        state->lp1 = 0.0f;
        state->lp2 = 0.0f;
        state->prev_lp2 = 0.0f;
        state->velocity_lp_hp = motor_velocity_output_rad_s;
        state->output_nm = 0.0f;
        state->ready = true;
        *output_nm = 0.0f;
        return true;
    }

    const float k_hp = MATH_TAU * config->highpass_hz * dt;
    const float a_hp = k_hp / (1.0f + k_hp);
    const float k_lp = MATH_TAU * config->lowpass_hz * dt;
    const float a_lp = k_lp / (1.0f + k_lp);

    state->torque_lp_hp += a_hp * (load_torque_nm - state->torque_lp_hp);
    const float tau_ac = load_torque_nm - state->torque_lp_hp;

    state->lp1 += a_lp * (tau_ac - state->lp1);
    state->lp2 += a_lp * (state->lp1 - state->lp2);
    const float tau_rate = (state->lp2 - state->prev_lp2) / dt;
    state->prev_lp2 = state->lp2;

    state->velocity_lp_hp += a_hp * (motor_velocity_output_rad_s - state->velocity_lp_hp);
    const float vel_ac = motor_velocity_output_rad_s - state->velocity_lp_hp;

    const float raw =
        -config->gain * state->lp2 - config->rate_gain * tau_rate - config->velocity_gain * vel_ac;
    if (!isfinite(raw))
        return false;
    const float clamped = fmaxf(-config->limit_nm, fminf(config->limit_nm, raw));
    state->output_nm = clamped;
    *output_nm = clamped;
    return isfinite(clamped);
}
