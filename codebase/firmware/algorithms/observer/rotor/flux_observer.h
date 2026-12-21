#ifndef ABD_ALGORITHMS_OBSERVER_FLUX_OBSERVER_H
#define ABD_ALGORITHMS_OBSERVER_FLUX_OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef enum {
    FLUX_EXTRACTION_PLL = 0,
    FLUX_EXTRACTION_ATAN2 = 1
} FluxExtraction;

typedef struct {
    float resistance_ohm, inductance_d_h, inductance_q_h, magnet_flux_wb;
    float drift_cutoff_hz, pll_bandwidth_hz, speed_filter_hz, signal_floor_wb;
    uint32_t valid_time_us;
    FluxExtraction extraction;
} FluxObserverConfig;

typedef struct {
    float current_alpha_a, current_beta_a, voltage_alpha_v, voltage_beta_v;
    uint32_t elapsed_us;
} FluxObserverInput;

typedef struct {
    float stator_alpha_wb, stator_beta_wb, previous_alpha_a, previous_beta_a;
    float previous_angle_rad, angle_rad, speed_rad_s, emf_v;
    float drift_step, drift_weight, speed_weight, inverse_dt, inductance_step;
    float pll_kp, pll_ki, minimum_speed_rad_s, minimum_emf_v;
    uint32_t coefficients_period_us, valid_elapsed_us, invalid_elapsed_us;
    bool initialized, have_angle, configuration_valid;
    FluxObserverConfig configuration;
} FluxObserverState;

typedef struct {
    float angle_rad, speed_rad_s, magnitude_wb;
    bool valid;
} FluxObserverOutput;

bool flux_observer_validate(const FluxObserverConfig *config);
void flux_observer_reset(FluxObserverState *state);
bool flux_observer_seed(const FluxObserverConfig *config,
                        FluxObserverState *state,
                        float alpha_a,
                        float beta_a,
                        float angle_rad);
bool flux_observer_step(const FluxObserverConfig *config,
                        FluxObserverState *state,
                        const FluxObserverInput *input,
                        FluxObserverOutput *output);

#endif
