#include "torque_thermal_gradient.h"
#include <math.h>
#include <string.h>

bool torque_thermal_gradient_validate(const TorqueThermalGradientConfig *config) {
    if (!config)
        return false;
    if (!isfinite(config->gain) || config->gain < 0.0f || config->gain > 5.0f)
        return false;
    if (!isfinite(config->temp_gain_nm_per_c) || config->temp_gain_nm_per_c < -1.0f ||
        config->temp_gain_nm_per_c > 1.0f)
        return false;
    if (!isfinite(config->conduction_tau_s) || config->conduction_tau_s < 0.0f ||
        config->conduction_tau_s > 1800.0f)
        return false;
    if (!isfinite(config->friction_gain) || config->friction_gain < -1.0f ||
        config->friction_gain > 1.0f)
        return false;
    if (!isfinite(config->friction_tau_s) || config->friction_tau_s < 0.0f ||
        config->friction_tau_s > 3600.0f)
        return false;
    if (config->gain > 0.0f && (config->conduction_tau_s < 5.0f || config->friction_tau_s < 10.0f))
        return false;
    if (!isfinite(config->limit_nm) || config->limit_nm < 0.0f || config->limit_nm > 10.0f)
        return false;
    return true;
}

void torque_thermal_gradient_reset(TorqueThermalGradientState *state) {
    if (state)
        memset(state, 0, sizeof *state);
}
