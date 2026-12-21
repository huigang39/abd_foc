#ifndef ABD_ALGORITHMS_OBSERVER_TORQUE_DOB_H
#define ABD_ALGORITHMS_OBSERVER_TORQUE_DOB_H

#include <stdbool.h>
#include "torque_filter.h"

typedef struct {
    float gain, cutoff_hz, limit_nm, inertia_output_kg_m2, slew_nm_s;
} TorqueDobConfig;

typedef struct {
    float previous_speed, actual_filtered, sensor_filtered, inertia_filtered;
    float estimate_nm, compensation_nm;
    TorqueFilterState notch;
    bool ready;
} TorqueDobState;

bool torque_dob_validate(const TorqueDobConfig *config);
void torque_dob_reset(TorqueDobState *state);

bool torque_dob_step(const TorqueDobConfig *config,
                     const TorqueFilterConfig *filter,
                     TorqueDobState *state,
                     float actual_nm,
                     float sensor_nm,
                     float motor_output_speed,
                     float motor_speed,
                     float known_friction_nm,
                     float physical_limit_nm,
                     bool limited,
                     float dt,
                     float *compensation_nm);

#endif
