#include "friction.h"

#include "math_util.h"

#include <math.h>
#include <stddef.h>

bool friction_validate(const FrictionConfig *config)
{
    if (config == NULL) return false;
    if (!isfinite(config->coulomb_nm) || !finite_positive(config->coulomb_nm)) return false;
    if (!isfinite(config->viscous) || !finite_positive(config->viscous)) return false;
    if (!isfinite(config->limit_nm) || !finite_positive(config->limit_nm)) return false;
    return finite_positive(config->transition_rad_s);
}

float friction_compensate(const FrictionConfig *config, float omega_rad_s)
{
    if (config == NULL || !friction_validate(config) || !isfinite(omega_rad_s)) return 0.0f;
    const float speed_ratio = clamp(omega_rad_s / config->transition_rad_s, 1.0f);
    const float smooth_sign = speed_ratio * (1.5f - 0.5f * speed_ratio * speed_ratio);
    const float torque = config->coulomb_nm * smooth_sign + config->viscous * omega_rad_s;
    if (!isfinite(torque)) return 0.0f;
    return clampf(torque, config->limit_nm);
}
