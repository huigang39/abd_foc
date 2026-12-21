#include "drive.h"
#include "drive_state.h"
#include "calibration.h"
#include <math.h>

bool drive_state_resume_feedback(const DriveState *state,
                                 const DriveCommand *command,
                                 bool torque_frame_valid,
                                 bool *pending) {
    if (!state->config.torque.sensor_enabled || (torque_frame_valid && state->torque.valid)) {
        *pending = false;
        return true;
    }

    if (command->valid && command->enable && command->sensorless && !command->calibrate &&
        !command->reset_fault && !command->zero_position && !command->zero_torque &&
        !command->cancel_zero && !state->reset_pending && !state->faults &&
        !(state->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) &&
        !state->sample.frame.hardware_fault &&
        (!state->config.torque.controller.enabled ||
         (torque_frame_valid && state->torque.sample_ready &&
          !(state->torque.feedback_error &
            ~(uint32_t)(TORQUE_FEEDBACK_MOTOR | TORQUE_FEEDBACK_OUTPUT))))) {
        *pending = false;
        return true;
    }

    if (!command->valid || !command->calibrate || command->calibration_kind > 3u ||
        command->enable || command->sensorless || command->reset_fault || command->zero_position ||
        command->zero_torque || command->cancel_zero || state->reset_pending || state->faults ||
        (state->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET))
        return false;
    if (command->calibration_kind ? !state->config.encoder_calibration_enabled
                                  : !state->config.calibration_enabled)
        return false;

    const bool continuing =
        state->calibrating && state->calibration_kind == command->calibration_kind;
    const DriveFrame *frame = &state->sample.frame;
    const uint32_t encoder_blocking =
        FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM |
        (state->config.fault_enabled_mask & ~state->config.fault_ignore_mask);
    return (!state->output_direction_ready || continuing) && torque_frame_valid &&
           state->torque.sample_ready && state->torque.feedback_error == TORQUE_FEEDBACK_OUTPUT &&
           isfinite(frame->raw_load_torque_nm) && !frame->hardware_fault &&
           ((continuing && command->calibration_kind != 0) ||
            (frame->motor_valid && !(frame->motor_encoder_faults & encoder_blocking) &&
             isfinite(frame->motor_angle_rad) && frame->output_valid &&
             !(frame->output_encoder_faults & encoder_blocking) &&
             isfinite(frame->output_angle_rad)));
}

void drive_state_disable(DriveState *drive_state, DriveOutput *out) {
    out->gate_enabled = false;
    out->short_circuit = false;
    out->torque_limited = false;
    out->mode_status = 0;
    out->duty[0] = out->duty[1] = out->duty[2] = 0.5f;
    drive_state->held_iq_a = 0;
    drive_state->control_timing = (ControlTiming){0};
    drive_state->forced_speed_rad_s = 0;
    torque_control_reset_output(&drive_state->torque);
#include "composition/drive_state_speed_reset.inc"
}

void drive_state_update(DriveState *drive_state, DriveOutput *out) {
    out->faults = drive_state->faults | drive_state->policy_faults;
    out->warnings = drive_state->temperature_warnings | drive_state->ignored_faults;
    fault_words_from_core(out->faults, drive_state->reason_fault_words, out->fault_words);
    fault_words_from_core(out->warnings, drive_state->reason_warning_words, out->warning_words);
    out->offset_ready = drive_state->sample.output.offset_ready;
    out->alignment_ready = drive_state->aligned || drive_state->command.sensorless;
    out->sensorless = drive_state->command.sensorless;
    out->calibrating = drive_state->calibrating || drive_state->torque.zero.active;
    out->calibration_progress = calibration_progress(drive_state, out);
    if (drive_state->torque.zero.active || drive_state->torque.zero.failed ||
        drive_state->torque.zero.completed)
        out->calibration_progress =
            torque_zero_progress(&drive_state->config.torque.zero, &drive_state->torque.zero);
    out->error_code = fault_error_code_mapped(out->fault_words,
                                              drive_state->config.fault_error_codes,
                                              drive_state->config.fault_word_bits);
    if (!out->error_code) {
        const TorqueZeroState *zero = &drive_state->torque.zero;
        const uint8_t reason =
            zero->failed ? zero->error
            : drive_state->calibration_error
                ? (uint8_t)drive_state->calibration_error
                : ((out->warnings & FAULT_SENSORLESS_CONTROL) ? drive_state->sensorless_fault_reason
                                                              : 0u);
        if (reason) {
            const unsigned idx = fault_reason_index(reason);
            out->error_code = idx < FAULT_CANONICAL_COUNT
                                  ? (drive_state->config.fault_error_codes[idx]
                                         ? drive_state->config.fault_error_codes[idx]
                                         : fault_canonical_code(idx))
                                  : fault_default_reason_code(reason);
        }
    }
    out->motor_direction = drive_state->encoder_direction;
    out->output_direction = drive_state->output_encoder_direction;
    out->output_direction_ready = drive_state->output_direction_ready;
    out->torque_limited = drive_state->torque.controller.limited;
    drive_state->previous_output = *out;
}

void drive_state_capture(DriveState *drive_state, const DriveSample *sample) {
    const float speed = drive_state->previous_output.speed_rad_s;
    drive_state->sample = *sample;
    drive_state->previous_output = sample->output;
    drive_state->previous_output.speed_rad_s = speed;
    drive_state_update(drive_state, &drive_state->previous_output);
}
