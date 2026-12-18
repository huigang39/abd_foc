#ifndef ABD_ALGORITHMS_COMPENSATOR_FRICTION_H
#define ABD_ALGORITHMS_COMPENSATOR_FRICTION_H

#include <stdbool.h>
typedef struct {
    float gain, coulomb_a, viscous_a_s, transition_rad_s, limit_a, slew_a_s;
    float static_positive_a, static_negative_a, stribeck_rad_s;
    /* LuGre in current units. A zero pair denotes a steady-state-only calibration. */
    float sigma0_a_rad, sigma1_a_s_rad;
} FrictionConfig;
typedef struct {
    float output_a, bristle_a; /* sigma0 * z before gain, slew and saturation */
} FrictionState;
bool friction_validate(const FrictionConfig *config);
bool friction_step(const FrictionConfig *config, FrictionState *state,
                   float output_speed_rad_s, float reference_rad_s, bool reference_valid,
                   float dt, float *output_a);

#endif
