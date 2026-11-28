#ifndef CURRENT_H
#define CURRENT_H
#include <stdbool.h>
typedef struct {
    float kp_d, kp_q, ki, current_limit_a;
    bool feedforward;
    float angle_delay_cycles;
    float resistance_ohm, inductance_d_h, inductance_q_h, flux_wb;
} CurrentConfig;
typedef struct {
    float integral_d, integral_q, previous_angle, previous_kp_d, previous_kp_q;
    bool have_angle, have_gains;
} CurrentState;
typedef struct { float alpha_v, beta_v, id_a, iq_a; } CurrentOutput;
void current_reset(CurrentState *state);
bool current_validate_config(const CurrentConfig *config);
bool current_step(const CurrentConfig *config, CurrentState *state,
    const float phase_a[3], float angle_rad, float id_ref_a, float iq_ref_a,
    float voltage_limit_v, float dt_s, CurrentOutput *output);
#endif
