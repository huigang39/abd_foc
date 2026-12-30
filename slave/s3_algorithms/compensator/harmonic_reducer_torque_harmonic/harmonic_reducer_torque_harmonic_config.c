#include "harmonic_reducer_torque_harmonic.h"
#include <math.h>
#include <string.h>

bool harmonic_reducer_torque_harmonic_validate(const HarmonicReducerTorqueHarmonicConfig *config) {
    if (!config || !isfinite(config->gain) || config->gain < 0 || !isfinite(config->limit_nm) ||
        config->limit_nm < 0 || !isfinite(config->delay_us) || config->delay_us < 0 ||
        (config->gain > 0 && config->limit_nm == 0))
        return false;
    for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i)
        if (!isfinite(config->cosine_nm[i]) || !isfinite(config->sine_nm[i]))
            return false;
    return true;
}
