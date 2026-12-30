#include "torque_controller.h"
#include "math_constants.h"
#include <math.h>
#include <string.h>

bool torque_controller_validate(const TorqueControllerConfig *config) {
    return config && isfinite(config->limit_nm) && config->limit_nm >= 0 &&
           (!torque_controller_configured(config) ||
            (isfinite(config->kt) && config->kt >= 0 && isfinite(config->ks) && config->ks >= 0 &&
             isfinite(config->kv) && config->kv >= 0 && isfinite(config->slew_nm_s) &&
             config->slew_nm_s >= 0 && isfinite(config->reference_cutoff_hz) &&
             config->reference_cutoff_hz >= 0 && isfinite(config->measurement_cutoff_hz) &&
             config->measurement_cutoff_hz >= 0 && config->measurement_cutoff_hz <= 450 &&
             isfinite(config->rate_cutoff_hz) && config->rate_cutoff_hz >= 0 &&
             config->rate_cutoff_hz <= 450));
}

void torque_controller_reset(TorqueControllerState *state) {
    memset(state, 0, sizeof *state);
}

bool torque_controller_feedback(const TorqueControllerConfig *config,
                                TorqueControllerState *state,
                                float measured_nm,
                                float sample_dt) {
    if (!state || !torque_controller_validate(config) || !isfinite(measured_nm) ||
        !isfinite(sample_dt) || sample_dt <= 0)
        return false;
    if (!state->ready) {
        state->measured_nm = measured_nm;
        state->measured_rate_nm_s = 0;
        state->ready = true;
        return true;
    }
    const float previous = state->measured_nm;
    const float measurement_hz =
        config->measurement_cutoff_hz > 0 ? config->measurement_cutoff_hz : 200.0f;
    const float rate_hz = config->rate_cutoff_hz > 0 ? config->rate_cutoff_hz : 100.0f;
    const float kt = MATH_TAU * measurement_hz * sample_dt, ks = MATH_TAU * rate_hz * sample_dt;
    const float measured = previous + kt / (1 + kt) * (measured_nm - previous);
    const float rate = (measured - previous) / sample_dt;
    const float filtered_rate =
        state->measured_rate_nm_s + ks / (1 + ks) * (rate - state->measured_rate_nm_s);
    if (!isfinite(measured) || !isfinite(filtered_rate))
        return false;
    state->measured_nm = measured;
    state->measured_rate_nm_s = filtered_rate;
    return true;
}

bool torque_controller_step(const TorqueControllerConfig *config,
                            TorqueControllerState *state,
                            float requested_nm,
                            float relative_velocity_rad_s,
                            float compensation_nm,
                            float minimum_nm,
                            float maximum_nm,
                            float dt,
                            float *command_nm) {
    if (!config || !state || !command_nm || !state->ready || !isfinite(requested_nm) ||
        !isfinite(relative_velocity_rad_s) || !isfinite(config->limit_nm) || config->limit_nm < 0 ||
        !isfinite(config->slew_nm_s) || config->slew_nm_s < 0 ||
        !isfinite(config->reference_cutoff_hz) || config->reference_cutoff_hz < 0 ||
        !isfinite(compensation_nm) || !isfinite(minimum_nm) || !isfinite(maximum_nm) ||
        minimum_nm >= 0 || maximum_nm <= 0 || !isfinite(dt) || dt <= 0)
        return false;
    if (config->limit_nm > 0) {
        minimum_nm = fmaxf(minimum_nm, -config->limit_nm);
        maximum_nm = fminf(maximum_nm, config->limit_nm);
    }
    const float target = fmaxf(minimum_nm, fminf(maximum_nm, requested_nm));
    float filtered = target;
    if (config->reference_cutoff_hz > 0) {
        const float k = MATH_TAU * config->reference_cutoff_hz * dt;
        const float previous = fmaxf(minimum_nm, fminf(maximum_nm, state->filtered_reference_nm));
        filtered = previous + k / (1 + k) * (target - previous);
        if (!isfinite(filtered))
            return false;
    }
    float reference = filtered;
    if (config->slew_nm_s > 0) {
        const float step = config->slew_nm_s * dt;
        if (!isfinite(step))
            return false;
        const float previous = fmaxf(minimum_nm, fminf(maximum_nm, state->reference_nm));
        reference = previous + fmaxf(-step, fminf(step, filtered - previous));
    }
    const float raw = reference + config->kt * (reference - state->measured_nm) -
                      config->ks * state->measured_rate_nm_s -
                      config->kv * relative_velocity_rad_s + compensation_nm;
    if (!isfinite(raw))
        return false;
    state->filtered_reference_nm = filtered;
    state->reference_nm = reference;
    *command_nm = fmaxf(minimum_nm, fminf(maximum_nm, raw));
    state->limited = *command_nm != raw || target != requested_nm;
    return true;
}
