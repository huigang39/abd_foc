#include "hfi_observer.h"
#include "observer_math.h"
#include <string.h>

enum {
    HFI_HISTORY_MASK = HFI_HISTORY_SIZE - 1u,
    HFI_INJ_HISTORY_MASK = HFI_INJ_HISTORY_SIZE - 1u,
    HFI_REC_VALID = 1u,
    HFI_REC_SLOT_END = 2u,
    HFI_REC_SEG_END = 4u,
    HFI_REC_CONT = 8u,
    HFI_REC_FUND_V = 16u
};

FAST_FUNC static uint32_t hfi_prng_next(HfiObserverState *state) {
    uint32_t x = state->prng ? state->prng : 0x2468ace1u;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    state->prng = x;
    return x;
}

FAST_FUNC static uint16_t hfi_half_samples(const HfiObserverConfig *config, float dt) {
    const float raw = 0.5f / (config->frequency_hz * dt);
    uint32_t m = raw > 1.0f ? (uint32_t)(raw + 0.5f) : 1u;
    if (m < 1u)
        m = 1u;
    if (m > 50u)
        m = 50u;
    return (uint16_t)m;
}

NOINLINE COLD_FUNC static void hfi_reset_probe(HfiObserverState *state) {
    memset(state->probe_dd_num, 0, sizeof(state->probe_dd_num));
    memset(state->probe_qd_num, 0, sizeof(state->probe_qd_num));
    memset(state->probe_den, 0, sizeof(state->probe_den));
    state->probe_y_dd = 0.0f;
    state->probe_y_qd = 0.0f;
    state->probe_qq_num = 0.0f;
    state->probe_dq_num = 0.0f;
    state->probe_q_den = 0.0f;
    state->y_d_dc = 0.0f;
    state->y_stat_c = 0.0f;
    state->y_stat_s = 0.0f;
    state->probe_us = 0u;
    state->probe_phase = 0u;
}

FAST_FUNC static void hfi_refresh_timing_cache(const HfiObserverConfig *config,
                                               HfiObserverState *state,
                                               uint32_t elapsed_us,
                                               float dt) {
    if (state->cached_elapsed_us != elapsed_us ||
        state->cached_half_freq_hz != config->frequency_hz) {
        const float us_per_second = 1e6f;
        const float nyquist_half_ratio = 0.499f;
        state->cached_inv_dt = us_per_second / (float)elapsed_us;
        state->cached_elapsed_us = elapsed_us;
        state->cached_half_freq_hz = config->frequency_hz;
        state->cached_half_samples =
            config->frequency_hz * dt >= nyquist_half_ratio ? 1u : hfi_half_samples(config, dt);
    }
}

FAST_FUNC static void hfi_begin_segment(const HfiObserverConfig *config,
                                        HfiObserverState *state,
                                        float voltage_v,
                                        uint8_t axis,
                                        float dt,
                                        uint16_t m) {
    const uint32_t r = hfi_prng_next(state);
    const bool ultrasonic = (m == 1u) && (config->frequency_hz >= 15900.0f);
    const bool wide_spread =
        (m == 1u) && !ultrasonic && state->probe_done && state->stage != 1u && state->stage != 2u;
    const float vel_abs =
        fmaxf(fabsf(state->velocity_filtered_rad_s), fabsf(state->velocity_rad_s));
    const bool calm = fabsf(state->error_filtered) < 0.05f;
    const uint16_t k =
        ultrasonic
            ? ((state->stage == 1u || state->stage == 2u) ? 2u : 8u)
            : (wide_spread ? ((state->acquired && state->stage == 3u && calm && vel_abs < 25.0f &&
                               state->phase_error_power < 0.012f)
                                  ? (uint16_t)(8u + ((r >> 1) & 7u))
                                  : ((calm && vel_abs < 80.0f && state->phase_error_power < 0.020f)
                                         ? (uint16_t)(3u + ((r >> 1) & 3u))
                                         : (uint16_t)(1u + ((r >> 1) & 1u))))
                           : (uint16_t)(1u + ((r >> 1) & 1u)));
    const uint16_t slots = (uint16_t)(2u * k + 1u);
    const float mid_dt = 0.5f * (float)((uint32_t)slots * (uint32_t)m) * dt;
    const float axis_offset = axis ? MATH_HALF_PI : 0.0f;
    const float inj_angle =
        angle_wrap_signed(state->angle_rad + state->velocity_rad_s * mid_dt + axis_offset);
    angle_sincos(inj_angle, &state->seg_sin, &state->seg_cos);
    state->seg_voltage_v = voltage_v;
    state->seg_sign = ultrasonic ? (state->seg_sign >= 0 ? -1 : 1) : ((r & 1u) ? 1 : -1);
    state->seg_half_samples = m;
    state->seg_slots = slots;
    state->seg_slot = 0u;
    state->seg_sub = 0u;
    state->seg_psi_d = 0.0f;
    state->seg_axis = axis;
    ++state->seg_id;
    if (!state->seg_id)
        state->seg_id = 1u;
}

FAST_FUNC static float hfi_slot_multiplier(uint16_t slot, uint16_t slots, int8_t sign) {
    const float s = (float)sign;
    if (slot == 0u || slot + 1u >= slots)
        return 0.5f * s;
    return (slot & 1u) ? -s : s;
}

FAST_FUNC static void hfi_record_emission(HfiObserverState *state,
                                          float v_d,
                                          float cos_a,
                                          float sin_a,
                                          float psi_d,
                                          uint16_t seg_id,
                                          uint8_t axis,
                                          uint8_t flags) {
    state->inj_hist[state->inj_head] = (HfiInjectionRecord){.v_d = v_d,
                                                            .cos_a = cos_a,
                                                            .sin_a = sin_a,
                                                            .psi_d = psi_d,
                                                            .seg_id = seg_id,
                                                            .axis = axis,
                                                            .flags = flags};
    state->inj_head = (uint16_t)((state->inj_head + 1u) & HFI_INJ_HISTORY_MASK);
    if (state->inj_count < HFI_INJ_HISTORY_SIZE)
        ++state->inj_count;
}

FAST_FUNC static void hfi_emit_segment(const HfiObserverConfig *config,
                                       HfiObserverState *state,
                                       float voltage_v,
                                       uint8_t axis,
                                       float dt,
                                       uint16_t m,
                                       float *alpha_v,
                                       float *beta_v) {
    if (!state->seg_slots) {
        if (voltage_v <= 1e-6f) {
            hfi_record_emission(state, 0.0f, 1.0f, 0.0f, 0.0f, 0u, axis, 0u);
            *alpha_v = 0.0f;
            *beta_v = 0.0f;
            return;
        }
        hfi_begin_segment(config, state, voltage_v, axis, dt, m);
    }
    const float mult = hfi_slot_multiplier(state->seg_slot, state->seg_slots, state->seg_sign);
    const float v_d = state->seg_voltage_v * mult;
    const bool is_slot_end = (uint16_t)(state->seg_sub + 1u) >= state->seg_half_samples;
    const bool is_seg_end = is_slot_end && (uint16_t)(state->seg_slot + 1u) >= state->seg_slots;
    state->seg_psi_d = is_seg_end ? 0.0f : (state->seg_psi_d + v_d * dt);
    uint8_t flags = HFI_REC_VALID;
    if (is_slot_end && state->seg_slot >= 1u)
        flags |= HFI_REC_SLOT_END;
    if (is_seg_end)
        flags |= HFI_REC_SEG_END;
    hfi_record_emission(state,
                        v_d,
                        state->seg_cos,
                        state->seg_sin,
                        state->seg_psi_d,
                        state->seg_id,
                        state->seg_axis,
                        flags);
    *alpha_v = v_d * state->seg_cos;
    *beta_v = v_d * state->seg_sin;
    if (is_slot_end) {
        state->seg_sub = 0u;
        ++state->seg_slot;
        if (is_seg_end)
            state->seg_slots = 0u;
    } else {
        ++state->seg_sub;
    }
}

FAST_FUNC static void hfi_emit_continuous(HfiObserverState *state,
                                          float voltage_v,
                                          float dt,
                                          float inv_dt,
                                          float *alpha_v,
                                          float *beta_v) {
    if (voltage_v <= 1e-6f) {
        if (state->cont_sign != 0) {
            *alpha_v = -state->cont_psi_alpha * inv_dt;
            *beta_v = -state->cont_psi_beta * inv_dt;
            state->cont_psi_alpha = 0.0f;
            state->cont_psi_beta = 0.0f;
            state->cont_sign = 0;
            hfi_record_emission(state, 0.0f, 1.0f, 0.0f, 0.0f, state->seg_id, 0u, HFI_REC_CONT);
        } else {
            hfi_record_emission(state, 0.0f, 1.0f, 0.0f, 0.0f, 0u, 0u, 0u);
            *alpha_v = 0.0f;
            *beta_v = 0.0f;
        }
        return;
    }
    if (!state->cont_sign) {
        state->cont_psi_alpha = 0.0f;
        state->cont_psi_beta = 0.0f;
        state->cont_sign = 1;
        state->seg_half_samples = 1u;
        ++state->seg_id;
        if (!state->seg_id)
            state->seg_id = 1u;
    }
    const int8_t p = state->cont_sign;
    float s, c;
    angle_sincos(state->angle_rad, &s, &c);
    const float psi_mag = 0.5f * (float)p * voltage_v * dt;
    const float next_psi_a = psi_mag * c;
    const float next_psi_b = psi_mag * s;
    *alpha_v = (next_psi_a - state->cont_psi_alpha) * inv_dt;
    *beta_v = (next_psi_b - state->cont_psi_beta) * inv_dt;
    state->cont_psi_alpha = next_psi_a;
    state->cont_psi_beta = next_psi_b;
    state->cont_sign = (int8_t)(-p);
    hfi_record_emission(state,
                        (float)p * voltage_v,
                        c,
                        s,
                        psi_mag,
                        state->seg_id,
                        0u,
                        HFI_REC_VALID | HFI_REC_SLOT_END | HFI_REC_CONT);
}

static inline void hfi_record_history(HfiObserverState *state, float alpha_a, float beta_a) {
    const uint16_t cur_hist = state->hist_head;
    state->hist_alpha[cur_hist] = alpha_a;
    state->hist_beta[cur_hist] = beta_a;
    state->hist_head = (uint16_t)((cur_hist + 1u) & HFI_HISTORY_MASK);
    if (state->hist_count < HFI_HISTORY_SIZE)
        ++state->hist_count;
}

COLD_FUNC bool hfi_observer_validate(const HfiObserverConfig *config, float period_s) {
    return config && isfinite(period_s) && period_s > 0 && isfinite(config->frequency_hz) &&
           config->frequency_hz >= 500 && config->frequency_hz * period_s <= 0.5001f &&
           isfinite(config->voltage_v) && config->voltage_v > 0 && isfinite(config->bandwidth_hz) &&
           config->bandwidth_hz >= 1 && config->bandwidth_hz < config->frequency_hz * 0.1f &&
           isfinite(config->signal_floor_a) && config->signal_floor_a > 0 &&
           isfinite(config->polarity_current_a) && config->polarity_current_a > 0 &&
           isfinite(config->polarity_contrast) && config->polarity_contrast >= 0.02f &&
           config->polarity_contrast <= 0.5f && config->lock_us >= 50000u &&
           config->timeout_us >= 1000000u && config->timeout_us <= 10000000u;
}

FAST_FUNC bool hfi_observer_step(const HfiObserverConfig *config,
                                 HfiObserverState *state,
                                 float alpha_a,
                                 float beta_a,
                                 uint32_t elapsed_us,
                                 HfiObserverOutput *output) {
    if (!state || !output)
        return false;
    const float dt = elapsed_us * 1e-6f;
    if (!config || !elapsed_us || elapsed_us > 1000000u || config->frequency_hz * dt > 0.5001f ||
        !isfinite(alpha_a) || !isfinite(beta_a)) {
        *output = (HfiObserverOutput){0};
        return false;
    }
    if (!state->configuration_valid ||
        (config != &state->configuration &&
         !hfi_observer_config_equal(config, &state->configuration))) {
        if (!hfi_observer_validate(config, dt)) {
            *output = (HfiObserverOutput){0};
            return false;
        }
        state->configuration = *config;
        state->configuration_valid = true;
    }
    if (state->error) {
        *output = (HfiObserverOutput){.error = state->error};
        return false;
    }
    if (state->amp_gain <= 0.0f)
        state->amp_gain = 1.0f;
    if (state->elapsed_us < 30000000u)
        state->elapsed_us += elapsed_us;
    if (state->stage_us < 30000000u)
        state->stage_us += elapsed_us;

    hfi_refresh_timing_cache(config, state, elapsed_us, dt);
    const uint16_t m = state->cached_half_samples;
    const float inv_dt = state->cached_inv_dt;
    const bool ultrasonic = (m == 1u) && (config->frequency_hz >= 15900.0f);
    const float slot_dt = (float)m * dt;
    const float sign = config->inverse_saliency ? -1.0f : 1.0f;

    const uint16_t cur_hist = state->hist_head;
    const bool have_d2 = state->hist_count >= (uint16_t)(2u * m);
    float d2_alpha = 0.0f, d2_beta = 0.0f;
    if (have_d2) {
        const uint16_t i1 = (uint16_t)((cur_hist - m) & HFI_HISTORY_MASK);
        const uint16_t i2 = (uint16_t)((cur_hist - (uint16_t)(2u * m)) & HFI_HISTORY_MASK);
        d2_alpha = alpha_a - 2.0f * state->hist_alpha[i1] + state->hist_alpha[i2];
        d2_beta = beta_a - 2.0f * state->hist_beta[i1] + state->hist_beta[i2];
    }
    hfi_record_history(state, alpha_a, beta_a);

    float fund_alpha = alpha_a, fund_beta = beta_a;
    hfi_observer_subtract_carrier(state, m, 1u, alpha_a, beta_a, &fund_alpha, &fund_beta);

    state->angle_rad = angle_wrap_signed(state->angle_rad + state->velocity_rad_s * dt);

    const float ramp = fminf(1.0f, state->elapsed_us * 0.0002f);
    const uint32_t min_probe_us = (uint32_t)(32u * (uint32_t)m * elapsed_us);
    const uint32_t probe_window_us = min_probe_us > 16000u ? min_probe_us : 16000u;

    if (!state->probe_done) {
        if (ramp >= 0.99f) {
            state->probe_us += elapsed_us;
            if (have_d2) {
                if (state->probe_phase == 0u) {
                    for (uint8_t d = 1u; d <= 3u; ++d) {
                        if (state->inj_count < (uint16_t)(d + m))
                            continue;
                        const HfiInjectionRecord *rec = &state->inj_hist[(
                            uint16_t)((state->inj_head - d) & HFI_INJ_HISTORY_MASK)];
                        const HfiInjectionRecord *prev = &state->inj_hist[(
                            uint16_t)((state->inj_head - d - m) & HFI_INJ_HISTORY_MASK)];
                        if (!(rec->flags & HFI_REC_SLOT_END) || !(prev->flags & HFI_REC_VALID) ||
                            rec->seg_id != prev->seg_id || rec->axis != 0u)
                            continue;
                        const float dv = rec->v_d - prev->v_d;
                        if (fabsf(dv) < 0.25f * config->voltage_v)
                            continue;
                        const float d2_id = d2_alpha * rec->cos_a + d2_beta * rec->sin_a;
                        const float d2_iq = -d2_alpha * rec->sin_a + d2_beta * rec->cos_a;
                        state->probe_dd_num[d - 1u] += dv * d2_id;
                        state->probe_qd_num[d - 1u] += dv * d2_iq;
                        state->probe_den[d - 1u] += dv * dv * slot_dt;
                    }
                    if (state->probe_us >= probe_window_us && !state->seg_slots) {
                        uint8_t best_d = 0u;
                        float best_y = 0.0f;
                        for (uint8_t i = 0u; i < 3u; ++i) {
                            if (state->probe_den[i] <= 0.0f)
                                continue;
                            const float y = state->probe_dd_num[i] / state->probe_den[i];
                            if (y > best_y) {
                                best_y = y;
                                best_d = (uint8_t)(i + 1u);
                            }
                        }
                        if (best_d > 0u && best_y > 0.0f) {
                            state->delay_samples = best_d;
                            state->probe_y_dd =
                                state->probe_dd_num[best_d - 1u] / state->probe_den[best_d - 1u];
                            state->probe_y_qd =
                                state->probe_qd_num[best_d - 1u] / state->probe_den[best_d - 1u];
                            state->probe_qq_num = 0.0f;
                            state->probe_dq_num = 0.0f;
                            state->probe_q_den = 0.0f;
                            state->probe_us = 0u;
                            state->probe_phase = 1u;
                        } else {
                            hfi_reset_probe(state);
                        }
                    }
                } else {
                    const uint8_t d = state->delay_samples;
                    if (d > 0u && state->inj_count >= (uint16_t)(d + m)) {
                        const HfiInjectionRecord *rec = &state->inj_hist[(
                            uint16_t)((state->inj_head - d) & HFI_INJ_HISTORY_MASK)];
                        const HfiInjectionRecord *prev = &state->inj_hist[(
                            uint16_t)((state->inj_head - d - m) & HFI_INJ_HISTORY_MASK)];
                        if ((rec->flags & HFI_REC_SLOT_END) && (prev->flags & HFI_REC_VALID) &&
                            rec->seg_id == prev->seg_id && rec->axis == 1u) {
                            const float dv = rec->v_d - prev->v_d;
                            if (fabsf(dv) >= 0.25f * config->voltage_v) {
                                const float d2_iq = d2_alpha * rec->cos_a + d2_beta * rec->sin_a;
                                const float d2_id =
                                    -(-d2_alpha * rec->sin_a + d2_beta * rec->cos_a);
                                state->probe_qq_num += dv * d2_iq;
                                state->probe_dq_num += dv * d2_id;
                                state->probe_q_den += dv * dv * slot_dt;
                            }
                        }
                    }
                    if (state->probe_us >= probe_window_us && !state->seg_slots) {
                        if (state->probe_q_den > 0.0f) {
                            const float y_qq = state->probe_qq_num / state->probe_q_den;
                            const float y_dq = state->probe_dq_num / state->probe_q_den;
                            const float y_sigma = 0.5f * (state->probe_y_dd + y_qq);
                            const float c2 = sign * 0.5f * (state->probe_y_dd - y_qq);
                            const float s2 = sign * 0.5f * (state->probe_y_qd + y_dq);
                            const float y_delta = sqrtf(c2 * c2 + s2 * s2);
                            const float sal_est = config->voltage_v * slot_dt * y_delta;
                            const float car_est = config->voltage_v * slot_dt * y_sigma;
                            if (y_sigma > 0.0f && y_delta > 0.0f && y_delta < y_sigma * 0.6f &&
                                sal_est >= config->signal_floor_a * 0.7f &&
                                car_est >= config->signal_floor_a * 4.0f) {
                                const float theta_err = 0.5f * observer_atan2(s2, c2);
                                if (!state->initialized) {
                                    state->angle_rad =
                                        angle_wrap_signed(state->angle_rad + theta_err);
                                    state->initialized = true;
                                } else if (fabsf(theta_err) < MATH_TAU * 0.2f) {
                                    state->angle_rad =
                                        angle_wrap_signed(state->angle_rad + theta_err);
                                }
                                state->y_sigma = y_sigma;
                                state->y_delta = y_delta;
                                state->y_d_track = y_sigma + sign * y_delta;
                                state->y_d_dc = state->y_d_track;
                                state->y_stat_c = 0.0f;
                                state->y_stat_s = 0.0f;
                                state->inv_y_sigma = 1.0f / y_sigma;
                                state->sal_ratio = y_delta * state->inv_y_sigma;
                                state->inv_yd_eff = 1.0f / fmaxf(y_delta, y_sigma * 0.025f);
                                state->demod_yq = 0.0f;
                                state->signal_a = sal_est;
                                state->phase_error_power = 0.0f;
                                state->probe_done = true;
                                state->probe_phase = 2u;
                                state->demod_us = 0u;
                                state->demod_edges = 0u;
                                state->sum_yd_num = 0.0f;
                                state->sum_yq_num = 0.0f;
                                state->sum_v2_den = 0.0f;
                            } else {
                                hfi_reset_probe(state);
                            }
                        } else {
                            hfi_reset_probe(state);
                        }
                    }
                }
            }
        }
    } else if (ramp < (state->stage == 3u ? 0.25f : 0.99f)) {
        state->sum_yd_num = 0.0f;
        state->sum_yq_num = 0.0f;
        state->sum_v2_den = 0.0f;
        state->demod_us = 0u;
        state->demod_edges = 0u;
    } else {
        state->demod_us += elapsed_us;
        const uint8_t d = state->delay_samples;
        bool seg_finished = false;
        float active_seg_v = config->voltage_v * ramp * state->amp_gain;
        if (have_d2 && d > 0u && state->inj_count >= (uint16_t)(d + m)) {
            const HfiInjectionRecord *rec =
                &state->inj_hist[(uint16_t)((state->inj_head - d) & HFI_INJ_HISTORY_MASK)];
            const HfiInjectionRecord *prev =
                &state->inj_hist[(uint16_t)((state->inj_head - d - m) & HFI_INJ_HISTORY_MASK)];
            if ((rec->flags & HFI_REC_CONT) && m == 1u && state->inj_count >= (uint16_t)(d + 2u)) {
                const HfiInjectionRecord *prev2 =
                    &state->inj_hist[(uint16_t)((state->inj_head - d - 2u) & HFI_INJ_HISTORY_MASK)];
                if ((rec->flags & HFI_REC_VALID) && (prev->flags & HFI_REC_CONT) &&
                    (prev2->flags & HFI_REC_CONT) && rec->seg_id == prev->seg_id &&
                    prev->seg_id == prev2->seg_id && rec->axis == 0u) {
                    const float d2_psi_a = rec->psi_d * rec->cos_a -
                                           2.0f * prev->psi_d * prev->cos_a +
                                           prev2->psi_d * prev2->cos_a;
                    const float d2_psi_b = rec->psi_d * rec->sin_a -
                                           2.0f * prev->psi_d * prev->sin_a +
                                           prev2->psi_d * prev2->sin_a;
                    const float dv = (d2_psi_a * prev->cos_a + d2_psi_b * prev->sin_a) * inv_dt;
                    if (fabsf(dv) > 1e-4f) {
                        float d2_id = d2_alpha * prev->cos_a + d2_beta * prev->sin_a;
                        float d2_iq = -d2_alpha * prev->sin_a + d2_beta * prev->cos_a;
                        if ((rec->flags & HFI_REC_FUND_V) && (prev->flags & HFI_REC_FUND_V)) {
                            const float df_a = (rec->fund_va - prev->fund_va) * dt;
                            const float df_b = (rec->fund_vb - prev->fund_vb) * dt;
                            const float df_d = df_a * prev->cos_a + df_b * prev->sin_a;
                            const float df_q = -df_a * prev->sin_a + df_b * prev->cos_a;
                            const float yd_adm =
                                state->y_d_track > 0.0f ? state->y_d_track : state->y_sigma;
                            const float yq_adm = fmaxf(0.0f, 2.0f * state->y_sigma - yd_adm);
                            d2_id -= yd_adm * df_d;
                            d2_iq -= yq_adm * df_q;
                        }
                        if (state->acquired && state->stage == 3u) {
                            const float c2a = prev->cos_a * prev->cos_a - prev->sin_a * prev->sin_a;
                            const float s2a = 2.0f * prev->sin_a * prev->cos_a;
                            d2_id -= dv * slot_dt * (state->y_stat_c * c2a + state->y_stat_s * s2a);
                            d2_iq -=
                                dv * slot_dt * (-state->y_stat_c * s2a + state->y_stat_s * c2a);
                        }
                        const float yd_lim = fmaxf(state->y_delta, state->y_sigma * 0.025f);
                        const float iq_clip =
                            fabsf(dv) * slot_dt * yd_lim * 1.5f + config->signal_floor_a * 4.0f;
                        const float d2_iq_clamped = fmaxf(-iq_clip, fminf(iq_clip, d2_iq));
                        state->sum_yd_num += dv * d2_id;
                        state->sum_yq_num += dv * d2_iq_clamped;
                        state->sum_v2_den += dv * dv * slot_dt;
                        ++state->demod_edges;
                        const float expected_iq = dv * slot_dt * state->demod_yq;
                        const float scale_v = fmaxf(fabsf(rec->v_d), fabsf(prev->v_d));
                        const float res_a = (d2_iq - expected_iq) * (scale_v / fabsf(dv));
                        const float outlier_a =
                            fmaxf(config->voltage_v * slot_dt * state->y_delta * 3.0f,
                                  config->signal_floor_a * 25.0f);
                        if (fabsf(res_a) <= outlier_a)
                            state->noise_var += (res_a * res_a - state->noise_var) * 0.02f;
                        active_seg_v = fmaxf(fabsf(prev->v_d), 1e-4f);
                    }
                }
            } else if ((rec->flags & HFI_REC_SLOT_END) && (prev->flags & HFI_REC_VALID) &&
                       rec->seg_id == prev->seg_id && rec->axis == 0u) {
                const float dv = rec->v_d - prev->v_d;
                if (fabsf(dv) > 1e-4f) {
                    float d2_id = d2_alpha * rec->cos_a + d2_beta * rec->sin_a;
                    float d2_iq = -d2_alpha * rec->sin_a + d2_beta * rec->cos_a;
                    if (state->inj_count >= (uint16_t)(d + 2u * m)) {
                        float df_a = 0.0f, df_b = 0.0f;
                        bool all_fund = true;
                        for (uint16_t j = 0u; j < m; ++j) {
                            const HfiInjectionRecord *r1 = &state->inj_hist[(
                                uint16_t)((state->inj_head - d - j) & HFI_INJ_HISTORY_MASK)];
                            const HfiInjectionRecord *r0 = &state->inj_hist[(
                                uint16_t)((state->inj_head - d - m - j) & HFI_INJ_HISTORY_MASK)];
                            if (!(r1->flags & HFI_REC_FUND_V) || !(r0->flags & HFI_REC_FUND_V)) {
                                all_fund = false;
                                break;
                            }
                            df_a += (r1->fund_va - r0->fund_va) * dt;
                            df_b += (r1->fund_vb - r0->fund_vb) * dt;
                        }
                        if (all_fund) {
                            const float df_d = df_a * rec->cos_a + df_b * rec->sin_a;
                            const float df_q = -df_a * rec->sin_a + df_b * rec->cos_a;
                            const float yd_adm =
                                state->y_d_track > 0.0f ? state->y_d_track : state->y_sigma;
                            const float yq_adm = fmaxf(0.0f, 2.0f * state->y_sigma - yd_adm);
                            d2_id -= yd_adm * df_d;
                            d2_iq -= yq_adm * df_q;
                        }
                    }
                    if (state->acquired && state->stage == 3u) {
                        const float c2a = rec->cos_a * rec->cos_a - rec->sin_a * rec->sin_a;
                        const float s2a = 2.0f * rec->sin_a * rec->cos_a;
                        d2_id -= dv * slot_dt * (state->y_stat_c * c2a + state->y_stat_s * s2a);
                        d2_iq -= dv * slot_dt * (-state->y_stat_c * s2a + state->y_stat_s * c2a);
                    }
                    const float yd_lim = fmaxf(state->y_delta, state->y_sigma * 0.025f);
                    const float iq_clip =
                        fabsf(dv) * slot_dt * yd_lim * 1.5f + config->signal_floor_a * 4.0f;
                    const float d2_iq_clamped = fmaxf(-iq_clip, fminf(iq_clip, d2_iq));
                    state->sum_yd_num += dv * d2_id;
                    state->sum_yq_num += dv * d2_iq_clamped;
                    state->sum_v2_den += dv * dv * slot_dt;
                    ++state->demod_edges;
                    const float expected_iq = dv * slot_dt * state->demod_yq;
                    const float scale_v = fmaxf(fabsf(rec->v_d), fabsf(prev->v_d));
                    const float res_a = (d2_iq - expected_iq) * (scale_v / fabsf(dv));
                    const float outlier_a =
                        fmaxf(config->voltage_v * slot_dt * state->y_delta * 3.0f,
                              config->signal_floor_a * 25.0f);
                    if (fabsf(res_a) <= outlier_a)
                        state->noise_var += (res_a * res_a - state->noise_var) * 0.02f;
                }
                if (rec->flags & HFI_REC_SEG_END) {
                    seg_finished = true;
                    active_seg_v = fmaxf(fabsf(rec->v_d) * 2.0f, 1e-4f);
                }
            }
        }
        const uint32_t max_demod_us = (uint32_t)(8u * (uint32_t)m * elapsed_us);
        const uint32_t min_batch_us = ultrasonic ? 200u : 400u;
        const bool update_ready =
            (seg_finished && state->demod_edges > 0u && state->demod_us >= 200u) ||
            (state->demod_edges >= 4u &&
             state->demod_us >= (max_demod_us > min_batch_us ? max_demod_us : min_batch_us)) ||
            state->demod_us >= (max_demod_us > 1000u ? max_demod_us : 1000u);
        const bool update = update_ready && (!state->defer_update || state->demod_us >= 1200u);
        if (update) {
            if (state->y_sigma > 0.0f && state->inv_y_sigma <= 0.0f) {
                state->inv_y_sigma = 1.0f / state->y_sigma;
                state->sal_ratio = state->y_delta * state->inv_y_sigma;
                state->inv_yd_eff = 1.0f / fmaxf(state->y_delta, state->y_sigma * 0.025f);
            }
            const float sample_dt = state->demod_us * 1e-6f;
            const float pll_vel = fabsf(state->velocity_rad_s);
            const float dyn_vel = fmaxf(pll_vel, fabsf(state->velocity_filtered_rad_s));
            const float base_bw_hz =
                fmaxf(config->bandwidth_hz,
                      fminf(config->frequency_hz * 0.0045f, ultrasonic ? 58.0f : 38.0f));
            const float quiet_bw_hz =
                ultrasonic ? base_bw_hz
                           : fminf(base_bw_hz, fmaxf(config->bandwidth_hz, base_bw_hz * 0.85f));
            const float calm_vel = fminf(1.0f, fmaxf(0.0f, (pll_vel - 5.0f) * (1.0f / 15.0f)));
            const float calm_err =
                fminf(1.0f, fmaxf(0.0f, (fabsf(state->error_filtered) - 0.03f) * (1.0f / 0.05f)));
            const float low_active =
                (state->acquired && state->stage == 3u) ? fmaxf(calm_vel, calm_err) : 1.0f;
            const float lo_bw_hz = quiet_bw_hz + low_active * (base_bw_hz - quiet_bw_hz);
            const float max_dyn_bw =
                fmaxf(base_bw_hz, fminf(config->frequency_hz * 0.0070f, 80.0f));
            const float dyn_mix = fminf(1.0f, fmaxf(0.0f, (dyn_vel - 20.0f) * (1.0f / 80.0f)));
            const float eff_bw_hz = lo_bw_hz + dyn_mix * (max_dyn_bw - lo_bw_hz);
            const float cutoff_floor = ultrasonic ? 200.0f : (100.0f + 50.0f * low_active);
            const float cutoff =
                fminf(config->frequency_hz * 0.14f, fmaxf(cutoff_floor, eff_bw_hz * 4.2f));
            const float k = MATH_TAU * cutoff * sample_dt;
            const float weight = k / (1.0f + k);
            if (state->sum_v2_den > 0.0f) {
                const float inv_v2 = 1.0f / state->sum_v2_den;
                float yd_meas = state->sum_yd_num * inv_v2;
                float yq_meas = state->sum_yq_num * inv_v2;
                const float yd_eff = fmaxf(state->y_delta, state->y_sigma * 0.025f);
                const float yd_cap = state->y_sigma > 0.0f ? state->y_sigma * 3.0f : 1e9f;
                const float yq_cap = yd_eff > 0.0f ? yd_eff * 1.25f : 1e9f;
                yd_meas = fmaxf(0.0f, fminf(yd_cap, yd_meas));
                yq_meas = fmaxf(-yq_cap, fminf(yq_cap, yq_meas));
                state->y_d_track += weight * (yd_meas - state->y_d_track);
                state->demod_yq += weight * (yq_meas - state->demod_yq);
                if (state->acquired && state->stage == 3u && state->y_delta > 0.0f) {
                    if (state->y_d_dc <= 0.0f)
                        state->y_d_dc = yd_meas;
                    const float vel_abs = fabsf(state->velocity_rad_s);
                    const float dc_w = fmaxf(0.35f, vel_abs * 0.40f) * sample_dt;
                    state->y_d_dc += (dc_w / (1.0f + dc_w)) * (yd_meas - state->y_d_dc);
                    const float stat_gate = fminf(1.0f, fmaxf(0.0f, (vel_abs - 0.25f) * 2.0f));
                    if (stat_gate > 0.0f && fabsf(state->error_filtered) < 0.22f) {
                        float s_est, c_est;
                        angle_sincos(state->angle_rad, &s_est, &c_est);
                        const float c2_est = c_est * c_est - s_est * s_est;
                        const float s2_est = 2.0f * s_est * c_est;
                        const float yd_err = yd_meas - state->y_d_dc;
                        const float g_stat = fminf(1.4f, vel_abs * 0.65f) * stat_gate * sample_dt;
                        const float leak_stat = 0.015f * sample_dt;
                        state->y_stat_c += g_stat * yd_err * c2_est - leak_stat * state->y_stat_c;
                        state->y_stat_s += g_stat * yd_err * s2_est - leak_stat * state->y_stat_s;
                        const float stat_lim = state->y_delta * 0.45f;
                        const float stat_norm = sqrtf(state->y_stat_c * state->y_stat_c +
                                                      state->y_stat_s * state->y_stat_s);
                        if (stat_norm > stat_lim && stat_norm > 1e-9f) {
                            const float sc = stat_lim / stat_norm;
                            state->y_stat_c *= sc;
                            state->y_stat_s *= sc;
                        }
                    }
                }
                const uint32_t pol_start_us = state->stage == 1u ? 2000u : 2500u;
                if ((state->stage == 1u || state->stage == 2u) && state->stage_us >= pol_start_us) {
                    const float metric = config->voltage_v * slot_dt * yd_meas;
                    if (metric >= config->signal_floor_a * 4.0f) {
                        if (state->stage == 1u) {
                            state->positive_sum += metric;
                            ++state->positive_samples;
                        } else {
                            state->negative_sum += metric;
                            ++state->negative_samples;
                        }
                    }
                }
            } else if (ramp >= 0.99f) {
                state->y_d_track += weight * (0.0f - state->y_d_track);
                state->demod_yq += weight * (0.0f - state->demod_yq);
            }
            const float carrier_a = active_seg_v * slot_dt * state->y_d_track;
            const float sal_ratio = state->sal_ratio;
            const float sal_a = carrier_a * sal_ratio;
            const bool qualified = state->y_delta > 0.0f && state->y_d_track > 0.0f &&
                                   sal_a >= config->signal_floor_a &&
                                   carrier_a >= config->signal_floor_a * 4.0f &&
                                   state->y_delta < state->y_sigma * 0.6f;

            float error = 0.0f;
            const bool polarity_settling =
                state->stage == 3u && !state->acquired && state->stage_us < 15000u &&
                (state->positive_samples > 0u || fabsf(state->bias_a) > 1e-3f);
            if (state->stage == 1u || state->stage == 2u || polarity_settling) {
                state->velocity_rad_s = 0.0f;
                state->velocity_filtered_rad_s = 0.0f;
                state->error_filtered = 0.0f;
                state->signal_a = qualified ? sal_a : 0.0f;
            } else if (qualified) {
                state->signal_a = sal_a;
                const float s2 =
                    fmaxf(-0.95f, fminf(0.95f, sign * state->demod_yq * state->inv_yd_eff));
                error = 0.5f * observer_asin(s2);
                state->error_filtered +=
                    (sample_dt / (0.006f + sample_dt)) * (error - state->error_filtered);
                const float err_mag = fmaxf(fabsf(state->error_filtered), fabsf(error) * 0.5f);
                const float bw_scale =
                    err_mag <= 0.08f ? 1.0f : fminf(1.6f, 1.0f + (err_mag - 0.08f) * 5.0f);
                const float bandwidth = MATH_TAU * eff_bw_hz * bw_scale;
                const float max_velocity = fminf(1500.0f, config->frequency_hz * MATH_TAU * 0.1f);
                state->velocity_rad_s += bandwidth * bandwidth * sample_dt * error;
                state->velocity_rad_s =
                    fmaxf(-max_velocity, fminf(max_velocity, state->velocity_rad_s));
                const float err_boost =
                    fminf(1.0f, fmaxf(0.0f, (fabsf(state->error_filtered) - 0.07f) * 10.0f));
                const float speed_taper =
                    (state->acquired && state->stage == 3u)
                        ? fminf(1.0f, fmaxf(0.0f, (dyn_vel - 18.0f) * (1.0f / 72.0f))) *
                              (1.0f - err_boost)
                        : 0.0f;
                const float lead_mix = fmaxf(dyn_mix * err_boost, err_boost);
                const float base_tau = (ultrasonic ? 0.0012f : 0.0018f) - 0.0005f * lead_mix;
                const float vel_tau = base_tau + 0.0033f * speed_taper;
                const float base_lead = (ultrasonic ? 1.70f : 1.55f) + 0.20f * lead_mix;
                const float lead_gain = base_lead * (1.0f - 0.82f * speed_taper);
                const float inst_vel = fmaxf(
                    -max_velocity,
                    fminf(max_velocity, state->velocity_rad_s + lead_gain * bandwidth * error));
                state->velocity_filtered_rad_s += (sample_dt / (vel_tau + sample_dt)) *
                                                  (inst_vel - state->velocity_filtered_rad_s);
                state->angle_rad =
                    angle_wrap_signed(state->angle_rad + sample_dt * 2.0f * bandwidth * error);
                state->phase_error_power +=
                    (error * error - state->phase_error_power) * sample_dt / (0.02f + sample_dt);
                const float lock_pep =
                    (state->stage == 3u && fabsf(state->velocity_filtered_rad_s) > 30.0f) ? 0.09f
                                                                                          : 0.0324f;
                if (state->phase_error_power < lock_pep) {
                    if (state->stable_us < config->lock_us)
                        state->stable_us += state->demod_us;
                } else if (fabsf(error) > 0.5f) {
                    state->stable_us = 0u;
                } else {
                    state->stable_us = state->stable_us > state->demod_us * 4u
                                           ? state->stable_us - state->demod_us * 4u
                                           : 0u;
                }
            } else if (ramp >= 0.99f) {
                state->stable_us = 0u;
                state->signal_a = 0.0f;
                state->error_filtered = 0.0f;
                state->phase_error_power = 1.0f;
            }

            const float abs_err_filt = fabsf(state->error_filtered);
            const float vel_acc = fabsf(state->velocity_rad_s - state->velocity_filtered_rad_s);
            state->amp_boost_urgent = abs_err_filt > 0.06f || state->phase_error_power > 0.035f ||
                                      fabsf(error) > 0.18f || vel_acc > 25.0f;
            state->amp_sample_dt = sample_dt;
            state->amp_weight = weight;
            state->amp_abs_err_filt = abs_err_filt;
            state->amp_demod_edges = state->demod_edges;
            state->amp_qualified = qualified;
            state->amp_update_pending = true;

            state->sum_yd_num = 0.0f;
            state->sum_yq_num = 0.0f;
            state->sum_v2_den = 0.0f;
            state->demod_us = 0u;
            state->demod_edges = 0u;
        } else if (state->amp_update_pending && !state->defer_update) {
            state->amp_update_pending = false;
            float target_gain = 1.0f;
            const float sal_ratio = state->sal_ratio;
            const bool boost_urgent = state->amp_boost_urgent;
            const float abs_err_filt = state->amp_abs_err_filt;
            const float sample_dt = state->amp_sample_dt;
            const float weight = state->amp_weight;
            if (state->acquired && state->stage == 3u && state->amp_qualified) {
                const float min_gain = ultrasonic           ? 1.0f
                                       : sal_ratio >= 0.08f ? 0.15f
                                       : sal_ratio >= 0.05f ? 0.25f
                                                            : 0.35f;
                const float vel_abs = fabsf(state->velocity_filtered_rad_s);
                const float vel_ramp = vel_abs <= 15.0f    ? 0.0f
                                       : vel_abs >= 160.0f ? 1.0f
                                                           : (vel_abs - 15.0f) * (1.0f / 145.0f);
                const float vel_floor = min_gain + (0.75f - min_gain) * vel_ramp;
                const float full_sal_a = config->voltage_v * slot_dt * state->y_delta;
                const float full_car_a = config->voltage_v * slot_dt * state->y_d_track;
                const float n_edges = fmaxf(1.0f, (float)state->amp_demod_edges);
                const float demod_var =
                    state->noise_var * weight / (fmaxf(0.1f, 2.0f - weight) * n_edges);
                const float sigma_demod = sqrtf(fmaxf(0.0f, demod_var));
                const float target_sal_a =
                    ultrasonic ? fmaxf(config->signal_floor_a * 4.0f, sigma_demod * 7.0f)
                               : fmaxf(config->signal_floor_a * 3.0f, sigma_demod * 5.5f);
                const float target_car_a = fmaxf(config->signal_floor_a * 8.0f, 0.22f);
                float g_snr = vel_floor;
                if (full_sal_a > 1e-9f)
                    g_snr = fmaxf(g_snr, target_sal_a / full_sal_a);
                if (full_car_a > 1e-9f)
                    g_snr = fmaxf(g_snr, target_car_a / full_car_a);
                if (boost_urgent)
                    target_gain = 1.0f;
                else if (abs_err_filt > 0.05f || state->phase_error_power > 0.025f)
                    target_gain = fmaxf(g_snr, 0.70f);
                else
                    target_gain = fminf(1.0f, g_snr);
            }
            const float tau_amp =
                (target_gain > state->amp_gain) ? (boost_urgent ? 0.0018f : 0.04f) : 0.25f;
            state->amp_gain +=
                (target_gain - state->amp_gain) * (sample_dt / (tau_amp + sample_dt));
            state->amp_gain = fmaxf(0.15f, fminf(1.0f, state->amp_gain));
        }
    }

    const bool signal = state->signal_a >= config->signal_floor_a;
    if (!state->stage && state->probe_done && state->stable_us >= config->lock_us) {
        state->stage = 1u;
        state->stage_us = 0u;
    }
    if (state->stage == 1u || state->stage == 2u) {
        uint32_t sample_dur_us = (uint32_t)(16u * (uint32_t)m * elapsed_us);
        if (sample_dur_us < 2500u)
            sample_dur_us = 2500u;
        const uint32_t stage_end_us = (state->stage == 1u ? 2000u : 2500u) + sample_dur_us;
        if (state->stage_us >= stage_end_us) {
            ++state->stage;
            state->stage_us = 0u;
            if (state->stage == 3u) {
                const float positive =
                    state->positive_samples ? state->positive_sum / state->positive_samples : 0.0f;
                const float negative =
                    state->negative_samples ? state->negative_sum / state->negative_samples : 0.0f;
                const float contrast =
                    fabsf(positive - negative) / fmaxf(positive + negative, 1e-9f);
                if (contrast < config->polarity_contrast || state->positive_samples < 3u ||
                    state->negative_samples < 3u) {
                    state->error = 2u;
                } else if (positive < negative) {
                    state->angle_rad = angle_wrap_signed(state->angle_rad + MATH_PI);
                    state->bias_a = -state->bias_a;
                }
                state->stable_us = 0u;
            }
        }
    }
    const bool locked =
        state->stage == 3u && state->probe_done && signal && state->stable_us >= config->lock_us;
    if (locked)
        state->acquired = true;
    if (!state->acquired && state->elapsed_us > config->timeout_us)
        state->error = 1u;
    if (signal && state->phase_error_power < 0.16f)
        state->lost_us = 0u;
    else if (state->acquired) {
        state->lost_us += elapsed_us;
        if (state->lost_us > 50000u)
            state->error = 3u;
    }
    const float bias = state->stage == 1u   ? config->polarity_current_a
                       : state->stage == 2u ? -config->polarity_current_a
                                            : 0.0f;
    const float bias_step = config->polarity_current_a * dt * 2000.0f;
    state->bias_a += fmaxf(-bias_step, fminf(bias_step, bias - state->bias_a));

    const uint8_t axis = (!state->probe_done && state->probe_phase == 1u) ? 1u : 0u;
    const float emit_v = state->error ? 0.0f : (config->voltage_v * ramp * state->amp_gain);
    float alpha_v = 0.0f, beta_v = 0.0f;
    if ((ultrasonic && state->probe_done && state->stage == 3u && !state->seg_slots) ||
        state->cont_sign != 0)
        hfi_emit_continuous(state, emit_v, dt, inv_dt, &alpha_v, &beta_v);
    else
        hfi_emit_segment(config, state, emit_v, axis, dt, m, &alpha_v, &beta_v);

    output->angle_rad = state->angle_rad;
    output->velocity_rad_s = state->velocity_filtered_rad_s;
    output->alpha_v = alpha_v;
    output->beta_v = beta_v;
    output->fundamental_alpha_a = fund_alpha;
    output->fundamental_beta_a = fund_beta;
    output->bias_a = state->bias_a;
    output->signal_a = state->signal_a;
    output->stage = state->stage;
    output->error = state->error;
    output->valid = state->acquired && !state->error;
    output->axis_valid =
        state->probe_done && state->signal_a >= config->signal_floor_a * 0.7f && !state->error;
    return !state->error;
}

FAST_FUNC void hfi_observer_fadeout(const HfiObserverConfig *config,
                                    HfiObserverState *state,
                                    float angle_rad,
                                    float velocity_rad_s,
                                    float alpha_a,
                                    float beta_a,
                                    float injection_gain,
                                    uint32_t elapsed_us,
                                    HfiObserverOutput *output) {
    if (!output)
        return;
    if (!config || !state || !elapsed_us || elapsed_us > 1000000u) {
        *output = (HfiObserverOutput){0};
        return;
    }
    const float dt = elapsed_us * 1e-6f;
    hfi_refresh_timing_cache(config, state, elapsed_us, dt);
    const float inv_dt = state->cached_inv_dt;
    const uint16_t m = state->cached_half_samples;
    const bool ultrasonic = (m == 1u) && (config->frequency_hz >= 15900.0f);
    hfi_record_history(state, alpha_a, beta_a);
    float fund_alpha = alpha_a, fund_beta = beta_a;
    hfi_observer_subtract_carrier(state, m, 1u, alpha_a, beta_a, &fund_alpha, &fund_beta);
    state->angle_rad = angle_rad;
    state->velocity_rad_s = velocity_rad_s;
    state->velocity_filtered_rad_s = velocity_rad_s;
    const float gain = fmaxf(0.0f, fminf(1.0f, injection_gain));
    const float amp = state->amp_gain > 0.0f ? state->amp_gain : 1.0f;
    const float emit_v = gain > 1e-3f ? (config->voltage_v * amp * gain) : 0.0f;
    float alpha_v = 0.0f, beta_v = 0.0f;
    if (state->cont_sign != 0 || (ultrasonic && !state->seg_slots))
        hfi_emit_continuous(state, emit_v, dt, inv_dt, &alpha_v, &beta_v);
    else
        hfi_emit_segment(config, state, emit_v, 0u, dt, m, &alpha_v, &beta_v);
    output->angle_rad = angle_rad;
    output->velocity_rad_s = velocity_rad_s;
    output->alpha_v = alpha_v;
    output->beta_v = beta_v;
    output->bias_a = 0.0f;
    output->signal_a = 0.0f;
    output->fundamental_alpha_a = fund_alpha;
    output->fundamental_beta_a = fund_beta;
    output->valid = true;
    output->axis_valid = true;
    output->stage = 3u;
    output->error = 0u;
}
