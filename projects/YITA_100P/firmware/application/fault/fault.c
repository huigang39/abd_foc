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
        ++drive_state->reset_sequence;
        ++drive_state->mode_sequence;
        speed_observer_reset(&drive_state->observer);
        drive_state->speed_valid = false;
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
                                 FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE | FAULT_FOC_TIMEOUT;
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
    if (cmd->enable && !cmd->sensorless && control_mode_requires_feedback(cmd->mode) && drive_config->speed_output_axis)
        events |= fault_encoder_flags(sample_frame->output_valid,
                                      sample_frame->output_angle_rad,
                                      sample_frame->output_encoder_faults);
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
