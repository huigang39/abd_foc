#include "detection_limits.h"
#include "sensorless_drive.h"
#include "observer_math.h"
#include <string.h>

bool sensorless_drive_validate(const SensorlessConfig *config, float dt_s) {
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

bool sensorless_drive_prepare(const SensorlessConfig *config, SensorlessState *state, float dt_s) {
    if (!config || !state)
        return false;
    if (!state->configuration_valid || !sensorless_config_equal(config, &state->configuration)) {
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

bool sensorless_drive_step(const SensorlessConfig *config,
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
    const bool observed_valid =
        observed.valid && isfinite(observed.angle_rad) && isfinite(observed.velocity_rad_s);
    const float signed_velocity =
        observed_valid ? observed.velocity_rad_s : state->output.velocity_rad_s;
    const float actual_velocity = fabsf(signed_velocity);
    const bool reversing = config->startup && state->blend >= 1 &&
                           (target_rad_s * signed_velocity < -config->switch_rad_s * 5.0f) &&
                           actual_velocity <= config->switch_rad_s * 2.2f;
    if (config->startup && state->blend >= 1 &&
        (reversing || (!observed_valid && actual_velocity <= config->switch_rad_s * 1.8f) ||
         (fabsf(target_rad_s) <= config->switch_rad_s * 1.05f &&
          actual_velocity <= config->switch_rad_s * 1.6f) ||
         actual_velocity <= config->switch_rad_s * 0.95f)) {
        state->high_requested = false;
    } else if ((fabsf(target_rad_s) >= config->switch_rad_s * 1.15f ||
                (config->startup && state->blend < 1 && observed_valid &&
                 fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 1.8f)) &&
               (!config->startup || state->blend < 1 || actual_velocity >= config->switch_rad_s)) {
        state->high_requested = true;
    } else if (fabsf(target_rad_s) <= config->switch_rad_s * 0.7f &&
               (!config->startup || state->blend < 1) &&
               (!config->startup || !observed_valid ||
                fabsf(observed.velocity_rad_s) < config->switch_rad_s * 1.35f)) {
        state->high_requested = false;
    }
    float low_angle, low_velocity, low_id = 0, low_iq = 0;
    bool low_valid;
    if (state->blend >= 1 && state->high_requested) {
        if (observed_valid) {
            state->low_angle_rad = observed.angle_rad;
            state->low_velocity_rad_s = observed.velocity_rad_s;
        } else {
            state->low_angle_rad =
                angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
        }
        state->hfi_active = false;
        low_angle = state->low_angle_rad;
        low_velocity = state->low_velocity_rad_s;
        low_valid = observed_valid;
        low_iq = iq_a;
    } else if (config->startup) {
        if (!state->hfi_active) {
            const bool had_probe = state->hfi.probe_done && state->hfi.delay_samples > 0u &&
                                   state->hfi.y_sigma > 0.0f && state->hfi.y_delta > 0.0f;
            const uint8_t prev_delay = state->hfi.delay_samples;
            const float prev_y_sigma = state->hfi.y_sigma;
            const float prev_y_delta = state->hfi.y_delta;
            const float prev_y_d = state->hfi.y_d_track;
            if (state->hfi.elapsed_us) {
                hfi_observer_reset(&state->hfi);
                state->hfi.configuration = config->hfi;
                state->hfi.configuration_valid = true;
            }
            if (state->blend >= 1) {
                state->hfi.angle_rad = observed_valid ? observed.angle_rad : state->low_angle_rad;
                state->hfi.velocity_rad_s =
                    observed_valid ? observed.velocity_rad_s : state->low_velocity_rad_s;
                state->hfi.velocity_filtered_rad_s = state->hfi.velocity_rad_s;
                state->hfi.initialized = true;
                state->hfi.stage = 3;
                if (had_probe) {
                    state->hfi.delay_samples = prev_delay;
                    state->hfi.y_sigma = prev_y_sigma;
                    state->hfi.y_delta = prev_y_delta;
                    state->hfi.y_d_track = prev_y_d > 0.0f ? prev_y_d : prev_y_sigma;
                    state->hfi.probe_done = true;
                    state->hfi.probe_phase = 2u;
                    state->hfi.stable_us =
                        config->hfi.lock_us > 15000u ? config->hfi.lock_us - 15000u : 0u;
                }
            }
            state->hfi_active = true;
        }
        const bool hfi_fadeout = state->high_requested && state->blend >= 0.5f && observed_valid &&
                                 fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 0.8f;
        if (hfi_fadeout) {
            const float injection_gain = fmaxf(0.0f, 1.0f - (state->blend - 0.5f) * 2.0f);
            hfi_observer_fadeout(&config->hfi,
                                 &state->hfi,
                                 observed.angle_rad,
                                 observed.velocity_rad_s,
                                 alpha_a,
                                 beta_a,
                                 injection_gain,
                                 elapsed_us,
                                 &out->hfi);
            low_angle = observed.angle_rad;
            low_velocity = observed.velocity_rad_s;
            low_id = 0;
            low_iq = iq_a;
            low_valid = true;
            out->alpha_v = out->hfi.alpha_v;
            out->beta_v = out->hfi.beta_v;
        } else {
            if (state->blend >= 1 && observed_valid && state->hfi.probe_done &&
                state->hfi.stage == 3u &&
                ((!state->hfi.acquired && state->hfi.elapsed_us < 5000u) ||
                 fabsf(angle_wrap_signed(observed.angle_rad - state->hfi.angle_rad)) > 0.7f)) {
                state->hfi.angle_rad = observed.angle_rad;
                state->hfi.velocity_rad_s = observed.velocity_rad_s;
                state->hfi.velocity_filtered_rad_s = observed.velocity_rad_s;
            }
            if (!hfi_observer_step(
                    &config->hfi, &state->hfi, alpha_a, beta_a, elapsed_us, &out->hfi)) {
                out->error = 10u + out->hfi.error;
                return false;
            }
            low_angle = out->hfi.angle_rad;
            low_velocity = out->hfi.valid ? out->hfi.velocity_rad_s : 0;
            low_id = out->hfi.bias_a;
            low_iq = out->hfi.valid ? iq_a : 0;
            low_valid = out->hfi.valid;
            out->alpha_v = out->hfi.alpha_v;
            out->beta_v = out->hfi.beta_v;
        }
    } else {
        if (state->blend >= 1 && observed_valid) {
            state->low_angle_rad = angle_wrap_signed(
                observed.angle_rad + asinf(fmaxf(-0.9f, fminf(0.9f, iq_a / config->current_a))));
            state->low_velocity_rad_s = observed.velocity_rad_s;
        }
        const float target = state->elapsed_us < 300000u ? 0 : target_rad_s;
        const float step = config->acceleration_rad_s2 * dt;
        state->low_velocity_rad_s += fmaxf(-step, fminf(step, target - state->low_velocity_rad_s));
        state->low_angle_rad =
            angle_wrap_signed(state->low_angle_rad + state->low_velocity_rad_s * dt);
        low_angle = state->low_angle_rad;
        low_velocity = state->low_velocity_rad_s;
        low_id = config->current_a * fminf(1, state->elapsed_us * 0.00001f);
        low_valid = true;
    }
    const bool dir_match = state->blend > 0 || fabsf(target_rad_s) <= config->switch_rad_s * 0.5f ||
                           (observed.velocity_rad_s * target_rad_s > 0.0f);
    const bool fast = state->high_requested && dir_match && observed_valid &&
                      fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 0.8f;
    const float delta = observed_valid ? angle_wrap_signed(observed.angle_rad - low_angle) : 0;
    const float velocity_ref =
        config->startup ? fabsf(observed.velocity_rad_s) : fabsf(low_velocity);
    const float velocity_ratio = config->startup ? 0.35f : SENSOR_VELOCITY_RATIO;
    const float velocity_err =
        config->startup ? fminf(fabsf(observed.velocity_rad_s - low_velocity),
                                fabsf(observed.velocity_rad_s - state->hfi.velocity_rad_s))
                        : fabsf(observed.velocity_rad_s - low_velocity);
    const bool high_velocity_rescue =
        config->startup && fast && fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 2.5f &&
        state->hfi.phase_error_power > 0.08f;
    const bool settled =
        high_velocity_rescue ||
        (low_valid && fast && fabsf(delta) < SENSOR_ANGLE_RAD &&
         velocity_err < fmaxf(SENSOR_VELOCITY_FLOOR, velocity_ref * velocity_ratio));
    const uint32_t handoff_lock_us =
        high_velocity_rescue ? 1000u
        : (config->startup && fast &&
           fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 1.8f && fabsf(delta) < 0.7f)
            ? 4000u
            : ((config->startup && config->lock_us > 30000u) ? 30000u : config->lock_us);
    if (!state->blend) {
        if (settled) {
            if (state->stable_us < handoff_lock_us)
                state->stable_us += elapsed_us;
        } else if (config->startup) {
            state->stable_us =
                state->stable_us > elapsed_us * 2u ? state->stable_us - elapsed_us * 2u : 0u;
        } else {
            state->stable_us = 0;
        }
    }
    const bool switch_high = fast && (state->blend > 0 || state->stable_us >= handoff_lock_us);
    if (state->blend > 0 && !observed_valid) {
        const bool hfi_tracking = config->startup && !state->high_requested && state->hfi_active &&
                                  state->hfi.probe_done && state->hfi.stage == 3u &&
                                  state->hfi.elapsed_us >= 5000u &&
                                  state->hfi.signal_a >= config->hfi.signal_floor_a &&
                                  state->hfi.phase_error_power < 0.16f;
        if (config->startup && ((state->blend < 1.0f && low_valid) ||
                                (!state->high_requested && (low_valid || hfi_tracking)))) {
            if (!low_valid) {
                state->hfi.acquired = true;
                low_valid = true;
                low_velocity = out->hfi.velocity_rad_s;
                low_iq = iq_a;
            }
            state->blend = 0;
            state->stable_us = 0;
            state->lost_us = 0;
        } else {
            state->lost_us += elapsed_us;
            const uint32_t lost_limit =
                (config->startup && !state->high_requested && config->hfi.lock_us > SENSOR_LOST_US)
                    ? config->hfi.lock_us
                    : SENSOR_LOST_US;
            if (state->lost_us >= lost_limit) {
                out->error = 3;
                return false;
            }
        }
    } else
        state->lost_us = 0;
    if (high_velocity_rescue && switch_high && state->blend < 0.5f) {
        state->blend = 0.5f;
    } else if (!(!switch_high && config->startup && (!low_valid || fabsf(delta) > 0.5f) &&
                 state->blend > 0)) {
        if ((switch_high && state->blend < 1.0f) || (!switch_high && state->blend > 0.0f)) {
            const float eff_blend_s =
                (switch_high && config->startup &&
                 fabsf(observed.velocity_rad_s) >= config->switch_rad_s * 1.8f)
                    ? fminf(config->blend_s, 0.04f)
                    : config->blend_s;
            state->blend =
                fmaxf(0.0f, fminf(1.0f, state->blend + (switch_high ? dt : -dt) / eff_blend_s));
        }
    }
    if (state->high_requested && state->blend <= 0) {
        state->startup_us += elapsed_us;
        if (state->startup_us > config->timeout_us) {
            out->error = 1;
            return false;
        }
    } else
        state->startup_us = 0;
    if (state->blend <= 0) {
        out->angle_rad = low_angle;
        out->velocity_rad_s = low_velocity;
        out->id_a = low_id;
        out->iq_a = low_iq;
    } else if (state->blend >= 1 && observed_valid) {
        out->angle_rad = observed.angle_rad;
        out->velocity_rad_s = observed.velocity_rad_s;
        out->id_a = 0;
        out->iq_a = iq_a;
    } else {
        const float mix = (config->startup && state->high_requested)
                              ? fminf(1.0f, state->blend * 2.0f)
                              : state->blend;
        const float observed_angle =
            observed_valid ? observed.angle_rad
                           : angle_wrap_signed(out->angle_rad + out->velocity_rad_s * dt);
        const float phase = angle_wrap_signed(observed_angle - low_angle);
        out->angle_rad = angle_wrap_signed(low_angle + mix * phase);
        out->velocity_rad_s =
            low_velocity +
            mix * ((observed_valid ? observed.velocity_rad_s : out->velocity_rad_s) - low_velocity);
        const float low_phase = low_angle - out->angle_rad;
        const float high_phase = observed_angle - out->angle_rad;
        float low_sine, low_cosine, high_sine, high_cosine;
        angle_sincos(low_phase, &low_sine, &low_cosine);
        angle_sincos(high_phase, &high_sine, &high_cosine);
        out->seed_iq_a =
            config->startup ? low_iq : -low_id * (high_sine * low_cosine - high_cosine * low_sine);
        out->id_a = (1 - mix) * (low_id * low_cosine - low_iq * low_sine) - mix * iq_a * high_sine;
        out->iq_a =
            (1 - mix) * (low_id * low_sine + low_iq * low_cosine) + mix * iq_a * high_cosine;
    }
    out->valid = low_valid || state->blend >= 1;
    out->blend = state->blend;
    out->stage = !low_valid && !state->blend ? 1 : state->blend <= 0 ? 2 : state->blend < 1 ? 3 : 4;
    if (state->position_ready)
        out->position_rad += angle_wrap_signed(out->angle_rad - state->last_angle_rad);
    state->last_angle_rad = out->angle_rad;
    state->position_ready = true;
    return true;
}
