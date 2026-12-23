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
    if (drive_requests_brake(state, faults) && actual->short_circuit && actual->gate_enabled &&
        !state->sample.frame.hardware_fault) {
        out->short_circuit = out->gate_enabled = true;
        memcpy(out->duty, actual->duty, sizeof(out->duty));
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

typedef struct {
    uint32_t active;
    uint32_t latched;
    uint32_t events;
} FaultDiagnostics;

#include "fault_actuator.h"
#include "fault_board.h"
#include "fault_software.h"
#include "fault_calibration.h"

void fault_update_diagnostics(DriveState *drive_state,
                              const DriveMonitor *monitor,
                              uint32_t now,
                              uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    const DriveCommand *cmd = &drive_state->command;
    DriveOutput *out = &drive_state->previous_output;
    fault_actuator_temperature(drive_state);
    fault_board_temperature(drive_state);
    if (drive_state->reset_pending && !cmd->enable && !cmd->calibrate &&
        !sample_frame->hardware_fault && !drive_state->temperature_active &&
        !(sample_frame->source_faults & drive_config->fault_enabled_mask &
          ~drive_config->fault_warning_mask)) {
        drive_state->reset_pending = false;
        for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
            drive_state->reason_fault_words[i] &= drive_state->reason_restart_words[i];
            drive_state->reason_warning_words[i] &= drive_state->reason_warning_restart_words[i];
            drive_state->reason_brake_words[i] &= drive_state->reason_fault_words[i];
        }
        drive_state->faults =
            (drive_state->faults & FAULT_CORE_MASK & drive_config->fault_restart_mask) |
            fault_words_summary_events(drive_state->reason_fault_words);
        drive_state->policy_faults &= drive_config->fault_restart_mask;
        drive_state->ignored_faults =
            (drive_state->ignored_faults & FAULT_CORE_MASK & drive_config->fault_restart_mask) |
            fault_words_summary_events(drive_state->reason_warning_words);
        if (!(drive_state->faults & FAULT_SENSORLESS_CONTROL) &&
            !(drive_state->ignored_faults & FAULT_SENSORLESS_CONTROL))
            drive_state->sensorless_fault_reason = 0;
        drive_state->calibrating = false;
        drive_state->calibration_error = 0;
        torque_zero_cancel(&drive_state->torque.zero);
        drive_state->was_enable = drive_state->was_calibrate = false;
        drive_state->phase_loss_active = false;
        phase_restart(drive_state);
        fault_software_reset(drive_state);
        ++drive_state->reset_sequence;
        ++drive_state->mode_sequence;
#include "composition/fault_feedback_reset.inc"
        drive_state_disable(drive_state, out);
        drive_state_update(drive_state, out);
        return;
    }

    FaultDiagnostics result = {
        .active = drive_state->temperature_active,
        .latched = drive_config->fault_latched_mask,
    };
    fault_actuator_check(drive_state, &result, elapsed_us);
    fault_board_check(drive_state, &result, monitor);
    fault_software_check(drive_state, &result, monitor, now, elapsed_us);
    fault_calibration_check(drive_state, &result);

    const uint32_t active = result.active;
    uint32_t latched = result.latched;
    if (!drive_config->selected_fault_policies)
        latched = UINT32_MAX;
    drive_state->policy_faults =
        (active | (drive_state->policy_faults & latched)) & drive_config->fault_enabled_mask;
    const uint32_t policy_mask = FAULT_CURRENT | FAULT_CURRENT_OFFSET | FAULT_UNDERVOLTAGE |
                                 FAULT_OVERVOLTAGE | FAULT_PHASE_LOSS | FAULT_ELECTRICAL_OFFSET |
                                 FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE |
                                 FAULT_OVERVELOCITY | FAULT_CONTROL_OSCILLATION | FAULT_STALL;
    drive_state->ignored_faults =
        (drive_state->ignored_faults & ~(policy_mask & ~latched)) |
        (active & drive_config->fault_enabled_mask & drive_config->fault_warning_mask);
    drive_state->policy_faults &= ~drive_config->fault_warning_mask;
    uint32_t events = result.events;
    if (drive_state->sample.reset_sequence == drive_state->reset_sequence)
        events |= monitor->events;
#include "composition/fault_output_encoder.inc"
    if ((events & FAULT_CALIBRATION) && drive_state->calibrating &&
        drive_state->observer_handoff_started && drive_state->calibration_kind >= 1u &&
        drive_state->calibration_kind <= 3u) {
        drive_state->calibration_error = CAL_REASON_ENCODER_UNAVAILABLE;
        events = calibration_response(drive_state, events, out);
    }
    if (events & FAULT_SENSORLESS_CONTROL) {
        const uint8_t reason = monitor->sensorless_reason;
        if (drive_state->calibrating && drive_state->observer_handoff_started &&
            drive_state->calibration_kind >= 1u && drive_state->calibration_kind <= 3u) {
            drive_state->calibration_error =
                sensorless_reason(reason) ? reason : CAL_REASON_ENCODER_UNAVAILABLE;
            drive_state->calibrating = false;
            drive_state_disable(drive_state, out);
        }
        events = sensorless_response(drive_state, events, reason);
    }
    drive_state->ignored_faults |= events & FAULT_CORE_MASK & drive_config->fault_enabled_mask &
                                   drive_config->fault_warning_mask;
    drive_state->faults |= events & FAULT_CORE_MASK & drive_config->fault_enabled_mask &
                           ~drive_config->fault_warning_mask;
    const uint32_t blocking =
        drive_state->faults |
        (drive_state->policy_faults &
         ~((cmd->calibrate || cmd->sensorless || control_mode_is_open_loop(cmd->mode) ||
            cmd->mode == CONTROL_MODE_HM)
               ? (uint32_t)FAULT_ELECTRICAL_OFFSET
               : 0u));
    if (blocking) {
        drive_state->calibrating = false;
        fault_output(drive_state, blocking, out);
    }
    drive_state_update(drive_state, out);
}

void fault_trip(DriveState *drive_state, uint32_t faults, DriveOutput *out) {
    faults = calibration_response(drive_state, faults, out);
    drive_state->ignored_faults |= faults & FAULT_CORE_MASK &
                                   drive_state->config.fault_enabled_mask &
                                   drive_state->config.fault_warning_mask;
    drive_state->faults |= faults & FAULT_CORE_MASK & drive_state->config.fault_enabled_mask &
                           ~drive_state->config.fault_warning_mask;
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
