#ifndef ABD_APPLICATION_CONTROL_LOOP_SPEED_CONTROLLER_H
#define ABD_APPLICATION_CONTROL_LOOP_SPEED_CONTROLLER_H

#include <stdbool.h>

typedef struct {
    float kp;
    float ki;
    float kd;
    float output_limit;
    float speed_limit_rad_s;
} SpeedControllerConfig;

typedef struct {
    double integral;
    double previous_position_rad;
    bool position_ready;
    float previous_measurement_rad_s;
    bool initialized;
    bool measurement_ready;
    float previous_kp, previous_kd;
    bool have_gains;
} SpeedControllerState;

bool speed_controller_init(const SpeedControllerConfig *config, SpeedControllerState *state);

void speed_controller_reset(SpeedControllerState *state);

bool speed_controller_step(const SpeedControllerConfig *config,
                           SpeedControllerState *state,
                           float reference_rad_s,
                           float measured_rad_s,
                           float dt_s,
                           bool valid,
                           float *effort);

bool speed_controller_step_position(const SpeedControllerConfig *config,
                                    SpeedControllerState *state,
                                    float reference_rad_s,
                                    float measured_rad_s,
                                    double measured_position_rad,
                                    float dt_s,
                                    bool valid,
                                    float *effort);

#endif
