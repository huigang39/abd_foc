#include "torque_harmonic.h"
#include <math.h>
#include <string.h>

bool torque_harmonic_validate(const TorqueHarmonicConfig *config) {
    if (!config || !isfinite(config->gain) || config->gain < 0 || !isfinite(config->limit_nm) ||
        config->limit_nm < 0 || !isfinite(config->delay_us) || config->delay_us < 0 ||
        (config->gain > 0 && config->limit_nm == 0))
        return false;
    for (unsigned i = 0; i < TORQUE_HARMONIC_ORDERS; ++i)
        if (!isfinite(config->cosine_nm[i]) || !isfinite(config->sine_nm[i]))
            return false;
    return true;
}
