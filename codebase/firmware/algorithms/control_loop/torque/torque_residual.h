#ifndef ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_RESIDUAL_H
#define ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_RESIDUAL_H

#include "torque_zero.h"

enum { RESIDUAL_OFF, RESIDUAL_MEMORY, RESIDUAL_MAXWELL };

typedef struct {
    uint32_t mode;
    TorqueResidualModel model;
    float stiffness_nm_rad; /* output units, zero selects the calibrated slope */
    float noise_nm;
} TorqueResidualConfig;

typedef struct {
    float angle_rad, direction_rad, lower, upper, applied_nm;
    int direction;
    uint32_t active_mode;
    bool tracking;
} TorqueResidualState;

bool torque_residual_validate(const TorqueResidualConfig *config, float step_rad, float gap_nm,
                              float sensor_gain);
float torque_residual_report(const TorqueResidualConfig *config, TorqueResidualState *state,
                             float step_rad, float gain, float angle_rad, float measured_nm);

#endif
