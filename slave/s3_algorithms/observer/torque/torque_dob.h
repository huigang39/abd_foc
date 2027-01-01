#ifndef TORQUE_DOB_H
#define TORQUE_DOB_H

#include <math.h>
#include <stdbool.h>
#include <string.h>
#include "torque_filter.h"

typedef struct {
    float gain, cutoff_hz, limit_nm, inertia_output_kg_m2, slew_nm_s;
} TorqueDobConfig;

typedef struct {
    float previous_velocity, actual_filtered, sensor_filtered, inertia_filtered;
    float estimate_nm, compensation_nm;
    TorqueFilterState notch;
    bool ready;
} TorqueDobState;

static inline bool torque_dob_validate(const TorqueDobConfig *config) {
    return config && isfinite(config->gain) && config->gain >= 0 && config->gain <= 1 &&
           isfinite(config->slew_nm_s) && config->slew_nm_s >= 0 &&
           (config->gain == 0 ||
            (isfinite(config->cutoff_hz) && config->cutoff_hz > 0 && isfinite(config->limit_nm) &&
             config->limit_nm > 0 && isfinite(config->inertia_output_kg_m2) &&
             config->inertia_output_kg_m2 > 0));
}

static inline void torque_dob_reset(TorqueDobState *state) {
    memset(state, 0, sizeof *state);
}

bool torque_dob_step(const TorqueDobConfig *config,
                     const TorqueFilterConfig *filter,
                     TorqueDobState *state,
                     float actual_nm,
                     float sensor_nm,
                     float motor_output_velocity,
                     float motor_velocity,
                     float known_friction_nm,
                     float physical_limit_nm,
                     bool limited,
                     float dt,
                     float *compensation_nm);

#endif
