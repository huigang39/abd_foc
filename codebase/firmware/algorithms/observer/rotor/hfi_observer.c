#include "hfi_observer.h"
#include "observer_math.h"
#include <string.h>

static const float tau = 6.283185307179586f;

enum {
    HFI_HISTORY_MASK = HFI_HISTORY_SIZE - 1u,
    HFI_INJ_HISTORY_MASK = HFI_INJ_HISTORY_SIZE - 1u,
    HFI_REC_VALID = 1u,
    HFI_REC_SLOT_END = 2u,
    HFI_REC_SEG_END = 4u
};

static uint32_t hfi_prng_next(HfiObserverState *state) {
    uint32_t x = state->prng ? state->prng : 0x2468ace1u;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    state->prng = x;
    return x;
}

static uint16_t hfi_half_samples(const HfiObserverConfig *config, float dt) {
    const float raw = 0.5f / (config->frequency_hz * dt);
    uint32_t m = raw > 1.0f ? (uint32_t)(raw + 0.5f) : 1u;
    if (m < 1u)
        m = 1u;
    if (m > 50u)
        m = 50u;
    return (uint16_t)m;
}

static void hfi_reset_probe(HfiObserverState *state) {
    memset(state->probe_dd_num, 0, sizeof(state->probe_dd_num));
    memset(state->probe_qd_num, 0, sizeof(state->probe_qd_num));
    memset(state->probe_den, 0, sizeof(state->probe_den));
    state->probe_y_dd = 0.0f;
    state->probe_y_qd = 0.0f;
    state->probe_qq_num = 0.0f;
    state->probe_dq_num = 0.0f;
    state->probe_q_den = 0.0f;
    state->probe_us = 0u;
    state->probe_phase = 0u;
}

static void hfi_begin_segment(const HfiObserverConfig *config,
                              HfiObserverState *state,
                              float voltage_v,
                              uint8_t axis,
                              float dt) {
    const uint16_t m = hfi_half_samples(config, dt);
    const uint32_t r = hfi_prng_next(state);
    const bool wide_spread =
        (m == 1u) && state->probe_done && state->stage != 1u && state->stage != 2u;
    const float spd_abs = fmaxf(fabsf(state->speed_filtered_rad_s), fabsf(state->speed_rad_s));
    const bool calm = fabsf(state->error_filtered) < 0.05f;
    const uint16_t k = wide_spread
                           ? ((calm && spd_abs < 40.0f && state->phase_error_power < 0.012f)
                                  ? (uint16_t)(8u + ((r >> 1) & 7u))
                                  : ((calm && spd_abs < 160.0f && state->phase_error_power < 0.025f)
                                         ? (uint16_t)(5u + ((r >> 1) & 7u))
                                         : (uint16_t)(2u + ((r >> 1) & 1u))))
                           : (uint16_t)(1u + ((r >> 1) & 1u));
    const uint16_t slots = (uint16_t)(2u * k + 1u);
    const float mid_dt = 0.5f * (float)((uint32_t)slots * (uint32_t)m) * dt;
    const float axis_offset = axis ? tau * 0.25f : 0.0f;
    const float inj_angle =
        observer_angle_difference(state->angle_rad + state->speed_rad_s * mid_dt + axis_offset);
    observer_sincos(inj_angle, &state->seg_sin, &state->seg_cos);
    state->seg_voltage_v = voltage_v;
    state->seg_sign = (r & 1u) ? 1 : -1;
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

static float hfi_slot_multiplier(uint16_t slot, uint16_t slots, int8_t sign) {
    const float s = (float)sign;
    if (slot == 0u || slot + 1u >= slots)
        return 0.5f * s;
    return (slot & 1u) ? -s : s;
}

static void hfi_record_emission(HfiObserverState *state,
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

static void hfi_emit_segment(const HfiObserverConfig *config,
                             HfiObserverState *state,
                             float voltage_v,
                             uint8_t axis,
                             float dt,
                             float *alpha_v,
                             float *beta_v) {
    if (!state->seg_slots) {
        if (voltage_v <= 1e-6f) {
            hfi_record_emission(state, 0.0f, 1.0f, 0.0f, 0.0f, 0u, axis, 0u);
            *alpha_v = 0.0f;
            *beta_v = 0.0f;
            return;
        }
        hfi_begin_segment(config, state, voltage_v, axis, dt);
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

static void hfi_subtract_carrier(const HfiObserverState *state,
                                 uint16_t m,
                                 float alpha_a,
                                 float beta_a,
                                 float *fund_alpha,
                                 float *fund_beta) {
    *fund_alpha = alpha_a;
    *fund_beta = beta_a;
    const uint8_t d = state->delay_samples;
    if (!d || state->inj_count < d || !state->probe_done || state->y_d_track <= 0.0f) {
        if (state->hist_count > m) {
            const uint16_t im = (uint16_t)((state->hist_head - 1u - m) & HFI_HISTORY_MASK);
            *fund_alpha = 0.5f * (alpha_a + state->hist_alpha[im]);
            *fund_beta = 0.5f * (beta_a + state->hist_beta[im]);
        }
        return;
    }
    const HfiInjectionRecord *rec =
        &state->inj_hist[(uint16_t)((state->inj_head - d) & HFI_INJ_HISTORY_MASK)];
    if (!(rec->flags & HFI_REC_VALID) || rec->psi_d == 0.0f)
        return;
    const float yd = rec->axis == 0u ? state->y_d_track : state->y_sigma;
    const float yq = rec->axis == 0u ? state->demod_yq : 0.0f;
    *fund_alpha = alpha_a - rec->psi_d * (yd * rec->cos_a - yq * rec->sin_a);
    *fund_beta = beta_a - rec->psi_d * (yd * rec->sin_a + yq * rec->cos_a);
}

bool hfi_observer_validate(const HfiObserverConfig *config, float period_s) {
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

bool hfi_observer_step(const HfiObserverConfig *config,
                       HfiObserverState *state,
                       float alpha_a,
                       float beta_a,
                       uint32_t elapsed_us,
                       HfiObserverOutput *output) {
    if (!state || !output)
        return false;
    *output = (HfiObserverOutput){0};
    const float dt = elapsed_us * 1e-6f;
    if (!config || !elapsed_us || elapsed_us > 1000000u || config->frequency_hz * dt > 0.5001f ||
        !isfinite(alpha_a) || !isfinite(beta_a))
        return false;
    if (!state->configuration_valid || memcmp(config, &state->configuration, sizeof(*config))) {
        if (!hfi_observer_validate(config, dt))
            return false;
        state->configuration = *config;
        state->configuration_valid = true;
    }
    if (state->error) {
        output->error = state->error;
        return false;
    }
    if (state->amp_gain <= 0.0f)
        state->amp_gain = 1.0f;
    if (state->elapsed_us < 30000000u)
        state->elapsed_us += elapsed_us;
    if (state->stage_us < 30000000u)
        state->stage_us += elapsed_us;

    const uint16_t m = hfi_half_samples(config, dt);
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
    state->hist_alpha[cur_hist] = alpha_a;
    state->hist_beta[cur_hist] = beta_a;
    state->hist_head = (uint16_t)((cur_hist + 1u) & HFI_HISTORY_MASK);
    if (state->hist_count < HFI_HISTORY_SIZE)
        ++state->hist_count;

    float fund_alpha = alpha_a, fund_beta = beta_a;
    hfi_subtract_carrier(state, m, alpha_a, beta_a, &fund_alpha, &fund_beta);

    state->angle_rad = observer_angle_difference(state->angle_rad + state->speed_rad_s * dt);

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
                                        observer_angle_difference(state->angle_rad + theta_err);
                                    state->initialized = true;
                                } else if (fabsf(theta_err) < tau * 0.2f) {
                                    state->angle_rad =
                                        observer_angle_difference(state->angle_rad + theta_err);
                                }
                                state->y_sigma = y_sigma;
                                state->y_delta = y_delta;
                                state->y_d_track = y_sigma + sign * y_delta;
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
    } else if (ramp < 0.99f) {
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
            if ((rec->flags & HFI_REC_SLOT_END) && (prev->flags & HFI_REC_VALID) &&
                rec->seg_id == prev->seg_id && rec->axis == 0u) {
                const float dv = rec->v_d - prev->v_d;
                if (fabsf(dv) > 1e-4f) {
                    const float d2_id = d2_alpha * rec->cos_a + d2_beta * rec->sin_a;
                    const float d2_iq = -d2_alpha * rec->sin_a + d2_beta * rec->cos_a;
                    state->sum_yd_num += dv * d2_id;
                    state->sum_yq_num += dv * d2_iq;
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
        const bool update = (seg_finished && state->demod_edges > 0u && state->demod_us >= 200u) ||
                            (state->demod_edges >= 4u &&
                             state->demod_us >= (max_demod_us > 400u ? max_demod_us : 400u)) ||
                            state->demod_us >= (max_demod_us > 1000u ? max_demod_us : 1000u);
        if (update) {
            const float sample_dt = state->demod_us * 1e-6f;
            const float cutoff =
                fminf(config->frequency_hz * 0.1f, fmaxf(100.0f, config->bandwidth_hz * 4.0f));
            const float k = tau * cutoff * sample_dt;
            const float weight = k / (1.0f + k);
            if (state->sum_v2_den > 0.0f) {
                float yd_meas = state->sum_yd_num / state->sum_v2_den;
                float yq_meas = state->sum_yq_num / state->sum_v2_den;
                const float yd_eff = fmaxf(state->y_delta, state->y_sigma * 0.025f);
                const float yd_cap = state->y_sigma > 0.0f ? state->y_sigma * 3.0f : 1e9f;
                const float yq_cap = yd_eff > 0.0f ? yd_eff * 1.25f : 1e9f;
                yd_meas = fmaxf(0.0f, fminf(yd_cap, yd_meas));
                yq_meas = fmaxf(-yq_cap, fminf(yq_cap, yq_meas));
                state->y_d_track += weight * (yd_meas - state->y_d_track);
                state->demod_yq += weight * (yq_meas - state->demod_yq);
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
            const float sal_ratio =
                state->y_sigma > 0.0f ? (state->y_delta / state->y_sigma) : 0.0f;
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
                state->speed_rad_s = 0.0f;
                state->speed_filtered_rad_s = 0.0f;
                state->error_filtered = 0.0f;
                state->signal_a = qualified ? sal_a : 0.0f;
            } else if (qualified) {
                state->signal_a = sal_a;
                const float yd_eff = fmaxf(state->y_delta, state->y_sigma * 0.025f);
                const float s2 = fmaxf(-0.95f, fminf(0.95f, sign * state->demod_yq / yd_eff));
                error = 0.5f * asinf(s2);
                state->error_filtered +=
                    (sample_dt / (0.006f + sample_dt)) * (error - state->error_filtered);
                const float err_mag = fmaxf(fabsf(state->error_filtered), fabsf(error) * 0.5f);
                const float bw_scale =
                    err_mag <= 0.06f ? 1.0f : fminf(2.4f, 1.0f + (err_mag - 0.06f) * 10.0f);
                const float bandwidth = tau * config->bandwidth_hz * bw_scale;
                const float max_speed = fminf(1500.0f, config->frequency_hz * tau * 0.1f);
                state->speed_rad_s += bandwidth * bandwidth * sample_dt * error;
                state->speed_rad_s = fmaxf(-max_speed, fminf(max_speed, state->speed_rad_s));
                state->speed_filtered_rad_s += (sample_dt / (0.008f + sample_dt)) *
                                               (state->speed_rad_s - state->speed_filtered_rad_s);
                state->angle_rad = observer_angle_difference(
                    state->angle_rad + sample_dt * 1.41421356f * bandwidth * error);
                state->phase_error_power +=
                    (error * error - state->phase_error_power) * sample_dt / (0.02f + sample_dt);
                const float lock_pep =
                    (state->stage == 3u && fabsf(state->speed_filtered_rad_s) > 30.0f) ? 0.09f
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

            float target_gain = 1.0f;
            const float abs_err_filt = fabsf(state->error_filtered);
            const bool boost_urgent =
                abs_err_filt > 0.08f || state->phase_error_power > 0.045f || fabsf(error) > 0.25f;
            if (state->acquired && state->stage == 3u && qualified) {
                const float min_gain = sal_ratio >= 0.06f ? 0.25f : 0.35f;
                const float spd_abs = fabsf(state->speed_filtered_rad_s);
                const float spd_ramp = spd_abs <= 10.0f    ? 0.0f
                                       : spd_abs >= 150.0f ? 1.0f
                                                           : (spd_abs - 10.0f) * (1.0f / 140.0f);
                const float spd_floor = min_gain + (0.65f - min_gain) * spd_ramp;
                const float full_sal_a = config->voltage_v * slot_dt * state->y_delta;
                const float full_car_a = config->voltage_v * slot_dt * state->y_d_track;
                const float n_edges = fmaxf(1.0f, (float)state->demod_edges);
                const float demod_var =
                    state->noise_var * weight / (fmaxf(0.1f, 2.0f - weight) * n_edges);
                const float sigma_demod = sqrtf(fmaxf(0.0f, demod_var));
                const float target_sal_a = fmaxf(config->signal_floor_a * 3.0f, sigma_demod * 3.0f);
                const float target_car_a = config->signal_floor_a * 8.0f;
                float g_snr = spd_floor;
                if (full_sal_a > 1e-9f)
                    g_snr = fmaxf(g_snr, target_sal_a / full_sal_a);
                if (full_car_a > 1e-9f)
                    g_snr = fmaxf(g_snr, target_car_a / full_car_a);
                if (boost_urgent)
                    target_gain = 1.0f;
                else if (abs_err_filt > 0.06f || state->phase_error_power > 0.025f)
                    target_gain = fmaxf(g_snr, 0.70f);
                else
                    target_gain = fminf(1.0f, g_snr);
            }
            const float tau_amp =
                (target_gain > state->amp_gain) ? (boost_urgent ? 0.004f : 0.05f) : 0.25f;
            state->amp_gain +=
                (target_gain - state->amp_gain) * (sample_dt / (tau_amp + sample_dt));
            state->amp_gain = fmaxf(0.25f, fminf(1.0f, state->amp_gain));

            state->sum_yd_num = 0.0f;
            state->sum_yq_num = 0.0f;
            state->sum_v2_den = 0.0f;
            state->demod_us = 0u;
            state->demod_edges = 0u;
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
                    state->angle_rad = observer_angle_difference(state->angle_rad + tau * 0.5f);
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
    hfi_emit_segment(config, state, emit_v, axis, dt, &alpha_v, &beta_v);

    *output = (HfiObserverOutput){.angle_rad = state->angle_rad,
                                  .speed_rad_s = state->speed_filtered_rad_s,
                                  .alpha_v = alpha_v,
                                  .beta_v = beta_v,
                                  .fundamental_alpha_a = fund_alpha,
                                  .fundamental_beta_a = fund_beta,
                                  .bias_a = state->bias_a,
                                  .signal_a = state->signal_a,
                                  .stage = state->stage,
                                  .error = state->error,
                                  .valid = state->acquired && !state->error};
    return !state->error;
}

void hfi_observer_fadeout(const HfiObserverConfig *config,
                          HfiObserverState *state,
                          float angle_rad,
                          float speed_rad_s,
                          float alpha_a,
                          float beta_a,
                          float injection_gain,
                          uint32_t elapsed_us,
                          HfiObserverOutput *output) {
    if (!output)
        return;
    *output = (HfiObserverOutput){0};
    if (!config || !state || !elapsed_us || elapsed_us > 1000000u)
        return;
    const float dt = elapsed_us * 1e-6f;
    const uint16_t m = hfi_half_samples(config, dt);
    float fund_alpha = alpha_a, fund_beta = beta_a;
    hfi_subtract_carrier(state, m, alpha_a, beta_a, &fund_alpha, &fund_beta);
    state->angle_rad = angle_rad;
    state->speed_rad_s = speed_rad_s;
    state->speed_filtered_rad_s = speed_rad_s;
    const float gain = fmaxf(0.0f, fminf(1.0f, injection_gain));
    const float amp = state->amp_gain > 0.0f ? state->amp_gain : 1.0f;
    const float emit_v = gain > 1e-3f ? (config->voltage_v * amp * gain) : 0.0f;
    float alpha_v = 0.0f, beta_v = 0.0f;
    hfi_emit_segment(config, state, emit_v, 0u, dt, &alpha_v, &beta_v);
    *output = (HfiObserverOutput){.angle_rad = angle_rad,
                                  .speed_rad_s = speed_rad_s,
                                  .alpha_v = alpha_v,
                                  .beta_v = beta_v,
                                  .fundamental_alpha_a = fund_alpha,
                                  .fundamental_beta_a = fund_beta,
                                  .valid = true,
                                  .stage = 3u};
}
