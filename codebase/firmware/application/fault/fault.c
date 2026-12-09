#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>
#include <string.h>
#define PI 3.14159265358979323846f
#define TAU (2.0f * PI)

static bool fault_enabled(const DriveConfig *drive_config, uint32_t fault) {
    return (drive_config->fault_enabled_mask & fault) != 0;
}

static void fault_output(DriveState *state, uint32_t faults, DriveOutput *out) {
    drive_state_disable(state, out);

    const DriveOutput *actual = &state->sample.output;
    if (fault_requests_brake(faults, state->config.fault_brake_mask) && actual->short_circuit &&
        actual->gate_enabled && !state->sample.frame.hardware_fault) {
        out->short_circuit = out->gate_enabled = true;
        memcpy(out->duty, actual->duty, sizeof(out->duty));
    }
}

static void phase_window_clear(DriveState *drive_state) {
    drive_state->phase_span = 0.0f;
    drive_state->phase_samples = 0;
    drive_state->phase_elapsed_us = 0;
    drive_state->phase_weight = 0.0;
    memset(drive_state->phase_square, 0, sizeof(drive_state->phase_square));
    memset(drive_state->phase_weighted, 0, sizeof(drive_state->phase_weighted));
    memset(drive_state->phase_sum, 0, sizeof(drive_state->phase_sum));
}

static void phase_restart(DriveState *drive_state) {
    phase_window_clear(drive_state);
    drive_state->phase_have_angle = false;
    drive_state->phase_direction = 0.0f;
    drive_state->phase_suspect_us = 0;
    drive_state->phase_candidate = 0;
}

static void phase_check(
    DriveState *drive_state, const float phase[3], float angle, uint32_t elapsed, bool running) {
    if (!drive_state->config.phase_loss_enabled ||
        !fault_enabled(&drive_state->config, FAULT_PHASE_LOSS) || !running || !isfinite(angle)) {
        phase_restart(drive_state);
        return;
    }
    if (!drive_state->phase_have_angle) {
        drive_state->phase_previous_angle = angle;
        drive_state->phase_have_angle = true;
        return;
    }
    const float delta = remainderf(angle - drive_state->phase_previous_angle, TAU);
    drive_state->phase_previous_angle = angle;
    if (fabsf(delta) > PI * 0.5f ||
        (fabsf(delta) > 0.0001f && drive_state->phase_direction * delta < 0.0f)) {
        phase_restart(drive_state);
        return;
    }
    if (fabsf(delta) > 0.0001f)
        drive_state->phase_direction = delta > 0.0f ? 1.0f : -1.0f;
    drive_state->phase_span += delta;
    drive_state->phase_elapsed_us += elapsed;
    ++drive_state->phase_samples;
    const double energy =
        (double)phase[0] * phase[0] + (double)phase[1] * phase[1] + (double)phase[2] * phase[2];
    const double weight = energy > 0.0025 ? (double)fabsf(delta) / energy : 0.0;
    drive_state->phase_weight += weight;
    for (unsigned i = 0; i < 3; ++i) {
        drive_state->phase_square[i] += (double)phase[i] * phase[i];
        drive_state->phase_weighted[i] += weight * (double)phase[i] * phase[i];
        drive_state->phase_sum[i] += weight * (double)phase[i];
    }
    if (drive_state->phase_elapsed_us > 10000000u) {
        phase_restart(drive_state);
        return;
    }
    if (fabsf(drive_state->phase_span) < TAU || drive_state->phase_elapsed_us < 10000u ||
        drive_state->phase_samples < 32u)
        return;
    double ac[3], rms[3], maximum = 0.0, total = 0.0;
    for (unsigned i = 0; i < 3; ++i) {
        rms[i] = drive_state->phase_square[i] / drive_state->phase_samples;
        ac[i] = drive_state->phase_weight > 0.0
                    ? fmax(0.0,
                           drive_state->phase_weighted[i] - drive_state->phase_sum[i] *
                                                                drive_state->phase_sum[i] /
                                                                drive_state->phase_weight)
                    : 0.0;
        maximum = fmax(maximum, ac[i]);
        total += drive_state->phase_weighted[i];
    }
    uint32_t candidate = 0;
    if (total >= 0.95 * (double)fabsf(drive_state->phase_span))
        for (unsigned i = 0; i < 3; ++i) {
            const unsigned j = (i + 1u) % 3u, k = (i + 2u) % 3u;
            if (rms[j] >= 0.25 && rms[k] >= 0.25 && ac[i] < 0.09 * maximum &&
                rms[i] < 0.09 * fmin(rms[j], rms[k]))
                candidate |= 1u << i;
        }
    if (candidate && candidate == drive_state->phase_candidate) {
        const uint32_t remaining =
            drive_state->config.phase_loss_duration_us - drive_state->phase_suspect_us;
        drive_state->phase_suspect_us +=
            drive_state->phase_elapsed_us < remaining ? drive_state->phase_elapsed_us : remaining;
    } else {
        drive_state->phase_candidate = candidate;
        drive_state->phase_suspect_us = 0;
    }
    if (candidate && drive_state->phase_suspect_us >= drive_state->config.phase_loss_duration_us)
        drive_state->phase_loss_active = true;
    phase_window_clear(drive_state);
}

static void overspeed_reset(DriveState *drive_state) {
    drive_state->overspeed_have_angle = false;
    drive_state->overspeed_filtered_rad_s = 0.0f;
    drive_state->overspeed_elapsed_us = 0u;
}

static void overspeed_check(DriveState *drive_state,
                            const DriveFrame *sample_frame,
                            uint32_t elapsed_us,
                            bool running) {
    const DriveConfig *cfg = &drive_state->config;
    if (!cfg->overspeed_enabled || !fault_enabled(cfg, FAULT_OVERSPEED) || !running ||
        !elapsed_us || cfg->overspeed_limit_rad_s <= 0.0f) {
        overspeed_reset(drive_state);
        return;
    }
    const float dt = (float)elapsed_us * 1e-6f;
    float speed_abs = isfinite(drive_state->previous_output.speed_rad_s)
                          ? fabsf(drive_state->previous_output.speed_rad_s)
                          : 0.0f;
    if (sample_frame->motor_valid && isfinite(sample_frame->motor_angle_rad) && cfg->ratio > 0.0f) {
        if (!drive_state->overspeed_have_angle) {
            drive_state->overspeed_prev_angle = sample_frame->motor_angle_rad;
            drive_state->overspeed_have_angle = true;
        } else {
            const float delta =
                remainderf(sample_frame->motor_angle_rad - drive_state->overspeed_prev_angle, TAU);
            drive_state->overspeed_prev_angle = sample_frame->motor_angle_rad;
            if (dt > 1e-6f && fabsf(delta) < PI * 0.9f) {
                const float raw_out_rad_s = (delta / dt) / cfg->ratio;
                const float alpha = dt / (0.004f + dt);
                drive_state->overspeed_filtered_rad_s +=
                    alpha * (raw_out_rad_s - drive_state->overspeed_filtered_rad_s);
                const float motor_based = fabsf(drive_state->overspeed_filtered_rad_s);
                if (motor_based > speed_abs)
                    speed_abs = motor_based;
            }
        }
    } else {
        drive_state->overspeed_have_angle = false;
        drive_state->overspeed_filtered_rad_s = 0.0f;
    }
    if (speed_abs > cfg->overspeed_limit_rad_s) {
        const uint32_t remaining = cfg->overspeed_duration_us > drive_state->overspeed_elapsed_us
                                       ? cfg->overspeed_duration_us - drive_state->overspeed_elapsed_us
                                       : 0u;
        drive_state->overspeed_elapsed_us += elapsed_us < remaining ? elapsed_us : remaining;
        if (drive_state->overspeed_elapsed_us >= cfg->overspeed_duration_us)
            drive_state->overspeed_active = true;
    } else if (speed_abs < cfg->overspeed_limit_rad_s * 0.92f) {
        drive_state->overspeed_elapsed_us = drive_state->overspeed_elapsed_us > elapsed_us
                                                ? drive_state->overspeed_elapsed_us - elapsed_us
                                                : 0u;
    }
}

static void oscillation_tracker_reset(OscillationTracker *tracker) {
    memset(tracker, 0, sizeof(*tracker));
}

static void oscillation_reset(DriveState *drive_state) {
    oscillation_tracker_reset(&drive_state->oscillation_cmd);
    oscillation_tracker_reset(&drive_state->oscillation_meas);
}

static bool sound_injection_active(const DriveState *drive_state, uint32_t now_us) {
    if (drive_state->command.sound.amplitude_a > 0.0f &&
        drive_state->command.sound.duration_us != 0u &&
        (uint32_t)(now_us - drive_state->command.sound.received_us) <=
            drive_state->command.sound.duration_us)
        return true;
    if (drive_state->sound.duration_us != 0u &&
        (uint32_t)(now_us - drive_state->sound.received_us) <= drive_state->sound.duration_us) {
        for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i)
            if (drive_state->sound.voices[i].amplitude_a > 0.0f)
                return true;
    }
    return false;
}

static bool oscillation_tracker_step(OscillationTracker *tracker,
                                     float iq_a,
                                     float amplitude_a,
                                     uint32_t needed_reversals,
                                     uint32_t window_us,
                                     uint32_t now_us,
                                     uint32_t elapsed_us) {
    if (!isfinite(iq_a))
        return false;
    if (!tracker->initialized) {
        tracker->initialized = true;
        tracker->mean_a = iq_a;
        tracker->sign = 0;
        tracker->head = tracker->count = 0u;
        return false;
    }
    const float dt = (float)elapsed_us * 1e-6f;
    const float tau = fmaxf(0.04f, (float)window_us * 1e-6f * 0.35f);
    const float alpha = dt / (tau + dt);
    tracker->mean_a += alpha * (iq_a - tracker->mean_a);
    const float ac_a = iq_a - tracker->mean_a;
    int8_t next_sign = 0;
    if (ac_a >= amplitude_a)
        next_sign = 1;
    else if (ac_a <= -amplitude_a)
        next_sign = -1;
    if (next_sign != 0 && next_sign != tracker->sign) {
        const bool is_reversal = tracker->sign != 0;
        tracker->sign = next_sign;
        if (is_reversal) {
            tracker->reversal_us[tracker->head] = now_us;
            tracker->head = (uint8_t)((tracker->head + 1u) % OSCILLATION_MAX_REVERSALS);
            if (tracker->count < OSCILLATION_MAX_REVERSALS)
                ++tracker->count;
            if (tracker->count >= needed_reversals) {
                const uint8_t oldest_idx = (uint8_t)((tracker->head + OSCILLATION_MAX_REVERSALS -
                                                      needed_reversals) %
                                                     OSCILLATION_MAX_REVERSALS);
                const uint32_t span_us = now_us - tracker->reversal_us[oldest_idx];
                if (span_us <= window_us)
                    return true;
            }
        }
    } else if (tracker->count > 0u) {
        const uint8_t newest_idx =
            (uint8_t)((tracker->head + OSCILLATION_MAX_REVERSALS - 1u) % OSCILLATION_MAX_REVERSALS);
        if ((uint32_t)(now_us - tracker->reversal_us[newest_idx]) > window_us) {
            tracker->sign = 0;
            tracker->head = tracker->count = 0u;
        }
    }
    return false;
}

static void oscillation_check(DriveState *drive_state,
                              uint32_t now_us,
                              uint32_t elapsed_us,
                              bool running) {
    const DriveConfig *cfg = &drive_state->config;
    if (!cfg->oscillation_enabled || !fault_enabled(cfg, FAULT_CONTROL_OSCILLATION) || !running ||
        !elapsed_us || drive_state->calibrating || drive_state->command.calibrate ||
        (drive_state->command.sensorless && drive_state->sample.sensorless.stage < 3u) ||
        sound_injection_active(drive_state, now_us)) {
        oscillation_reset(drive_state);
        return;
    }
    uint32_t needed = cfg->oscillation_cycles * 2u;
    if (needed < 4u)
        needed = 4u;
    if (needed > OSCILLATION_MAX_REVERSALS)
        needed = OSCILLATION_MAX_REVERSALS;
    if (oscillation_tracker_step(&drive_state->oscillation_cmd,
                                 drive_state->held_iq_a,
                                 cfg->oscillation_amplitude_a,
                                 needed,
                                 cfg->oscillation_window_us,
                                 now_us,
                                 elapsed_us) ||
        oscillation_tracker_step(&drive_state->oscillation_meas,
                                 drive_state->sample.output.iq_a,
                                 cfg->oscillation_amplitude_a,
                                 needed,
                                 cfg->oscillation_window_us,
                                 now_us,
                                 elapsed_us)) {
        drive_state->oscillation_active = true;
    }
}

static void temperature_check(DriveState *drive_state,
                              const TemperatureProtection *protection,
                              uint32_t bit,
                              float temperature,
                              bool valid) {
    if (!fault_enabled(&drive_state->config, bit)) {
        drive_state->temperature_active &= ~bit;
        drive_state->temperature_warnings &= ~bit;
        return;
    }
    bool active = (drive_state->temperature_active & bit) != 0;
    bool warning = (drive_state->temperature_warnings & bit) != 0;
    temperature_update(protection, temperature, valid, &active, &warning);
    drive_state->temperature_active =
        (drive_state->temperature_active & ~bit) | (active ? bit : 0u);
    drive_state->temperature_warnings =
        (drive_state->temperature_warnings & ~bit) | (warning ? bit : 0u);
}

void fault_update_diagnostics(DriveState *drive_state,
                              const DriveMonitor *monitor,
                              uint32_t now,
                              uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    const DriveCommand *cmd = &drive_state->command;
    DriveOutput *out = &drive_state->previous_output;
    temperature_check(drive_state,
                      &drive_config->motor_temperature,
                      FAULT_MOTOR_TEMPERATURE,
                      sample_frame->motor_temperature_c,
                      sample_frame->motor_temperature_valid);
    temperature_check(drive_state,
                      &drive_config->inverter_temperature,
                      FAULT_INVERTER_TEMPERATURE,
                      sample_frame->inverter_temperature_c,
                      sample_frame->inverter_temperature_valid);
    if (drive_state->reset_pending && !cmd->enable && !cmd->calibrate &&
        !sample_frame->hardware_fault && !drive_state->temperature_active &&
        !(sample_frame->source_faults & drive_config->fault_enabled_mask &
          ~drive_config->fault_ignore_mask)) {
        drive_state->reset_pending = false;
        drive_state->faults &= drive_config->fault_restart_mask;
        drive_state->policy_faults &= drive_config->fault_restart_mask;
        drive_state->ignored_faults &= drive_config->fault_restart_mask;
        drive_state->calibrating = false;
        drive_state->calibration_error = 0;
        torque_zero_cancel(&drive_state->torque.zero);
        drive_state->was_enable = drive_state->was_calibrate = false;
        drive_state->phase_loss_active = false;
        phase_restart(drive_state);
        drive_state->overspeed_active = false;
        overspeed_reset(drive_state);
        drive_state->oscillation_active = false;
        oscillation_reset(drive_state);
        ++drive_state->reset_sequence;
        ++drive_state->mode_sequence;
#include "composition/fault_feedback_reset.inc"
        drive_state_disable(drive_state, out);
        drive_state_update(drive_state, out);
        return;
    }
    uint32_t active = drive_state->temperature_active, latched = drive_config->fault_latched_mask;
    if (drive_state->sample.reset_sequence == drive_state->reset_sequence)
        active |= monitor->events & drive_config->fault_enabled_mask & FAULT_FOC_TIMEOUT;
    if (drive_config->motor_temperature.latched)
        latched |= FAULT_MOTOR_TEMPERATURE;
    if (drive_config->inverter_temperature.latched)
        latched |= FAULT_INVERTER_TEMPERATURE;
    const float bus_min = monitor->sampled ? monitor->bus_min_v : sample_frame->bus_v;
    const float bus_max = monitor->sampled ? monitor->bus_max_v : sample_frame->bus_v;
    if (drive_config->bus_protection_enabled) {
        if (bus_min < drive_config->bus_min_v)
            active |= drive_config->fault_enabled_mask & (FAULT_UNDERVOLTAGE | FAULT_VOLTAGE);
        if (bus_max > drive_config->bus_max_v)
            active |= drive_config->fault_enabled_mask & (FAULT_OVERVOLTAGE | FAULT_VOLTAGE);
    }
    if (drive_config->phase_current_protection_enabled &&
        monitor->phase_peak_a > drive_config->current.current_limit_a)
        active |= FAULT_CURRENT;
    if (drive_config->offset_fault_enabled && drive_state->sample.offset_fault)
        active |= FAULT_CURRENT_OFFSET;
    phase_check(drive_state,
                drive_state->sample.phase_a,
                drive_state->sample.angle_rad,
                elapsed_us,
                out->gate_enabled && (cmd->enable || cmd->calibrate || drive_state->torque.zero.active));
    if (drive_config->phase_loss_enabled && drive_state->phase_loss_active)
        active |= FAULT_PHASE_LOSS;
    overspeed_check(drive_state,
                    sample_frame,
                    elapsed_us,
                    out->gate_enabled && !out->short_circuit && (cmd->enable || cmd->calibrate));
    if (drive_config->overspeed_enabled && drive_state->overspeed_active)
        active |= FAULT_OVERSPEED;
    oscillation_check(
        drive_state, now, elapsed_us, out->gate_enabled && !out->short_circuit && cmd->enable);
    if (drive_config->oscillation_enabled && drive_state->oscillation_active)
        active |= FAULT_CONTROL_OSCILLATION;
    if (drive_config->electrical_fault_enabled && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) &&
        cmd->mode != CONTROL_MODE_HM && drive_config->angle_source == ANGLE_ENCODER &&
        (!drive_state->aligned || !isfinite(drive_state->electrical_offset_rad) ||
         (drive_state->encoder_direction != 1 && drive_state->encoder_direction != -1)))
        active |= FAULT_ELECTRICAL_OFFSET;
    if (drive_config->bus_fault_latched)
        latched |= FAULT_VOLTAGE;
    if (drive_config->current_fault_latched)
        latched |= FAULT_CURRENT;
    if (drive_config->offset_fault_latched)
        latched |= FAULT_CURRENT_OFFSET;
    if (drive_config->phase_loss_latched)
        latched |= FAULT_PHASE_LOSS;
    if (drive_config->overspeed_latched)
        latched |= FAULT_OVERSPEED;
    if (drive_config->oscillation_latched)
        latched |= FAULT_CONTROL_OSCILLATION;
    if (drive_config->electrical_fault_latched && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) &&
        cmd->mode != CONTROL_MODE_HM)
        latched |= FAULT_ELECTRICAL_OFFSET;
    if (!drive_config->selected_fault_policies)
        latched = UINT32_MAX;
    drive_state->policy_faults =
        (active | (drive_state->policy_faults & latched)) & drive_config->fault_enabled_mask;
    const uint32_t policy_mask = FAULT_CURRENT | FAULT_VOLTAGE | FAULT_CURRENT_OFFSET |
                                 FAULT_UNDERVOLTAGE | FAULT_OVERVOLTAGE |
                                 FAULT_PHASE_LOSS | FAULT_ELECTRICAL_OFFSET |
                                 FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE |
                                 FAULT_FOC_TIMEOUT | FAULT_OVERSPEED | FAULT_CONTROL_OSCILLATION;
    drive_state->ignored_faults = (drive_state->ignored_faults & ~(policy_mask & ~latched)) |
                                  (active & drive_config->fault_ignore_mask);
    drive_state->policy_faults &= ~drive_config->fault_ignore_mask;
    uint32_t events =
        drive_state->sample.reset_sequence == drive_state->reset_sequence
            ? monitor->events & ~(uint32_t)FAULT_FOC_TIMEOUT : 0;
    if (monitor->sampled && (monitor->adc_min <= drive_config->adc_rail ||
                             monitor->adc_max >= 1.0f - drive_config->adc_rail))
        events |= FAULT_ADC;
    if ((cmd->enable || cmd->calibrate || drive_state->torque.zero.active) &&
        (!cmd->valid || (drive_config->command_timeout_us &&
                         (uint32_t)(now - cmd->issued_us) > drive_config->command_timeout_us)))
        events |= FAULT_COMMAND;
    if ((cmd->calibrate && !(cmd->calibration_kind ? drive_config->encoder_calibration_enabled
                                                : drive_config->calibration_enabled)) ||
        (cmd->calibrate && cmd->enable))
        events |= FAULT_COMMAND;
    if (drive_state->torque.zero.active || (cmd->calibrate && !cmd->calibration_kind) ||
        (cmd->enable && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) && cmd->mode != CONTROL_MODE_HM &&
         drive_config->angle_source == ANGLE_ENCODER))
        events |= fault_encoder_flags(sample_frame->motor_valid,
                                      sample_frame->motor_angle_rad,
                                      sample_frame->motor_encoder_faults);
    if (cmd->enable &&
        ((!isfinite(cmd->id_a) || !isfinite(cmd->iq_a)) ||
         (cmd->mode == CONTROL_MODE_CSV && !isfinite(cmd->speed_rad_s)) ||
         (drive_config->angle_source == ANGLE_FORCED && !isfinite(cmd->forced_angle_rad))))
        events |= FAULT_NUMERIC;
    if (cmd->enable && (unsigned)cmd->mode >= CONTROL_MODE_COUNT)
        events |= FAULT_COMMAND;
#include "composition/fault_output_encoder.inc"
    drive_state->ignored_faults |=
        events & drive_config->fault_enabled_mask & drive_config->fault_ignore_mask;
    drive_state->faults |=
        events & drive_config->fault_enabled_mask & ~drive_config->fault_ignore_mask;
    const uint32_t blocking =
        drive_state->faults |
        (drive_state->policy_faults &
         ~((cmd->calibrate || cmd->sensorless || control_mode_is_open_loop(cmd->mode) || cmd->mode == CONTROL_MODE_HM)
               ? (uint32_t)FAULT_ELECTRICAL_OFFSET
               : 0u));
    if (blocking) {
        drive_state->calibrating = false;
        fault_output(drive_state, blocking, out);
    }
    drive_state_update(drive_state, out);
}

void fault_trip(DriveState *drive_state, uint32_t faults, DriveOutput *out) {
    drive_state->ignored_faults |=
        faults & drive_state->config.fault_enabled_mask & drive_state->config.fault_ignore_mask;
    drive_state->faults |=
        faults & drive_state->config.fault_enabled_mask & ~drive_state->config.fault_ignore_mask;
    if (!(drive_state->faults | drive_state->policy_faults)) {
        drive_state_update(drive_state, out);
        return;
    }
    drive_state->calibrating = false;
    fault_output(drive_state, drive_state->faults | drive_state->policy_faults, out);
    drive_state_update(drive_state, out);
}

void fault_timing_check(DriveState *drive_state, DriveOutput *out) {
    if (drive_state && out && (drive_state->config.fault_enabled_mask & FAULT_TIMING))
        fault_trip(drive_state, FAULT_TIMING, out);
}
