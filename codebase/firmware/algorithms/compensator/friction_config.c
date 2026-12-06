#include "friction.h"
#include <math.h>

bool friction_validate(const FrictionConfig *config) {
    return config && isfinite(config->gain) && config->gain >= 0 &&
           (config->gain == 0 ||
            (isfinite(config->coulomb_nm) && config->coulomb_nm >= 0 &&
             isfinite(config->viscous_nm_s) && config->viscous_nm_s >= 0 &&
             isfinite(config->transition_rad_s) && config->transition_rad_s > 0 &&
             isfinite(config->limit_nm) && config->limit_nm > 0 && isfinite(config->slew_nm_s) &&
             config->slew_nm_s > 0 &&
             ((config->static_positive_nm == 0 && config->static_negative_nm == 0 &&
               config->stribeck_rad_s == 0) ||
              (isfinite(config->static_positive_nm) && isfinite(config->static_negative_nm) &&
               config->static_positive_nm >= config->coulomb_nm &&
               config->static_negative_nm >= config->coulomb_nm &&
               isfinite(config->stribeck_rad_s) && config->stribeck_rad_s > 0))));
}
