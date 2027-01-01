#include "detection_limits.h"
#include "sensorless_drive.h"
#include "observer_math.h"
#include <string.h>

COLD_FUNC bool sensorless_drive_validate(const SensorlessConfig *config, float dt_s) {
    return config && config->source >= 1 && config->source <= 2 && config->startup <= 1 &&
           isfinite(config->current_a) && config->current_a > 0 && isfinite(config->switch_rad_s) &&
           config->switch_rad_s >= 10 && isfinite(config->acceleration_rad_s2) &&
           config->acceleration_rad_s2 > 0 && isfinite(config->blend_s) &&
           config->blend_s >= 0.1f && config->blend_s <= 5 && config->lock_us >= 50000 &&
           config->timeout_us >= 1000000 && config->timeout_us <= 30000000 &&
           (!config->startup || hfi_observer_validate(&config->hfi, dt_s));
}

static inline bool sensorless_config_equal(const SensorlessConfig *a, const SensorlessConfig *b) {
    return a->source == b->source && a->startup == b->startup && a->current_a == b->current_a &&
           a->switch_rad_s == b->switch_rad_s && a->acceleration_rad_s2 == b->acceleration_rad_s2 &&
           a->blend_s == b->blend_s && a->lock_us == b->lock_us && a->timeout_us == b->timeout_us &&
           (!a->startup || hfi_observer_config_equal(&a->hfi, &b->hfi));
}

FAST_FUNC bool
sensorless_drive_prepare(const SensorlessConfig *config, SensorlessState *state, float dt_s) {
    if (!config || !state)
        return false;
    if (!state->configuration_valid || (config != &state->configuration &&
                                        !sensorless_config_equal(config, &state->configuration))) {
        if (!sensorless_drive_validate(config, dt_s))
            return false;
        state->configuration = *config;
        state->configuration_valid = true;
        if (config->startup) {
            state->hfi.configuration = config->hfi;
            state->hfi.configuration_valid = true;
        }
    }
    return true;
}

FAST_FUNC static void sensorless_rearm_hfi(const SensorlessConfig *config,
                                           SensorlessState *state,
                                           RotorObserverFeedback observed,
                                           bool observed_valid) {
    const bool had_probe = state->hfi.probe_done && state->hfi.delay_samples > 0u &&
                           state->hfi.y_sigma > 0.0f && state->hfi.y_delta > 0.0f;
    if (state->hfi_active && state->hfi_fading_out && had_probe && !state->hfi.error) {
        if (state->blend >= 1.0f && observed_valid) {
            state->hfi.angle_rad = observed.angle_rad;
            state->hfi.velocity_rad_s = observed.velocity_rad_s;
            state->hfi.velocity_filtered_rad_s = observed.velocity_rad_s;
        }
        state->hfi.initialized = true;
        state->hfi.stage = 3u;
        state->hfi.amp_gain = fmaxf(state->hfi.amp_gain, 0.70f);
        if (state->hfi.elapsed_us < 10000u)
            state->hfi.elapsed_us = 10000u;
        state->hfi.lost_us = 0u;
        state->hfi.demod_us = 0u;
        state->hfi.demod_edges = 0u;
        state->hfi.sum_yd_num = 0.0f;
        state->hfi.sum_yq_num = 0.0f;
        state->hfi.sum_v2_den = 0.0f;
        state->hfi_fading_out = false;
        state->hfi_fade = 1.0f;
        state->hfi_drain_us = 0u;
        return;
    }
    const uint8_t prev_delay = state->hfi.delay_samples;
    const float prev_y_sigma = state->hfi.y_sigma;
    const float prev_y_delta = state->hfi.y_delta;
    const float prev_y_d = state->hfi.y_d_track;
    const bool prev_acquired = state->hfi.acquired;
    if (state->hfi.elapsed_us || state->hfi_fading_out) {
        hfi_observer_reset(&state->hfi);
        state->hfi.configuration = config->hfi;
        state->hfi.configuration_valid = true;
    }
    if (state->blend >= 1.0f) {
        state->hfi.angle_rad = observed_valid ? observed.angle_rad : state->low_angle_rad;
        state->hfi.velocity_rad_s =
            observed_valid ? observed.velocity_rad_s : state->low_velocity_rad_s;
        state->hfi.velocity_filtered_rad_s = state->hfi.velocity_rad_s;
        state->hfi.initialized = true;
        state->hfi.stage = 3u;
        state->hfi.amp_gain = (had_probe && observed_valid) ? 0.30f : 1.0f;
        if (had_probe) {
            state->hfi.delay_samples = prev_delay;
            state->hfi.y_sigma = prev_y_sigma;
            state->hfi.y_delta = prev_y_delta;
            state->hfi.y_d_track = prev_y_d > 0.0f ? prev_y_d : prev_y_sigma;
            state->hfi.y_d_dc = state->hfi.y_d_track;
            state->hfi.inv_y_sigma = 1.0f / prev_y_sigma;
            state->hfi.sal_ratio = prev_y_delta * state->hfi.inv_y_sigma;
            state->hfi.inv_yd_eff = 1.0f / fmaxf(prev_y_delta, prev_y_sigma * 0.025f);
            state->hfi.signal_a =
                config->hfi.voltage_v * (0.5f / config->hfi.frequency_hz) * prev_y_delta;
            state->hfi.probe_done = true;
            state->hfi.probe_phase = 2u;
            state->hfi.elapsed_us = observed_valid ? 0u : 3500u;
            state->hfi.acquired = prev_acquired && observed_valid;
            state->hfi.stable_us = config->hfi.lock_us > 8000u ? config->hfi.lock_us - 8000u : 0u;
        }
    }
    state->hfi_active = true;
    state->hfi_fading_out = false;
    state->hfi_fade = 1.0f;
    state->hfi_drain_us = 0u;
}

FAST_FUNC bool sensorless_drive_step(const SensorlessConfig *config,
                                     SensorlessState *state,
                                     RotorObserverFeedback observed,
                                     float alpha_a,
                                     float beta_a,
                                     float target_rad_s,
                                     float iq_a,
                                     uint32_t elapsed_us) {
    if (!state)
        return false;
    SensorlessOutput *out = &state->output;
    const float dt = elapsed_us * 1e-6f;
    if (!elapsed_us || elapsed_us > 1000000u || !isfinite(target_rad_s) || !isfinite(iq_a)) {
        out->error = 2;
        return false;
    }
    if (!sensorless_drive_prepare(config, state, dt)) {
        out->error = 4;
        return false;
    }
    if (out->error)
        return false;
    if (state->elapsed_us < 30000000u)
        state->elapsed_us += elapsed_us;
    out->alpha_v = out->beta_v = 0;

    const float sw = config->switch_rad_s;
    const bool observed_valid =
        observed.valid && isfinite(observed.angle_rad) && isfinite(observed.velocity_rad_s);
    const float signed_velocity =
        observed_valid ? observed.velocity_rad_s : state->output.velocity_rad_s;
    const float actual_velocity = fabsf(signed_velocity);
    const bool opposing_target = target_rad_s * signed_velocity < -sw * 5.0f;
    const bool reversing = opposing_target && actual_velocity <= sw * 1.15f;
    const bool braking_dropout =
        !observed_valid && (opposing_target || fabsf(target_rad_s) <= sw * 0.85f) &&
        (!isfinite(observed.velocity_rad_s) || fabsf(observed.velocity_rad_s) <= sw * 1.25f);

    if (config->startup) {
        if (state->blend >= 1.0f) {
            if (reversing || braking_dropout ||
                (!observed_valid &&
                 (actual_velocity <= sw * 1.45f || fabsf(target_rad_s) <= sw * 1.25f)) ||
                actual_velocity <= sw * 0.85f) {
                state->high_requested = false;
            } else if (fabsf(target_rad_s) >= sw * 1.15f || actual_velocity >= sw * 1.15f) {
                state->high_requested = true;
            }
        } else {
            if ((fabsf(target_rad_s) >= sw * 1.15f ||
                 (observed_valid && fabsf(observed.velocity_rad_s) >= sw * 1.35f &&
                  (state->blend <= 0.0f || fabsf(target_rad_s) >= sw * 1.05f))) &&
                !reversing && !braking_dropout) {
                state->high_requested = true;
            } else if (reversing || braking_dropout ||
                       (fabsf(target_rad_s) <= sw * 0.80f &&
                        (!observed_valid || fabsf(observed.velocity_rad_s) < sw * 1.05f)) ||
                       (state->blend > 0.0f && actual_velocity <= sw * 0.80f)) {
                state->high_requested = false;
            }
        }
    } else {
        if (state->blend >= 1.0f) {
            if (state->high_requested) {
                if (reversing || braking_dropout || actual_velocity <= sw * 0.80f) {
                    state->high_requested = false;
                }
            } else if (!state->handoff_offset_valid && !braking_dropout &&
                       fabsf(target_rad_s) >= sw * 1.15f) {
                state->high_requested = true;
            } else if (observed_valid && actual_velocity >= sw * 1.10f &&
                       fabsf(target_rad_s) >= sw * 1.10f && !opposing_target) {
                state->high_requested = true;
            }
        } else if (state->blend > 0.0f) {
            if (reversing || braking_dropout ||
                (actual_velocity <= sw * 0.78f && fabsf(target_rad_s) <= sw * 0.90f)) {
                state->high_requested = false;
            } else if (fabsf(target_rad_s) >= sw * 1.15f && !opposing_target &&
                       actual_velocity >= sw * 0.85f) {
                state->high_requested = true;
            }
        } else {
            if (fabsf(target_rad_s) >= sw * 1.15f) {
                state->high_requested = true;
            } else if (fabsf(target_rad_s) <= sw * 0.75f) {
                state->high_requested = false;
            }
        }
    }

    const bool prewarm_enter =
        (!observed_valid && actual_velocity <= sw * 1.45f) || actual_velocity <= sw * 1.05f ||
        (actual_velocity <= sw * 1.20f && fabsf(target_rad_s) <= sw * 1.15f) ||
        (actual_velocity <= sw * 2.0f && opposing_target) ||
        (actual_velocity <= sw * 1.35f && fabsf(target_rad_s) < actual_velocity * 0.65f);
    const bool prewarm_hold = state->hfi_active && !state->hfi_fading_out &&
                              (!observed_valid || actual_velocity < sw * 1.22f ||
                               fabsf(target_rad_s) < sw * 1.18f || opposing_target);
    const bool hfi_prewarm = config->startup && state->blend >= 1.0f && state->high_requested &&
                             (prewarm_enter || prewarm_hold);

    float low_angle = state->low_angle_rad;
    float low_velocity = state->low_velocity_rad_s;
    float low_id = 0.0f;
    float low_iq = 0.0f;
    bool low_valid = false;

    if (config->startup) {
        if (state->blend >= 1.0f && state->high_requested && !hfi_prewarm) {
            if (observed_valid) {
                state->low_angle_rad = observed.angle_rad;
                state->low_velocity_rad_s = observed.velocity_rad_s;
            } else {
                state->low_angle_rad =
                    angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
            }
            if (state->hfi_active) {
                state->hfi_fading_out = true;
                state->hfi_fade = fmaxf(0.0f, state->hfi_fade - dt * (1.0f / 0.04f));
                hfi_observer_fadeout(&state->hfi.configuration,
                                     &state->hfi,
                                     state->low_angle_rad,
                                     state->low_velocity_rad_s,
                                     alpha_a,
                                     beta_a,
                                     state->hfi_fade,
                                     elapsed_us,
                                     &out->hfi);
                out->alpha_v = out->hfi.alpha_v;
                out->beta_v = out->hfi.beta_v;
                if (state->hfi_fade <= 0.0f) {
                    state->hfi_drain_us += elapsed_us;
                    if (state->hfi_drain_us >= 250u && !state->hfi.seg_slots &&
                        !state->hfi.cont_sign) {
                        state->hfi_active = false;
                        state->hfi_fading_out = false;
                        out->alpha_v = out->beta_v = 0.0f;
                    }
                }
            }
            low_angle = state->low_angle_rad;
            low_velocity = state->low_velocity_rad_s;
            low_valid = observed_valid;
            low_iq = iq_a;
        } else {
            if (!state->hfi_active || state->hfi_fading_out) {
                sensorless_rearm_hfi(config, state, observed, observed_valid);
            }
            if (state->blend >= 1.0f && observed_valid) {
                const bool obs_high_trust = fabsf(observed.velocity_rad_s) >= sw * 0.90f;
                const bool need_sync =
                    !state->hfi.probe_done ||
                    (state->hfi.stage == 3u &&
                     ((!state->hfi.acquired && state->hfi.elapsed_us < 1500u) ||
                      (obs_high_trust && fabsf(angle_wrap_signed(observed.angle_rad -
                                                                 state->hfi.angle_rad)) > 0.65f)));
                if (need_sync) {
                    state->hfi.angle_rad = observed.angle_rad;
                    state->hfi.velocity_rad_s = observed.velocity_rad_s;
                    state->hfi.velocity_filtered_rad_s = observed.velocity_rad_s;
                    state->hfi.demod_yq = 0.0f;
                    state->hfi.error_filtered = 0.0f;
                }
            }
            if (!hfi_observer_step(&state->hfi.configuration,
                                   &state->hfi,
                                   alpha_a,
                                   beta_a,
                                   elapsed_us,
                                   &out->hfi)) {
                out->error = 10u + out->hfi.error;
                return false;
            }
            low_angle = out->hfi.angle_rad;
            low_velocity = out->hfi.valid ? out->hfi.velocity_rad_s : 0.0f;
            low_id = out->hfi.bias_a;
            low_iq = out->hfi.valid ? iq_a : 0.0f;
            low_valid = out->hfi.valid;
            out->alpha_v = out->hfi.alpha_v;
            out->beta_v = out->hfi.beta_v;
        }
    } else {
        if (state->blend >= 1.0f && state->high_requested) {
            if (observed_valid) {
                state->low_angle_rad = observed.angle_rad;
                state->low_velocity_rad_s = observed.velocity_rad_s;
            } else {
                state->low_angle_rad =
                    angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
            }
            state->handoff_offset_valid = false;
            low_angle = state->low_angle_rad;
            low_velocity = state->low_velocity_rad_s;
            low_id = config->current_a;
            low_iq = iq_a;
            low_valid = observed_valid;
        } else if (state->blend > 0.0f) {
            if (state->low_id_a < config->current_a * 0.5f)
                state->low_id_a = config->current_a;
            if (!state->handoff_offset_valid && observed_valid) {
                if (state->blend >= 1.0f) {
                    const float ratio =
                        fmaxf(-0.75f, fminf(0.75f, iq_a / fmaxf(config->current_a, 0.1f)));
                    state->handoff_offset_rad = observer_asin(ratio);
                } else {
                    state->handoff_offset_rad =
                        angle_wrap_signed(state->low_angle_rad - observed.angle_rad);
                }
                state->handoff_offset_valid = true;
            }
            if (observed_valid) {
                if (!state->high_requested) {
                    const float ratio =
                        fmaxf(-0.75f, fminf(0.75f, iq_a / fmaxf(state->low_id_a, 0.1f)));
                    const float desired_offset = observer_asin(ratio);
                    const float w = dt / (0.008f + dt);
                    state->handoff_offset_rad +=
                        w * angle_wrap_signed(desired_offset - state->handoff_offset_rad);
                }
                state->low_angle_rad =
                    angle_wrap_signed(observed.angle_rad + state->handoff_offset_rad);
                state->low_velocity_rad_s = observed.velocity_rad_s;
            } else {
                state->low_angle_rad =
                    angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
            }
            const float id_step = config->current_a * dt * (1.0f / 0.06f);
            state->low_id_a += fmaxf(-id_step, fminf(id_step, config->current_a - state->low_id_a));
            low_angle = state->low_angle_rad;
            low_velocity = state->low_velocity_rad_s;
            low_id = state->low_id_a;
            low_valid = true;
        } else {
            state->handoff_offset_valid = false;
            const bool idle_standstill = fabsf(target_rad_s) < 1e-3f &&
                                         fabsf(state->low_velocity_rad_s) < 1.0f &&
                                         !state->high_requested;
            const float idle_id = fminf(config->current_a, fmaxf(0.25f, config->current_a * 0.25f));
            const float target_id = idle_standstill ? idle_id : config->current_a;
            const float id_rate = target_id > state->low_id_a
                                      ? (config->current_a * (1.0f / 0.08f))
                                      : (config->current_a * (1.0f / 0.20f));
            const float id_step = id_rate * dt;
            state->low_id_a += fmaxf(-id_step, fminf(id_step, target_id - state->low_id_a));
            const bool aligning = state->elapsed_us < 300000u ||
                                  (!idle_standstill && fabsf(state->low_velocity_rad_s) < 2.0f &&
                                   state->low_id_a < config->current_a * 0.90f);
            const float target = aligning ? 0.0f : target_rad_s;
            const float step = config->acceleration_rad_s2 * dt;
            state->low_velocity_rad_s +=
                fmaxf(-step, fminf(step, target - state->low_velocity_rad_s));
            state->low_angle_rad =
                angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
            low_angle = state->low_angle_rad;
            low_velocity = state->low_velocity_rad_s;
            low_id = state->low_id_a;
            low_valid = true;
        }
    }

    const bool dir_match = state->blend > 0.0f || fabsf(target_rad_s) <= sw * 0.5f ||
                           (observed.velocity_rad_s * target_rad_s > 0.0f);
    const bool fast = state->high_requested && dir_match && observed_valid &&
                      fabsf(observed.velocity_rad_s) >= sw * 0.80f;
    const float delta = observed_valid ? angle_wrap_signed(observed.angle_rad - low_angle) : 0.0f;
    const float velocity_ref =
        config->startup ? fabsf(observed.velocity_rad_s) : fabsf(low_velocity);
    const float velocity_ratio = config->startup ? 0.35f : SENSOR_VELOCITY_RATIO;
    const float velocity_err =
        config->startup ? fminf(fabsf(observed.velocity_rad_s - low_velocity),
                                fabsf(observed.velocity_rad_s - state->hfi.velocity_rad_s))
                        : fabsf(observed.velocity_rad_s - low_velocity);
    const float angle_limit = config->startup ? 0.90f : SENSOR_ANGLE_RAD;
    const bool fast_hfi_handoff = config->startup && fast &&
                                  fabsf(observed.velocity_rad_s) >= sw * 1.8f &&
                                  fabsf(delta) < 1.15f && low_valid;
    const bool settled = fast_hfi_handoff || (low_valid && fast && fabsf(delta) < angle_limit &&
                                              velocity_err < fmaxf(SENSOR_VELOCITY_FLOOR,
                                                                   velocity_ref * velocity_ratio));
    const uint32_t handoff_lock_us =
        fast_hfi_handoff ? 2000u
        : (config->startup && fast && fabsf(delta) < 0.40f)
            ? (config->lock_us < 10000u ? config->lock_us : 10000u)
            : ((config->startup && config->lock_us > 25000u) ? 25000u : config->lock_us);

    if (state->blend <= 0.0f) {
        if (settled) {
            if (state->stable_us < handoff_lock_us)
                state->stable_us += elapsed_us;
        } else {
            state->stable_us =
                state->stable_us > elapsed_us * 2u ? state->stable_us - elapsed_us * 2u : 0u;
        }
    }

    const bool switch_high = fast && (state->blend > 0.0f || state->stable_us >= handoff_lock_us);
    bool emergency_downblend = false;

    if (state->blend > 0.0f && !observed_valid) {
        if (config->startup) {
            const bool hfi_tracking = !state->high_requested && state->hfi_active &&
                                      state->hfi.probe_done && state->hfi.stage == 3u &&
                                      state->hfi.elapsed_us >= 1500u &&
                                      state->hfi.signal_a >= config->hfi.signal_floor_a &&
                                      state->hfi.phase_error_power < 0.16f;
            if ((state->blend < 1.0f && low_valid) ||
                (!state->high_requested && (low_valid || hfi_tracking))) {
                if (!low_valid) {
                    state->hfi.acquired = true;
                    low_valid = true;
                    low_velocity = out->hfi.velocity_rad_s;
                    low_iq = iq_a;
                }
                emergency_downblend = true;
                state->stable_us = 0u;
                state->lost_us = 0u;
            } else {
                state->lost_us += elapsed_us;
                const uint32_t lost_limit =
                    (!state->high_requested && config->hfi.lock_us > SENSOR_LOST_US)
                        ? config->hfi.lock_us
                        : SENSOR_LOST_US;
                if (state->lost_us >= lost_limit) {
                    out->error = 3;
                    return false;
                }
            }
        } else {
            if (!state->high_requested &&
                (state->blend < 1.0f || state->handoff_offset_valid || braking_dropout)) {
                state->low_angle_rad = out->angle_rad;
                state->low_velocity_rad_s = (braking_dropout && isfinite(observed.velocity_rad_s))
                                                ? observed.velocity_rad_s
                                                : out->velocity_rad_s;
                low_angle = state->low_angle_rad;
                low_velocity = state->low_velocity_rad_s;
                state->blend = 0.0f;
                state->stable_us = 0u;
                state->lost_us = 0u;
                state->handoff_offset_valid = false;
            } else {
                state->lost_us += elapsed_us;
                if (state->lost_us >= SENSOR_LOST_US) {
                    out->error = 3;
                    return false;
                }
            }
        }
    } else {
        state->lost_us = 0u;
    }

    if (emergency_downblend) {
        if (!state->handoff_offset_valid) {
            state->handoff_offset_rad = angle_wrap_signed(out->angle_rad - low_angle);
            state->handoff_offset_valid = true;
        }
        state->blend = fmaxf(0.0f, state->blend - dt * (1.0f / 0.006f));
        if (state->blend <= 0.0f)
            state->handoff_offset_valid = false;
    } else if (!(!switch_high && config->startup &&
                 (!low_valid || (fabsf(delta) > 0.70f && actual_velocity > sw * 0.90f)) &&
                 state->blend > 0.0f)) {
        if (config->startup)
            state->handoff_offset_valid = false;
        if ((switch_high && state->blend < 1.0f) || (!switch_high && state->blend > 0.0f)) {
            if (!config->startup && switch_high && state->blend <= 0.0f && observed_valid) {
                state->handoff_offset_rad =
                    angle_wrap_signed(state->low_angle_rad - observed.angle_rad);
                state->handoff_offset_valid = true;
            }
            float eff_blend_s = config->blend_s;
            if (config->startup) {
                if (switch_high) {
                    const float spd = fabsf(observed.velocity_rad_s);
                    eff_blend_s = spd >= sw * 1.8f ? fminf(config->blend_s, 0.03f)
                                                   : fminf(config->blend_s, 0.08f);
                } else {
                    eff_blend_s = fminf(config->blend_s, 0.05f);
                }
            } else if (!switch_high) {
                eff_blend_s = fminf(config->blend_s, 0.07f);
            }
            state->blend =
                fmaxf(0.0f, fminf(1.0f, state->blend + (switch_high ? dt : -dt) / eff_blend_s));
        }
    }

    if (state->high_requested && state->blend <= 0.0f) {
        state->startup_us += elapsed_us;
        if (state->startup_us > config->timeout_us) {
            out->error = 1;
            return false;
        }
    } else {
        state->startup_us = 0u;
    }

    if (state->blend <= 0.0f) {
        out->angle_rad = low_angle;
        out->velocity_rad_s = low_velocity;
        out->id_a = low_id;
        out->iq_a = low_iq;
    } else if (state->blend >= 1.0f && observed_valid) {
        out->angle_rad = observed.angle_rad;
        out->velocity_rad_s = observed.velocity_rad_s;
        out->id_a = 0.0f;
        out->iq_a = iq_a;
    } else {
        const float mix = state->blend;
        const float observed_angle =
            observed_valid ? observed.angle_rad
            : (config->startup && state->handoff_offset_valid)
                ? angle_wrap_signed(low_angle + state->handoff_offset_rad)
                : angle_wrap_signed(out->angle_rad + out->velocity_rad_s * dt);
        const float observed_vel = observed_valid ? observed.velocity_rad_s
                                   : (config->startup && state->handoff_offset_valid)
                                       ? low_velocity
                                       : out->velocity_rad_s;
        const float phase = angle_wrap_signed(observed_angle - low_angle);
        out->angle_rad = angle_wrap_signed(low_angle + mix * phase);
        out->velocity_rad_s = low_velocity + mix * (observed_vel - low_velocity);
        const float low_phase = low_angle - out->angle_rad;
        const float high_phase = observed_angle - out->angle_rad;
        float low_sine, low_cosine, high_sine, high_cosine;
        angle_sincos(low_phase, &low_sine, &low_cosine);
        angle_sincos(high_phase, &high_sine, &high_cosine);
        out->seed_iq_a =
            config->startup ? low_iq : -low_id * (high_sine * low_cosine - high_cosine * low_sine);
        out->id_a =
            (1.0f - mix) * (low_id * low_cosine - low_iq * low_sine) - mix * iq_a * high_sine;
        out->iq_a =
            (1.0f - mix) * (low_id * low_sine + low_iq * low_cosine) + mix * iq_a * high_cosine;
    }
    out->valid = low_valid || state->blend >= 1.0f;
    out->blend = state->blend;
    out->stage = !low_valid && state->blend <= 0.0f ? 1u
                 : state->blend <= 0.0f             ? 2u
                 : state->blend < 1.0f              ? 3u
                                                    : 4u;
    if (state->position_ready)
        out->position_rad += angle_wrap_signed(out->angle_rad - state->last_angle_rad);
    state->last_angle_rad = out->angle_rad;
    state->position_ready = true;
    return true;
}
