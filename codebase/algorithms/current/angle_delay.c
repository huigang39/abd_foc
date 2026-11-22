#include "current.h"

#include <math.h>
#include <stddef.h>

bool angle_delay_validate(const AngleDelayConfig *config)
{
    if (config == NULL) return false;
    if (!isfinite(config->delay_cycles) || config->delay_cycles < 0.0f) return false;
    if (!isfinite(config->delay_us) || config->delay_us < 0.0f) return false;
    return isfinite(config->fs) && config->fs > 0.0f;
}

float angle_delay_compensate(const AngleDelayConfig *config, float angle_rad, float omega_rad_s)
{
    if (config == NULL || !angle_delay_validate(config) || !isfinite(angle_rad) || !isfinite(omega_rad_s)) return angle_rad;
    const float delay_s = config->delay_cycles / config->fs + config->delay_us * 1.0e-6f;
    return angle_rad + omega_rad_s * delay_s;
}
