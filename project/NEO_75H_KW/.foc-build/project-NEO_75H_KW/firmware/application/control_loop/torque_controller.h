#ifndef ABD_APPLICATION_CONTROL_LOOP_TORQUE_CONTROLLER_H
#define ABD_APPLICATION_CONTROL_LOOP_TORQUE_CONTROLLER_H

#include <stdbool.h>
typedef struct {
    bool enabled;
    float kt, ks, kv, slew_nm_s, limit_nm;
} TorqueControllerConfig;
typedef struct {
    float reference_nm, measured_nm, measured_rate_nm_s;
    bool ready, limited;
} TorqueControllerState;
bool torque_controller_validate(const TorqueControllerConfig *config);
void torque_controller_reset(TorqueControllerState *state);
bool torque_controller_feedback(TorqueControllerState *state, float measured_nm, float sample_dt);
bool torque_controller_step(const TorqueControllerConfig *config, TorqueControllerState *state,
                            float requested_nm, float relative_speed_rad_s, float compensation_nm,
                            float minimum_nm, float maximum_nm, float dt, float *command_nm);

#endif
