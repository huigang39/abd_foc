#ifndef ABD_ALGORITHMS_COMPENSATOR_FRICTION_H
#define ABD_ALGORITHMS_COMPENSATOR_FRICTION_H

#include <stdbool.h>
typedef struct {
    float gain, coulomb_nm, viscous_nm_s, transition_rad_s, limit_nm, slew_nm_s;
    float static_positive_nm, static_negative_nm, stribeck_rad_s;
} FrictionConfig;
typedef struct { float output_nm; } FrictionState;
bool friction_validate(const FrictionConfig *config);
bool friction_step(const FrictionConfig *config, FrictionState *state,
                   float output_speed_rad_s, float reference_rad_s, bool reference_valid,
                   float dt, float *output_nm);

#endif
