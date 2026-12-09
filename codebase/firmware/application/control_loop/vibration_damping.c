#include "vibration_damping.h"
#include <math.h>
#define TAU 6.28318530717958647692f

bool vibration_damping_step(const VibrationDampingConfig *config,
                            VibrationDampingState *state,
                            float load_torque_nm,
                            float motor_speed_output_rad_s,
                            float dt,
                            float *output_nm) {
    if (!config || !state || !output_nm || !isfinite(load_torque_nm) ||
        !isfinite(motor_speed_output_rad_s) || !isfinite(dt) || dt <= 0.0f)
        return false;
    if (config->gain <= 0.0f || config->limit_nm <= 0.0f ||
        config->highpass_hz <= 0.0f || config->lowpass_hz <= config->highpass_hz) {
        state->output_nm = 0.0f;
        *output_nm = 0.0f;
        return true;
    }
    if (!state->ready) {
        state->torque_lp_hp = load_torque_nm;
        state->lp1 = 0.0f;
        state->lp2 = 0.0f;
        state->prev_lp2 = 0.0f;
        state->velocity_lp_hp = motor_speed_output_rad_s;
        state->output_nm = 0.0f;
        state->ready = true;
        *output_nm = 0.0f;
        return true;
    }

    const float k_hp = TAU * config->highpass_hz * dt;
    const float a_hp = k_hp / (1.0f + k_hp);
    const float k_lp = TAU * config->lowpass_hz * dt;
    const float a_lp = k_lp / (1.0f + k_lp);

    /* 1st-order HPF removes static gravity torque and zero offset (exact 0 DC gain) */
    state->torque_lp_hp += a_hp * (load_torque_nm - state->torque_lp_hp);
    const float tau_ac = load_torque_nm - state->torque_lp_hp;

    /* 2-pole critically damped LPF passes 5..50 Hz load band and rolls off 73..85 Hz HF mode */
    state->lp1 += a_lp * (tau_ac - state->lp1);
    state->lp2 += a_lp * (state->lp1 - state->lp2);
    const float tau_rate = (state->lp2 - state->prev_lp2) / dt;
    state->prev_lp2 = state->lp2;

    /* Collocated motor-side AC velocity damping (zero slow-motion drag, passive HF stabilization) */
    state->velocity_lp_hp += a_hp * (motor_speed_output_rad_s - state->velocity_lp_hp);
    const float vel_ac = motor_speed_output_rad_s - state->velocity_lp_hp;

    const float raw = -config->gain * state->lp2 -
                      config->rate_gain * tau_rate -
                      config->velocity_gain * vel_ac;
    if (!isfinite(raw))
        return false;
    const float clamped = fmaxf(-config->limit_nm, fminf(config->limit_nm, raw));
    state->output_nm = clamped;
    *output_nm = clamped;
    return isfinite(clamped);
}
