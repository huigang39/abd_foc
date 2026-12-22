#ifndef FAULT_ACTUATOR_H
#define FAULT_ACTUATOR_H

#include "detection_limits.h"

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
    const double weight = energy > PHASE_ENERGY_FLOOR ? (double)fabsf(delta) / energy : 0.0;
    drive_state->phase_weight += weight;
    for (unsigned i = 0; i < 3; ++i) {
        drive_state->phase_square[i] += (double)phase[i] * phase[i];
        drive_state->phase_weighted[i] += weight * (double)phase[i] * phase[i];
        drive_state->phase_sum[i] += weight * (double)phase[i];
    }
    if (drive_state->phase_elapsed_us > PHASE_MAX_WINDOW_US) {
        phase_restart(drive_state);
        return;
    }
    if (fabsf(drive_state->phase_span) < TAU * PHASE_TURNS ||
        drive_state->phase_elapsed_us < PHASE_MIN_WINDOW_US ||
        drive_state->phase_samples < PHASE_MIN_SAMPLES)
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
    if (total >= PHASE_COVERAGE * (double)fabsf(drive_state->phase_span))
        for (unsigned i = 0; i < 3; ++i) {
            const unsigned j = (i + 1u) % 3u, k = (i + 2u) % 3u;
            if (rms[j] >= PHASE_CURRENT_RMS_SQUARED && rms[k] >= PHASE_CURRENT_RMS_SQUARED &&
                ac[i] < PHASE_ENERGY_RATIO * maximum &&
                rms[i] < PHASE_ENERGY_RATIO * fmin(rms[j], rms[k]))
                candidate |= 1u << i;
        }
    if (candidate && candidate == drive_state->phase_candidate) {
        const uint32_t remaining =
            drive_state->config.phase_loss_duration_us > drive_state->phase_suspect_us
                ? drive_state->config.phase_loss_duration_us - drive_state->phase_suspect_us
                : 0u;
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

static void fault_actuator_temperature(DriveState *drive_state) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    temperature_check(drive_state,
                      &drive_config->motor_temperature,
                      FAULT_MOTOR_TEMPERATURE,
                      sample_frame->motor_temperature_c,
                      sample_frame->motor_temperature_valid);
}

static void
fault_actuator_check(DriveState *drive_state, FaultDiagnostics *result, uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    const DriveCommand *cmd = &drive_state->command;
    DriveOutput *out = &drive_state->previous_output;

    if (drive_config->motor_temperature.latched)
        result->latched |= FAULT_MOTOR_TEMPERATURE;
    phase_check(drive_state,
                drive_state->sample.phase_a,
                drive_state->sample.angle_rad,
                elapsed_us,
                out->gate_enabled &&
                    (cmd->enable || cmd->calibrate || drive_state->torque.zero.active));
    if (drive_config->phase_loss_enabled && drive_state->phase_loss_active)
        result->active |= FAULT_PHASE_LOSS;
    if (drive_config->phase_loss_latched)
        result->latched |= FAULT_PHASE_LOSS;
    if (drive_state->torque.zero.active || (cmd->calibrate && !cmd->calibration_kind) ||
        (cmd->enable && !cmd->sensorless && !control_mode_is_open_loop(cmd->mode) &&
         cmd->mode != CONTROL_MODE_HM && drive_config->angle_source == ANGLE_ENCODER))
        result->events |= fault_encoder_flags(sample_frame->motor_valid,
                                              sample_frame->motor_angle_rad,
                                              sample_frame->motor_encoder_faults);
}

#endif
