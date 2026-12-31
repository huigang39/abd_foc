#ifndef HFI_OBSERVER_H
#define HFI_OBSERVER_H

#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#define HFI_HISTORY_SIZE 128u
#define HFI_INJ_HISTORY_SIZE 64u

typedef struct {
    float frequency_hz, voltage_v, bandwidth_hz, signal_floor_a;
    float polarity_current_a, polarity_contrast;
    uint32_t lock_us, timeout_us;
    bool inverse_saliency;
} HfiObserverConfig;

static inline bool hfi_observer_config_equal(const HfiObserverConfig *a,
                                             const HfiObserverConfig *b) {
    return a->frequency_hz == b->frequency_hz && a->voltage_v == b->voltage_v &&
           a->bandwidth_hz == b->bandwidth_hz && a->signal_floor_a == b->signal_floor_a &&
           a->polarity_current_a == b->polarity_current_a &&
           a->polarity_contrast == b->polarity_contrast && a->lock_us == b->lock_us &&
           a->timeout_us == b->timeout_us && a->inverse_saliency == b->inverse_saliency;
}

typedef struct {
    float v_d, cos_a, sin_a, psi_d;
    float fund_va, fund_vb;
    uint16_t seg_id;
    uint8_t axis, flags;
} HfiInjectionRecord;

typedef struct {
    float angle_rad, velocity_rad_s, velocity_filtered_rad_s, error_filtered, phase_error_power;
    float y_sigma, y_delta, y_d_track, demod_yq;
    float y_d_dc, y_stat_c, y_stat_s;
    float inv_y_sigma, inv_yd_eff, sal_ratio;
    float sum_yd_num, sum_yq_num, sum_v2_den;
    float noise_var, amp_gain;
    float amp_sample_dt, amp_weight, amp_abs_err_filt;
    uint32_t amp_demod_edges;
    float probe_dd_num[3], probe_qd_num[3], probe_den[3];
    float probe_y_dd, probe_y_qd, probe_qq_num, probe_dq_num, probe_q_den;
    uint32_t demod_us, demod_edges, probe_us;
    float positive_sum, negative_sum, signal_a, bias_a;
    uint32_t elapsed_us, stage_us, stable_us, lost_us, positive_samples, negative_samples;
    uint32_t prng;
    uint8_t stage, error, delay_samples, probe_phase;
    bool initialized, configuration_valid, acquired, probe_done;
    bool defer_update, amp_update_pending, amp_qualified, amp_boost_urgent;
    float seg_voltage_v, seg_cos, seg_sin, seg_psi_d;
    float cont_psi_alpha, cont_psi_beta;
    float cached_inv_dt, cached_half_freq_hz;
    uint32_t cached_elapsed_us;
    uint16_t cached_half_samples;
    int8_t seg_sign, cont_sign;
    uint16_t seg_id, seg_half_samples, seg_slots, seg_slot, seg_sub;
    uint8_t seg_axis;
    float hist_alpha[HFI_HISTORY_SIZE], hist_beta[HFI_HISTORY_SIZE];
    uint16_t hist_head, hist_count;
    HfiInjectionRecord inj_hist[HFI_INJ_HISTORY_SIZE];
    uint16_t inj_head, inj_count;
    HfiObserverConfig configuration;
} HfiObserverState;

typedef struct {
    float angle_rad, velocity_rad_s, alpha_v, beta_v, bias_a, signal_a;
    float fundamental_alpha_a, fundamental_beta_a;
    bool valid, axis_valid;
    uint8_t stage, error;
} HfiObserverOutput;

bool hfi_observer_validate(const HfiObserverConfig *config, float period_s);
bool hfi_observer_step(const HfiObserverConfig *config,
                       HfiObserverState *state,
                       float alpha_a,
                       float beta_a,
                       uint32_t elapsed_us,
                       HfiObserverOutput *output);
void hfi_observer_fadeout(const HfiObserverConfig *config,
                          HfiObserverState *state,
                          float angle_rad,
                          float velocity_rad_s,
                          float alpha_a,
                          float beta_a,
                          float injection_gain,
                          uint32_t elapsed_us,
                          HfiObserverOutput *output);

static inline void hfi_observer_reset(HfiObserverState *state) {
    if (!state)
        return;
    memset(state, 0, offsetof(HfiObserverState, hist_alpha));
    state->hist_head = 0;
    state->hist_count = 0;
    state->inj_head = 0;
    state->inj_count = 0;
    state->configuration = (HfiObserverConfig){0};
}

static inline void hfi_observer_subtract_carrier(const HfiObserverState *state,
                                                 uint16_t m,
                                                 uint16_t prior_offset,
                                                 float alpha_a,
                                                 float beta_a,
                                                 float *fund_alpha,
                                                 float *fund_beta) {
    *fund_alpha = alpha_a;
    *fund_beta = beta_a;
    if (!state)
        return;
    const uint8_t d = state->delay_samples;
    if (!d || state->inj_count < d || !state->probe_done || state->y_d_track <= 0.0f) {
        if (m && state->hist_count >= (uint16_t)(m + prior_offset)) {
            const uint16_t im =
                (uint16_t)((state->hist_head - prior_offset - m) & (HFI_HISTORY_SIZE - 1u));
            *fund_alpha = 0.5f * (alpha_a + state->hist_alpha[im]);
            *fund_beta = 0.5f * (beta_a + state->hist_beta[im]);
        }
        return;
    }
    const HfiInjectionRecord *rec =
        &state->inj_hist[(uint16_t)((state->inj_head - d) & (HFI_INJ_HISTORY_SIZE - 1u))];
    if (!(rec->flags & 1u) || rec->psi_d == 0.0f)
        return;
    const float yd = rec->axis == 0u ? state->y_d_track : state->y_sigma;
    const float yq = rec->axis == 0u ? state->demod_yq : 0.0f;
    *fund_alpha = alpha_a - rec->psi_d * (yd * rec->cos_a - yq * rec->sin_a);
    *fund_beta = beta_a - rec->psi_d * (yd * rec->sin_a + yq * rec->cos_a);
}

static inline void hfi_observer_fundamental(const HfiObserverState *state,
                                            float alpha_a,
                                            float beta_a,
                                            float *fund_alpha,
                                            float *fund_beta) {
    hfi_observer_subtract_carrier(
        state, state ? state->seg_half_samples : 0u, 0u, alpha_a, beta_a, fund_alpha, fund_beta);
}

static inline void hfi_observer_record_fundamental_voltage(HfiObserverState *state,
                                                           float fund_alpha_v,
                                                           float fund_beta_v) {
    if (!state || !state->inj_count || !isfinite(fund_alpha_v) || !isfinite(fund_beta_v))
        return;
    HfiInjectionRecord *rec =
        &state->inj_hist[(uint16_t)((state->inj_head - 1u) & (HFI_INJ_HISTORY_SIZE - 1u))];
    rec->fund_va = fund_alpha_v;
    rec->fund_vb = fund_beta_v;
    rec->flags |= 16u;
}

#endif
