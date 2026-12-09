#ifndef ABD_APPLICATION_CONTROL_LOOP_TORQUE_INERTIA_H
#define ABD_APPLICATION_CONTROL_LOOP_TORQUE_INERTIA_H

#include <stdbool.h>
#include <stdint.h>

#define TORQUE_INERTIA_RING_SIZE 32u
#define TORQUE_INERTIA_RING_MASK (TORQUE_INERTIA_RING_SIZE - 1u)

typedef struct {
    float gain;
    float inertia_kg_m2;
    float stiffness_nm_rad;
    float internal_damping_nm_s;
    float external_damping_nm_s;
    float delay_ms;
    float limit_nm;
} TorqueInertiaConfig;

typedef struct {
    double z1, z2;
    float ring[TORQUE_INERTIA_RING_SIZE];
    uint32_t head;
    float output_nm;
    bool ready;
} TorqueInertiaState;

bool torque_inertia_validate(const TorqueInertiaConfig *config);
void torque_inertia_reset(TorqueInertiaState *state);
bool torque_inertia_step(const TorqueInertiaConfig *config,
                         TorqueInertiaState *state,
                         float omega_in_rad_s,
                         float dt,
                         float *output_nm);

#endif
