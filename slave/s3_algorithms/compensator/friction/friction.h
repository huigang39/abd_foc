#ifndef FRICTION_H
#define FRICTION_H

#include <math.h>
#include <stdbool.h>

typedef struct {
    float gain, coulomb_a, viscous_a_s, transition_rad_s, limit_a, slew_a_s;
    float static_positive_a, static_negative_a, stribeck_rad_s;
    float sigma0_a_rad, sigma1_a_s_rad;
} FrictionConfig;

typedef struct {
    float output_a, bristle_a;
} FrictionState;

static inline bool friction_validate(const FrictionConfig *config) {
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

bool friction_step(const FrictionConfig *config,
                   FrictionState *state,
                   float output_velocity_rad_s,
                   float reference_rad_s,
                   bool reference_valid,
                   float dt,
                   float *output_a);

#endif
