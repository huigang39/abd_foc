#ifndef ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_CONTROLLER_H
#define ABD_ALGORITHMS_CONTROL_LOOP_TORQUE_CONTROLLER_H

#include <stdbool.h>

typedef struct {
    bool configured;
    bool enabled;
    float kt, ks, kv, slew_nm_s, limit_nm, reference_cutoff_hz;
    float measurement_cutoff_hz, rate_cutoff_hz;
} TorqueControllerConfig;

typedef struct {
    float reference_nm, measured_nm, measured_rate_nm_s, filtered_reference_nm;
    bool ready, limited;
} TorqueControllerState;

static inline bool torque_controller_configured(const TorqueControllerConfig *config) {
    return config && (config->configured || config->enabled);
}

bool torque_controller_validate(const TorqueControllerConfig *config);
void torque_controller_reset(TorqueControllerState *state);
bool torque_controller_feedback(const TorqueControllerConfig *config,
                                TorqueControllerState *state,
                                float measured_nm,
                                float sample_dt);
bool torque_controller_step(const TorqueControllerConfig *config,
                            TorqueControllerState *state,
                            float requested_nm,
                            float relative_speed_rad_s,
                            float compensation_nm,
                            float minimum_nm,
                            float maximum_nm,
                            float dt,
                            float *command_nm);

#endif
