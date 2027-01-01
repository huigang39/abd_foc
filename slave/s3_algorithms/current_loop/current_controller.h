#ifndef CURRENT_CONTROLLER_H
#define CURRENT_CONTROLLER_H

#include "math_constants.h"
#include <math.h>
#include <stdbool.h>
#include <stddef.h>

typedef struct {
    float kp_d, kp_q, ki, current_limit_a;
    bool feedforward;
    float angle_delay_cycles, deadtime_compensation;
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
    float sine, cosine;
} CurrentControllerOutput;

typedef struct {
    float alpha_a, beta_a;
} CurrentVector;

static inline CurrentVector current_clarke(const float phase_a[3]) {
    return (CurrentVector){
        .alpha_a = (2.0f * phase_a[0] - phase_a[1] - phase_a[2]) * 0.3333333432674408f,
        .beta_a = (phase_a[1] - phase_a[2]) * MATH_INV_SQRT3,
    };
}

bool current_controller_step_ab(const CurrentControllerConfig *controller_config,
                                CurrentControllerState *controller_state,
                                CurrentVector phase,
                                float angle_rad,
                                float electrical_velocity_rad_s,
                                float id_reference_a,
                                float iq_reference_a,
                                float extra_vd_ff_v,
                                float extra_vq_ff_v,
                                float voltage_limit_v,
                                float dt_s,
                                CurrentControllerOutput *output);

static inline void current_controller_reset(CurrentControllerState *state) {
    if (state != NULL)
        *state = (CurrentControllerState){0};
}

static inline void current_controller_clear_state(CurrentControllerState *state) {
    if (!state)
        return;
    state->integral_d = 0.0f;
    state->integral_q = 0.0f;
    state->previous_angle = 0.0f;
    state->previous_kp_d = 0.0f;
    state->previous_kp_q = 0.0f;
    state->have_angle = false;
    state->have_gains = false;
}

static inline bool current_controller_validate(const CurrentControllerConfig *controller_config) {
    return controller_config && positive_f32(controller_config->kp_d) &&
           positive_f32(controller_config->kp_q) && positive_f32(controller_config->ki) &&
           positive_f32(controller_config->current_limit_a) &&
           isfinite(controller_config->angle_delay_cycles) &&
           controller_config->angle_delay_cycles >= 0.0f &&
           isfinite(controller_config->deadtime_compensation) &&
           controller_config->deadtime_compensation >= 0.0f &&
           controller_config->deadtime_compensation <= 2.0f &&
           (!controller_config->feedforward || (positive_f32(controller_config->resistance_ohm) &&
                                                positive_f32(controller_config->inductance_d_h) &&
                                                positive_f32(controller_config->inductance_q_h) &&
                                                positive_f32(controller_config->flux_wb)));
}

#endif
