#ifndef VELOCITY_CONTROLLER_H
#define VELOCITY_CONTROLLER_H

#include <stdbool.h>

typedef struct {
    float kp;
    float ki;
    float kd;
    float output_limit;
    float velocity_limit_rad_s;
} VelocityControllerConfig;

typedef struct {
    float integral, integral_comp;
    double previous_position_rad;
    bool position_ready;
    float previous_measurement_rad_s;
    bool initialized;
    bool measurement_ready;
    float previous_kp, previous_kd;
    bool have_gains;
} VelocityControllerState;

bool velocity_controller_init(const VelocityControllerConfig *config,
                              VelocityControllerState *state);

void velocity_controller_reset(VelocityControllerState *state);

bool velocity_controller_step(const VelocityControllerConfig *config,
                              VelocityControllerState *state,
                              float reference_rad_s,
                              float measured_rad_s,
                              float dt_s,
                              bool valid,
                              float *effort);

bool velocity_controller_step_position(const VelocityControllerConfig *config,
                                       VelocityControllerState *state,
                                       float reference_rad_s,
                                       float measured_rad_s,
                                       double measured_position_rad,
                                       float dt_s,
                                       bool valid,
                                       float *effort);

#endif
