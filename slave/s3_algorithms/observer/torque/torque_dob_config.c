#include "torque_dob.h"
#include <math.h>
#include <string.h>

bool torque_dob_validate(const TorqueDobConfig *config) {
    return config && isfinite(config->gain) && config->gain >= 0 && config->gain <= 1 &&
           isfinite(config->slew_nm_s) && config->slew_nm_s >= 0 &&
           (config->gain == 0 ||
            (isfinite(config->cutoff_hz) && config->cutoff_hz > 0 && isfinite(config->limit_nm) &&
             config->limit_nm > 0 && isfinite(config->inertia_output_kg_m2) &&
             config->inertia_output_kg_m2 > 0));
}

void torque_dob_reset(TorqueDobState *state) {
    memset(state, 0, sizeof *state);
}
