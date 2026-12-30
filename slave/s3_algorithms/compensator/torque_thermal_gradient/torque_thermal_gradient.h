#ifndef TORQUE_THERMAL_GRADIENT_H
#define TORQUE_THERMAL_GRADIENT_H

#include <stdbool.h>

typedef struct {
    float gain;
    float temp_gain_nm_per_c;
    float conduction_tau_s;
    float friction_gain;
    float friction_tau_s;
    float limit_nm;
    bool configured;
} TorqueThermalGradientConfig;

typedef struct {
    float outer_temp_c;
    float inner_temp_c;
    float friction_drift_nm;
    float output_nm;
    bool temp_ready;
} TorqueThermalGradientState;

bool torque_thermal_gradient_validate(const TorqueThermalGradientConfig *config);
void torque_thermal_gradient_reset(TorqueThermalGradientState *state);
bool torque_thermal_gradient_step(const TorqueThermalGradientConfig *config,
                                  TorqueThermalGradientState *state,
                                  bool motor_temp_valid,
                                  float motor_temp_c,
                                  float output_velocity_rad_s,
                                  float dt,
                                  float *output_nm);

#endif
