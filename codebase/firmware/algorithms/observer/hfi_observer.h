#ifndef ABD_ALGORITHMS_OBSERVER_HFI_OBSERVER_H
#define ABD_ALGORITHMS_OBSERVER_HFI_OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float frequency_hz, voltage_v, bandwidth_hz, signal_floor_a;
    float polarity_current_a, polarity_contrast;
    uint32_t lock_us, timeout_us;
    bool inverse_saliency;
} HfiObserverConfig;

typedef struct {
    float carrier_rad, demod_x, demod_y, angle_rad, speed_rad_s;
    float positive_x, positive_y, sum_x, sum_y, sum_positive_x, sum_positive_y;
    float demod_phase_rad, phase_error_power;
    uint32_t demod_us, demod_samples;
    float positive_sum, negative_sum, signal_a, bias_a;
    uint32_t elapsed_us, stage_us, stable_us, lost_us, positive_samples, negative_samples;
    uint8_t stage, error;
    bool initialized, configuration_valid, acquired;
    HfiObserverConfig configuration;
} HfiObserverState;

typedef struct {
    float angle_rad, speed_rad_s, alpha_v, beta_v, bias_a, signal_a;
    float fundamental_alpha_a, fundamental_beta_a;
    bool valid;
    uint8_t stage, error;
} HfiObserverOutput;

bool hfi_observer_validate(const HfiObserverConfig *config, float period_s);
bool hfi_observer_step(const HfiObserverConfig *config, HfiObserverState *state,
                      float alpha_a, float beta_a, uint32_t elapsed_us, HfiObserverOutput *output);

#endif
