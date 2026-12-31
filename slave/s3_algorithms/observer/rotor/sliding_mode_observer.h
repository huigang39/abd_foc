#ifndef SLIDING_MODE_OBSERVER_H
#define SLIDING_MODE_OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float resistance_ohm, inductance_d_h, inductance_q_h;
    float gain_v, boundary_a, emf_filter_hz, pll_bandwidth_hz, velocity_filter_hz;
    float signal_floor_v;
    uint32_t valid_time_us, extraction;
} SlidingModeObserverConfig;

typedef struct {
    float current_alpha_a, current_beta_a, voltage_alpha_v, voltage_beta_v;
    uint32_t elapsed_us;
} SlidingModeObserverInput;

typedef struct {
    float current_alpha_a, current_beta_a, emf_alpha_v, emf_beta_v;
    float previous_alpha_a, previous_beta_a, previous_angle_rad;
    float angle_rad, velocity_rad_s;
    uint32_t valid_elapsed_us, invalid_elapsed_us, direction_elapsed_us;
    int8_t direction;
    bool initialized, have_angle, configuration_valid;
    float model_decay, model_response, correction_scale, filter_weight, velocity_weight;
    float pll_kp, pll_ki, inverse_dt;
    uint32_t coefficients_period_us;
    SlidingModeObserverConfig configuration;
} SlidingModeObserverState;

typedef struct {
    float angle_rad, velocity_rad_s, magnitude_v;
    bool valid;
} SlidingModeObserverOutput;

bool sliding_mode_observer_validate(const SlidingModeObserverConfig *config);
void sliding_mode_observer_reset(SlidingModeObserverState *state);
bool sliding_mode_observer_seed(const SlidingModeObserverConfig *config,
                                SlidingModeObserverState *state,
                                float alpha_a,
                                float beta_a,
                                float angle_rad,
                                float velocity_rad_s);
bool sliding_mode_observer_step(const SlidingModeObserverConfig *config,
                                SlidingModeObserverState *state,
                                const SlidingModeObserverInput *input,
                                SlidingModeObserverOutput *output);

#endif
