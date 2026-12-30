#include "detection_limits.h"
#include "angle_math.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "calibration.h"
#include <math.h>

static float sweep_profile(float u, float *velocity) {
    const float t = fminf(u, 1.0f - u);
    const float edge = 1.0f / 12.0f;
    float distance;
    if (t < edge) {
        *velocity = 36.0f * t * t;
        distance = 12.0f * t * t * t;
    } else if (t < 0.25f) {
        const float d = t - edge;
        *velocity = 0.25f + 6.0f * d;
        distance = edge * edge + d * (0.25f + 3.0f * d);
    } else if (t < 1.0f / 3.0f) {
        const float d = 1.0f / 3.0f - t;
        *velocity = 1.5f - 36.0f * d * d;
        distance = 0.25f - d * (1.5f - 12.0f * d * d);
    } else {
        *velocity = 1.5f;
        distance = 0.5f - (0.5f - t) * 1.5f;
    }
    return u < 0.5f ? distance : 1.0f - distance;
}

static void calibration_failed(DriveState *state, uint32_t faults, DriveOutput *out) {

    state->calibrating = false;
    drive_state_disable(state, out);
    fault_trip(state, faults, out);
}

#if defined(__ARM_ARCH) || defined(__riscv)
static void unsupported_calibration_step(DriveState *drive, uint8_t kind, uint32_t reason) {
    DriveOutput *out = &drive->previous_output;
    if (!drive->command.calibrate || drive->command.calibration_kind != kind ||
        !drive->command.valid || drive->command.enable || drive->reset_pending || drive->faults) {
        if (!drive->calibration_error && drive->calibration_kind == kind) {
            drive->encoder_calibration_progress = 0u;
            drive->calibration_kind = 0u;
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }
    drive->calibration_kind = kind;
    drive->calibration_error = reason;
    drive->calibrating = false;
    drive->calibration_id_a = 0.0f;
    drive->calibration_iq_a = 0.0f;
    drive_state_disable(drive, out);
    fault_trip(drive, FAULT_CALIBRATION, out);
    drive_state_update(drive, out);
}

__attribute__((weak)) void harmonic_reducer_torque_ripple_calibration_step(DriveState *drive,
                                                                           uint32_t elapsed_us) {
    (void)elapsed_us;
    unsupported_calibration_step(drive, 5u, CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID);
}

__attribute__((weak)) void friction_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    (void)elapsed_us;
    unsupported_calibration_step(drive, 4u, CAL_REASON_FRICTION_PRECONDITION);
}

__attribute__((weak)) void encoder_nonlinearity_step(DriveState *drive, uint32_t elapsed_us) {
    (void)elapsed_us;
    DriveOutput *out = &drive->previous_output;
    drive->calibrating = false;
    if ((drive->encoder_calibration_progress & 0xffffu) != 1000u && !drive->calibration_error)
        drive->calibration_kind = 0u;
    drive->encoder_calibration_requested = false;
    drive->encoder_calibration_ready = false;
    drive_state_disable(drive, out);
    drive_state_update(drive, out);
}
#endif

static bool positive(float value) {
    return isfinite(value) && value > 0.0f;
}

bool calibration_validate(const CalibrationConfig *cal) {
    if (!cal || !positive(cal->ramp_s) || !positive(cal->start_s) || cal->start_s < cal->ramp_s ||
        !positive(cal->sweep_s) || !positive(cal->hold_s) || !positive(cal->repeat_tolerance_rad) ||
        !positive(cal->reverse_tolerance_rad) || !positive(cal->output_min_ratio) ||
        !positive(cal->output_max_ratio) || cal->output_max_ratio < cal->output_min_ratio ||
        !positive(cal->coherence_min) || cal->coherence_min > 1.0f)
        return false;
    return true;
}

void calibration_step(DriveState *drive_state, uint32_t elapsed_us) {
    calibration_settle_alignment(drive_state);
    if (drive_state->command.calibration_kind == 5u ||
        (drive_state->calibration_kind == 5u && !drive_state->command.calibrate)) {
        harmonic_reducer_torque_ripple_calibration_step(drive_state, elapsed_us);
        return;
    }
    if (drive_state->command.calibration_kind == 4u ||
        (drive_state->calibration_kind == 4u && !drive_state->command.calibrate)) {
        friction_calibration_step(drive_state, elapsed_us);
        return;
    }
    if (drive_state->command.calibrate && !drive_state->command.calibration_kind &&
        drive_state->calibration_kind) {
        drive_state->calibration_kind = 0;
        drive_state->was_calibrate = false;
        drive_state->encoder_calibration_requested = false;
    }
    if (drive_state->command.calibration_kind || drive_state->calibration_kind) {
        encoder_nonlinearity_step(drive_state, elapsed_us);
        return;
    }
    const DriveConfig *drive_config = &drive_state->config;
    const CalibrationConfig *cal = &drive_config->calibration;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    DriveOutput *out = &drive_state->previous_output;
    if (!drive_state->command.calibrate || !drive_state->command.valid ||
        drive_state->command.enable || !drive_config->calibration_enabled ||
        drive_state->reset_pending || drive_state->faults ||
        (drive_state->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET)) {
        drive_state->calibrating = false;
        drive_state->calibration_feedback_wait_us = 0;
        drive_state_update(drive_state, out);
        return;
    }
    if (!drive_state->sample.output.offset_ready)
        return;
    const uint32_t encoder_faults = fault_encoder_flags(sample_frame->motor_valid,
                                                        sample_frame->motor_angle_rad,
                                                        sample_frame->motor_encoder_faults);
    if (!sample_frame->motor_valid || !isfinite(sample_frame->motor_angle_rad)) {
        drive_state->calibration_id_a = 0;
        if (elapsed_us < ANGLE_WAIT_US - drive_state->calibration_feedback_wait_us) {
            drive_state->calibration_feedback_wait_us += elapsed_us;
            drive_state_update(drive_state, out);
            return;
        }
        drive_state->calibration_feedback_wait_us = ANGLE_WAIT_US;
        drive_state->calibration_error = CAL_REASON_ALIGN_FEEDBACK;
        calibration_failed(drive_state, encoder_faults | FAULT_CALIBRATION, out);
        return;
    }
    drive_state->calibration_feedback_wait_us = 0;
    if (!drive_state->was_calibrate) {
        calibration_stage_alignment(drive_state);
        drive_state->calibrating = true;
        drive_state->aligned = false;
        drive_state->calibration_time_s = -cal->start_s;
        drive_state->calibration_time_comp_s = 0.0f;
        drive_state->calibration_error = 0;
        drive_state->calibration_cycles = 0;
        drive_state->calibration_sin_sum = 0;
        drive_state->calibration_cos_sum = 0;
        const CalibrationAlignmentBackup *prior = &drive_state->calibration_backup;
        const bool known = prior->aligned && isfinite(prior->electrical_offset_rad) &&
                           fabsf(prior->encoder_direction) == 1.0f;
        drive_state->calibration_start_angle_rad =
            known ? calibration_encoder_angle(drive_state) : 0.0f;
        drive_state->calibration_previous_motor = sample_frame->motor_angle_rad;
        drive_state->calibration_motion = 0.0f;
        drive_state->calibration_previous_output = sample_frame->output_angle_rad;
        drive_state->calibration_output_motion = 0.0f;
        drive_state->calibration_output_valid =
            sample_frame->output_valid && isfinite(sample_frame->output_angle_rad);
        drive_state->output_direction_ready = false;
        ++drive_state->mode_sequence;
        drive_state->was_calibrate = true;
    }
    if (!drive_state->calibrating)
        return;
    const float control_dt = (float)elapsed_us * 1e-6f;
    float id_ref = 0, angle = 0, omega = 0;
    drive_kahan_add(
        &drive_state->calibration_time_s, &drive_state->calibration_time_comp_s, control_dt);
    const uint32_t poles = (uint32_t)drive_config->pole_pairs, total = 2u * poles;
    const bool reverse = drive_state->calibration_cycles >= poles;
    const float direction = reverse ? -1.0f : 1.0f;
    const float delta =
        angle_wrap_signed(sample_frame->motor_angle_rad - drive_state->calibration_previous_motor);
    drive_state->calibration_previous_motor = sample_frame->motor_angle_rad;
    if (drive_state->calibration_time_s > 0)
        drive_state->calibration_motion += delta;
    drive_state->calibration_output_valid = drive_state->calibration_output_valid &&
                                            sample_frame->output_valid &&
                                            isfinite(sample_frame->output_angle_rad);
    if (drive_state->calibration_output_valid) {
        const float output_delta = angle_wrap_signed(sample_frame->output_angle_rad -
                                                     drive_state->calibration_previous_output);
        if (drive_state->calibration_time_s > 0)
            drive_state->calibration_output_motion += output_delta;
        drive_state->calibration_previous_output = sample_frame->output_angle_rad;
    }
    id_ref = drive_config->calibration_current_a;
    if (drive_state->calibration_time_s < 0) {
        const float u = fminf(1.0f, (drive_state->calibration_time_s + cal->start_s) / cal->ramp_s);
        id_ref *= calibration_blend(u);
        const float phase = fmaxf(0.0f, (u - 0.25f) / 0.75f);
        float velocity;
        const float progress = sweep_profile(phase, &velocity);
        angle = drive_state->calibration_start_angle_rad * (1.0f - progress);
        omega = -drive_state->calibration_start_angle_rad * velocity / (0.75f * cal->ramp_s);
    } else if (drive_state->calibration_cycles == total) {
        const float u = fminf(1.0f, drive_state->calibration_time_s / cal->ramp_s);
        id_ref *= 1.0f - calibration_blend(u);
        angle = 0;
        if (u >= 1.0f) {
            drive_state->electrical_offset_rad =
                (float)atan2(drive_state->calibration_sin_sum, drive_state->calibration_cos_sum);
#include "composition/calibration_feedback_reset.inc"
            drive_state->aligned = true;
            drive_state->position_origin_ready = false;
            calibration_commit_alignment(drive_state);
            drive_state->calibrating = false;
            drive_state->policy_faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
            drive_state_disable(drive_state, out);
            drive_state_update(drive_state, out);
            return;
        }
    } else {

        const float u = fminf(1.0f, drive_state->calibration_time_s / cal->sweep_s);
        float velocity;
        const float progress = sweep_profile(u, &velocity);
        angle = (reverse ? 1.0f - progress : progress) * MATH_TAU;
        if (drive_state->calibration_time_s < cal->sweep_s)
            omega = direction * (velocity / cal->sweep_s) * MATH_TAU;
        if (drive_state->calibration_time_s >= cal->sweep_s + cal->hold_s) {
            const float travel = fabsf(drive_state->calibration_motion) * drive_config->pole_pairs;
            if (!isfinite(travel) || travel <= ANGLE_MIN_TRAVEL) {
                drive_state->calibration_error = CAL_REASON_ALIGN_TRAVEL;
                calibration_failed(drive_state, FAULT_CALIBRATION, out);
                return;
            }
            const float motor_direction =
                drive_state->calibration_motion * direction > 0 ? 1.0f : -1.0f;
            if (drive_state->calibration_cycles == 0)
                drive_state->encoder_direction = motor_direction;
            else if (drive_state->encoder_direction != motor_direction) {
                drive_state->calibration_error = CAL_REASON_ALIGN_DIRECTION;
                calibration_failed(drive_state, FAULT_CALIBRATION, out);
                return;
            }
            const float sample = angle_wrap_signed(
                motor_direction * sample_frame->motor_angle_rad * drive_config->pole_pairs - angle);
            if (drive_state->calibration_cycles == 0)
                drive_state->calibration_reference = sample;
            if (drive_state->calibration_cycles == poles)
                drive_state->calibration_reverse_reference = sample;
            const float reference = reverse ? drive_state->calibration_reverse_reference
                                            : drive_state->calibration_reference;
            if (fabsf(angle_wrap_signed(sample - reference)) > cal->repeat_tolerance_rad ||
                (reverse && fabsf(angle_wrap_signed(sample - drive_state->calibration_reference)) >
                                cal->reverse_tolerance_rad)) {
                drive_state->calibration_error = CAL_REASON_ALIGN_ANGLE;
                calibration_failed(drive_state, FAULT_CALIBRATION, out);
                return;
            }
            drive_state->calibration_sin_sum += sin((double)sample);
            drive_state->calibration_cos_sum += cos((double)sample);
            const float expected_output =
                fabsf(drive_state->calibration_motion) / drive_config->ratio;
            const float output_travel = fabsf(drive_state->calibration_output_motion);
            const float output_direction =
                drive_state->calibration_output_motion * direction > 0 ? 1.0f : -1.0f;
            const bool output_ok = drive_state->calibration_output_valid &&
                                   isfinite(output_travel) && output_travel > OUTPUT_MIN_TRAVEL &&
                                   output_travel >= expected_output * cal->output_min_ratio &&
                                   output_travel <= expected_output * cal->output_max_ratio;
            if (drive_state->calibration_cycles == 0) {
                drive_state->output_direction_ready = output_ok;
                drive_state->output_encoder_direction = output_direction;
            } else
                drive_state->output_direction_ready =
                    drive_state->output_direction_ready && output_ok &&
                    drive_state->output_encoder_direction == output_direction;
#include "composition/calibration_output_axis_validation.inc"
            ++drive_state->calibration_cycles;
            if (drive_state->calibration_cycles == total) {
                const double length =
                    drive_state->calibration_sin_sum * drive_state->calibration_sin_sum +
                    drive_state->calibration_cos_sum * drive_state->calibration_cos_sum;
                if (!isfinite((float)length) || length < (double)cal->coherence_min *
                                                             cal->coherence_min * (double)total *
                                                             (double)total) {
                    drive_state->calibration_error = CAL_REASON_ALIGN_COHERENCE;
                    calibration_failed(drive_state, FAULT_CALIBRATION, out);
                    return;
                }
            }
            drive_state->calibration_time_s = 0;
            drive_state->calibration_time_comp_s = 0.0f;
            drive_state->calibration_motion = 0;
            drive_state->calibration_output_motion = 0;
        }
    }
    drive_state->calibration_angle_rad = angle;
    drive_state->calibration_id_a = id_ref;
    drive_state->forced_velocity_rad_s = omega;
    drive_state_update(drive_state, out);
}
