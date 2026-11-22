#ifndef FRICTION_H
#define FRICTION_H
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float coulomb_nm;
    float viscous;
    float transition_rad_s;
    float limit_nm;
} FrictionConfig;

bool friction_validate(const FrictionConfig *config);
float friction_compensate(const FrictionConfig *config, float omega_rad_s);
#endif
