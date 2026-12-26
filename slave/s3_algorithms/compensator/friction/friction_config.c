#include "friction.h"
#include <math.h>

bool friction_validate(const FrictionConfig *config) {
    return config && isfinite(config->gain) && config->gain >= 0 &&
           isfinite(config->sigma0_a_rad) && config->sigma0_a_rad >= 0 &&
           isfinite(config->sigma1_a_s_rad) && config->sigma1_a_s_rad >= 0 &&
           (config->sigma0_a_rad > 0 || config->sigma1_a_s_rad == 0) &&
           (config->gain == 0 ||
            (isfinite(config->coulomb_a) && config->coulomb_a >= 0 &&
             isfinite(config->viscous_a_s) && config->viscous_a_s >= 0 &&
             isfinite(config->transition_rad_s) && config->transition_rad_s > 0 &&
             isfinite(config->limit_a) && config->limit_a > 0 && isfinite(config->slew_a_s) &&
             config->slew_a_s > 0 &&
             ((config->static_positive_a == 0 && config->static_negative_a == 0 &&
               config->stribeck_rad_s == 0) ||
              (isfinite(config->static_positive_a) && isfinite(config->static_negative_a) &&
               config->static_positive_a >= config->coulomb_a &&
               config->static_negative_a >= config->coulomb_a && isfinite(config->stribeck_rad_s) &&
               config->stribeck_rad_s > 0))));
}
