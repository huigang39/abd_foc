#ifndef LOAD_TORQUE_H
#define LOAD_TORQUE_H

#include <stdbool.h>
#include <stdint.h>

#define LOAD_TORQUE_FILTER_STAGES 8u

typedef struct {
    float fs;
    float cutoff_hz;
    float q;
    float multiplier[LOAD_TORQUE_FILTER_STAGES];
    float min_hz;
    float tracking_hz;
    float fade_ms;
    float omega_max;
} LoadTorqueFilterConfig;

typedef struct {
    float band_state, low_state;
    float center_hz, coeff_center_hz;
    float inv_q, g, a1, a2;
    float weight, full_hz, max_hz, inv_fade_hz;
    bool svf_primed, center_primed, coeffs_ready;
} LoadTorqueStage;

typedef struct {
    LoadTorqueFilterConfig config;
    LoadTorqueStage stage[LOAD_TORQUE_FILTER_STAGES];
    float lowpass_alpha, lowpass_beta, lowpass_state;
    float freq_alpha, weight_step, inv_min_hz;
    bool configured;
} LoadTorqueFilterState;

bool load_torque_filter_validate(const LoadTorqueFilterConfig *config);
bool load_torque_filter_init(LoadTorqueFilterState *state, const LoadTorqueFilterConfig *config);
void load_torque_filter_reset(LoadTorqueFilterState *state);
bool load_torque_filter_step(LoadTorqueFilterState *state, float torque, float omega_rad_s, bool input_valid, float *output);
#endif
