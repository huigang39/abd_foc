#include "drive_internal.h"
#include <math.h>
#define TAU 6.28318530717958647692f
static bool positive(float value) { return isfinite(value) && value > 0.0f; }
bool calibration_validate(const CalibrationConfig *cal) {
    if (!cal || !positive(cal->ramp_s) || !positive(cal->start_s) || cal->start_s < cal->ramp_s ||
        !positive(cal->sweep_s) || !positive(cal->hold_s) || !positive(cal->travel_min_rad) ||
        !positive(cal->travel_max_rad) || cal->travel_max_rad <= cal->travel_min_rad ||
        !positive(cal->repeat_tolerance_rad) || !positive(cal->reverse_tolerance_rad) ||
        !positive(cal->output_min_ratio) || !positive(cal->output_max_ratio) ||
        cal->output_max_ratio < cal->output_min_ratio || !positive(cal->coherence_min) ||
        cal->coherence_min > 1.0f) return false;
    return true;
}

void drive_calibration(DriveState *s, uint32_t elapsed_us) {
    const DriveConfig *c = &s->config;
    const CalibrationConfig *cal = &c->calibration;
    const DriveFrame *f = &s->sample.frame;
    DriveOutput *out = &s->previous_output;
    if (!s->command.calibrate || !s->command.valid || s->command.enable ||
        !c->calibration_enabled || s->reset_pending || s->faults ||
        (s->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET)) {
        s->calibrating = false;
        drive_finish(s, out);
        return;
    }
    if (!s->sample.output.offset_ready)
        return;
    const uint32_t encoder_faults = drive_encoder_faults(f->motor_valid, f->motor_angle_rad, f->motor_encoder_faults);
    if ((encoder_faults & c->fault_enabled_mask) ||
        !isfinite(f->motor_angle_rad)) {
        drive_trip(s, encoder_faults, out);
        return;
    }
    if (!s->was_calibrate) {
        s->calibrating = true;
        s->aligned = false;
        s->calibration_time_s = -cal->start_s;
        s->calibration_error = 0;
        s->calibration_cycles = 0;
        s->calibration_sin_sum = 0;
        s->calibration_cos_sum = 0;
        s->calibration_angle_rad = 0;
        s->calibration_previous_motor = f->motor_angle_rad;
        s->calibration_motion = 0.0f;
        s->calibration_start_motor = f->motor_angle_rad;
        s->calibration_previous_output = f->output_angle_rad;
        s->calibration_output_motion = 0.0f;
        s->calibration_output_valid = f->output_valid && isfinite(f->output_angle_rad);
        s->output_direction_ready = false;
        ++s->mode_sequence;
        s->was_calibrate = true;
    }
    if (!s->calibrating)
        return;
    const float control_dt = (float)elapsed_us * 1e-6f;
    float id_ref = 0, angle = 0;
    s->calibration_time_s += control_dt;
    const uint32_t poles = (uint32_t)c->pole_pairs, total = 2u * poles;
    const bool reverse = s->calibration_cycles >= poles;
    const float direction = reverse ? -1.0f : 1.0f;
    const float delta = remainderf(f->motor_angle_rad - s->calibration_previous_motor, TAU);
    s->calibration_previous_motor = f->motor_angle_rad;
    if (s->calibration_time_s > 0)
        s->calibration_motion += delta;
    s->calibration_output_valid =
        s->calibration_output_valid && f->output_valid && isfinite(f->output_angle_rad);
    if (s->calibration_output_valid) {
        const float output_delta =
            remainderf(f->output_angle_rad - s->calibration_previous_output, TAU);
        if (s->calibration_time_s > 0)
            s->calibration_output_motion += output_delta;
        s->calibration_previous_output = f->output_angle_rad;
    }
    id_ref = c->calibration_current_a;
    if (s->calibration_time_s < 0) {

        const float u = fminf(1.0f, (s->calibration_time_s + cal->start_s) / cal->ramp_s);
        id_ref *= u * u * (3.0f - 2.0f);
        angle = 0;
    } else if (s->calibration_cycles == total) {
        const float u = fminf(1.0f, s->calibration_time_s / cal->ramp_s);
        id_ref *= 1.0f - u * u * (3.0f - 2.0f);
        angle = 0;
        if (u >= 1.0f) {
            s->electrical_offset_rad = (float)atan2(s->calibration_sin_sum, s->calibration_cos_sum);
#if ABD_ENABLE_SPEED
            observer_reset(&s->observer);
            out->speed_rad_s = 0;
            s->speed_valid = false;
#endif
            s->aligned = true;
            s->calibrating = false;
            s->policy_faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
            drive_off(s, out);
            drive_finish(s, out);
            return;
        }
    } else {

        const float u = fminf(1.0f, s->calibration_time_s / cal->sweep_s);
        const float progress = u * u * (3.0f - 2.0f);
        angle = (reverse ? 1.0f - progress : progress) * TAU;
        if (s->calibration_time_s >= cal->sweep_s + cal->hold_s) {
            const float travel = fabsf(s->calibration_motion) * c->pole_pairs;
            if (!isfinite(travel) || travel < cal->travel_min_rad || travel > cal->travel_max_rad) {
                s->calibration_error = 1u;
                drive_trip(s, FAULT_CALIBRATION_TRAVEL | FAULT_CALIBRATION, out);
                return;
            }
            const float motor_direction = s->calibration_motion * direction > 0 ? 1.0f : -1.0f;
            if (s->calibration_cycles == 0)
                s->encoder_direction = motor_direction;
            else if (s->encoder_direction != motor_direction) {
                s->calibration_error = 2u;
                drive_trip(s, FAULT_CALIBRATION_DIRECTION | FAULT_CALIBRATION, out);
                return;
            }
            const float sample =
                remainderf(motor_direction * f->motor_angle_rad * c->pole_pairs - angle, TAU);
            if (s->calibration_cycles == 0)
                s->calibration_reference = sample;
            if (s->calibration_cycles == poles)
                s->calibration_reverse_reference = sample;
            const float reference =
                reverse ? s->calibration_reverse_reference : s->calibration_reference;
            if (fabsf(remainderf(sample - reference, TAU)) > cal->repeat_tolerance_rad ||
                (reverse && fabsf(remainderf(sample - s->calibration_reference, TAU)) >
                                cal->reverse_tolerance_rad)) {
                s->calibration_error = 3u;
                drive_trip(s, FAULT_CALIBRATION_ANGLE | FAULT_CALIBRATION, out);
                return;
            }
            s->calibration_sin_sum += sin((double)sample);
            s->calibration_cos_sum += cos((double)sample);
            const float expected_output = fabsf(s->calibration_motion) / c->ratio;
            const float output_travel = fabsf(s->calibration_output_motion);
            const float output_direction =
                s->calibration_output_motion * direction > 0 ? 1.0f : -1.0f;
            const bool output_ok = s->calibration_output_valid && isfinite(output_travel) &&
                                   output_travel > 1e-6f &&
                                   output_travel >= expected_output * cal->output_min_ratio &&
                                   output_travel <= expected_output * cal->output_max_ratio;
            if (s->calibration_cycles == 0) {
                s->output_direction_ready = output_ok;
                s->output_encoder_direction = output_direction;
            } else
                s->output_direction_ready = s->output_direction_ready && output_ok &&
                                            s->output_encoder_direction == output_direction;
#if ABD_ENABLE_SPEED
            if (c->speed_output_axis && !s->output_direction_ready) {
                s->calibration_error = 4u;
                drive_trip(s, FAULT_CALIBRATION_OUTPUT | FAULT_CALIBRATION, out);
                return;
            }
#endif
            ++s->calibration_cycles;
            if (s->calibration_cycles == total) {
                const double length = s->calibration_sin_sum * s->calibration_sin_sum +
                                      s->calibration_cos_sum * s->calibration_cos_sum;
                if (!isfinite((float)length) || length < (double)cal->coherence_min *
                                                             cal->coherence_min * (double)total *
                                                             (double)total) {
                    s->calibration_error = 5u;
                    drive_trip(s, FAULT_CALIBRATION_COHERENCE | FAULT_CALIBRATION, out);
                    return;
                }
            }
            s->calibration_time_s = 0;
            s->calibration_motion = 0;
            s->calibration_output_motion = 0;
        }
    }
    s->calibration_angle_rad = angle;
    s->calibration_id_a = id_ref;
    drive_finish(s, out);
}
