#ifndef ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_CONTROLLER_H
#define ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_CONTROLLER_H

#include <stdbool.h>

typedef struct {
    float kp_d, kp_q, ki, current_limit_a;
    bool feedforward;
    float angle_delay_cycles;
    float resistance_ohm, inductance_d_h, inductance_q_h, flux_wb;
} CurrentControllerConfig;

typedef struct {
    float integral_d, integral_q, previous_angle, previous_kp_d, previous_kp_q;
    bool have_angle, have_gains;
    bool configuration_valid;
    CurrentControllerConfig configuration;
} CurrentControllerState;

typedef struct {
    float alpha_v, beta_v, id_a, iq_a;
} CurrentControllerOutput;

void current_controller_reset(CurrentControllerState *state);
bool current_controller_validate(const CurrentControllerConfig *config);
bool current_controller_step(const CurrentControllerConfig *config,
                             CurrentControllerState *state,
                             const float phase_a[3],
                             float angle_rad,
                             float id_ref_a,
                             float iq_ref_a,
                             float voltage_limit_v,
                             float dt_s,
                             CurrentControllerOutput *output);
bool current_controller_step_with_speed(const CurrentControllerConfig *config,
                                        CurrentControllerState *state,
                                        const float phase_a[3],
                                        float angle_rad,
                                        float electrical_speed_rad_s,
                                        float id_ref_a,
                                        float iq_ref_a,
                                        float voltage_limit_v,
                                        float dt_s,
                                        CurrentControllerOutput *output);
bool current_controller_step_with_feedforward(const CurrentControllerConfig *config,
                                              CurrentControllerState *state,
                                              const float phase_a[3],
                                              float angle_rad,
                                              float electrical_speed_rad_s,
                                              float id_ref_a,
                                              float iq_ref_a,
                                              float extra_vd_ff_v,
                                              float extra_vq_ff_v,
                                              float voltage_limit_v,
                                              float dt_s,
                                              CurrentControllerOutput *output);

#endif
