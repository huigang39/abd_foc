#include "torque_inertia.h"
#include <math.h>
#include <string.h>

bool torque_inertia_validate(const TorqueInertiaConfig *config) {
    if (!config)
        return false;
    if (!isfinite(config->gain) || config->gain < -2.0f || config->gain > 2.0f)
        return false;
    if (!isfinite(config->inertia_kg_m2) || config->inertia_kg_m2 < 0.0f ||
        config->inertia_kg_m2 > 50.0f)
        return false;
    if (!isfinite(config->stiffness_nm_rad) || config->stiffness_nm_rad < 0.0f ||
        config->stiffness_nm_rad > 1e6f)
        return false;
    if (config->gain != 0.0f &&
        (config->inertia_kg_m2 <= 0.0f || config->stiffness_nm_rad < 1.0f))
        return false;
    if (!isfinite(config->internal_damping_nm_s) || config->internal_damping_nm_s < 0.0f ||
        config->internal_damping_nm_s > 5000.0f)
        return false;
    if (!isfinite(config->external_damping_nm_s) || config->external_damping_nm_s < 0.0f ||
        config->external_damping_nm_s > 5000.0f)
        return false;
    if (!isfinite(config->delay_ms) || config->delay_ms < 0.0f || config->delay_ms > 30.0f)
        return false;
    if (!isfinite(config->limit_nm) || config->limit_nm < 0.0f || config->limit_nm > 30.0f)
        return false;
    return true;
}

void torque_inertia_reset(TorqueInertiaState *state) {
    if (state)
        memset(state, 0, sizeof *state);
}
