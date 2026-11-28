#include "drive_internal.h"
#include <math.h>
#include <stddef.h>
#include <string.h>

#define PI 3.14159265358979323846f
#define TAU (2.0f * PI)
static bool positive(float value) { return isfinite(value) && value > 0.0f; }


void drive_off(DriveState *s, DriveOutput *out) {
    out->gate_enabled = false;
    out->duty[0] = out->duty[1] = out->duty[2] = 0.5f;
    s->held_iq_a = 0;
#if ABD_ENABLE_SPEED
    speed_reset(&s->speed);
#endif
}
void drive_finish(DriveState *s, DriveOutput *out) {
    out->faults = s->faults | s->policy_faults;
    out->warnings = s->temperature_warnings;
    out->offset_ready = s->sample.output.offset_ready;
    out->alignment_ready = s->aligned;
    out->calibrating = s->calibrating;
    out->calibration_progress = 0;
    const CalibrationConfig *cal = &s->config.calibration;
    const uint32_t cycles = 2u * (uint32_t)s->config.pole_pairs;
    if (s->calibrating || s->calibration_error) {
        const float span = cal->sweep_s + cal->hold_s;
        const float total = cal->start_s + (float)cycles * span + cal->ramp_s;
        const float elapsed =
            cal->start_s + (float)s->calibration_cycles * span + s->calibration_time_s;
        const uint32_t stage = s->calibration_time_s < 0                                ? 1u
                               : s->calibration_cycles == cycles                        ? 4u
                               : s->calibration_cycles < (uint32_t)s->config.pole_pairs ? 2u
                                                                                        : 3u;
        out->calibration_progress = (s->calibration_error << 24) |
                                    ((s->calibration_error ? 6u : stage) << 16) |
                                    (uint32_t)fmaxf(0, fminf(999, elapsed / total * 1000));
    } else if (s->aligned && s->calibration_cycles == cycles && !out->gate_enabled &&
               !out->faults) {
        out->calibration_progress = (5u << 16) | 1000u;
    }
    out->motor_direction = s->encoder_direction;
    out->output_direction = s->output_encoder_direction;
    out->output_direction_ready = s->output_direction_ready;
    s->previous_output = *out;
}

void drive_trip(DriveState *s, uint32_t faults, DriveOutput *out) {
    s->faults |= faults & s->config.fault_enabled_mask;
    s->calibrating = false;
    drive_off(s, out);
    drive_finish(s, out);
}
void drive_timing_fault(DriveState *s, DriveOutput *out) {
    if (s && out && (s->config.fault_enabled_mask & FAULT_TIMING))
        drive_trip(s, FAULT_TIMING, out);
}
bool drive_init(DriveState *s, const DriveConfig *c) {
    if (s == NULL)
        return false;
    memset(s, 0, sizeof(*s));
    s->previous_output.duty[0] = s->previous_output.duty[1] = s->previous_output.duty[2] = 0.5f;
    if (c == NULL || !current_validate_config(&c->current) || !positive(c->pole_pairs) ||
        c->pole_pairs > 65535.0f || floorf(c->pole_pairs) != c->pole_pairs || !positive(c->ratio) ||
        !positive(c->calibration_current_a) ||
        c->calibration_current_a > c->current.current_limit_a ||
        !isfinite(c->adc_offset_tolerance) || c->adc_offset_tolerance < 0.0f ||
        c->adc_offset_tolerance >= 0.5f - c->adc_rail || c->offset_samples == 0 ||
        c->offset_samples > 65536u || c->sample_period_us == 0 || c->sample_period_us > 1000000u ||
        c->current_divider == 0 || c->current_divider > 65536u ||
        ((c->fault_enabled_mask & FAULT_COMMAND) && c->command_timeout_us == 0) ||
        c->command_timeout_us >= 0x80000000u || !isfinite(c->bus_min_v) || c->bus_min_v < 0.0f ||
        !positive(c->bus_max_v) || c->bus_max_v <= c->bus_min_v ||
        modulation_voltage_limit(&c->modulation, 1.0f) <= 0.0f ||
        (c->angle_source != ANGLE_FORCED && c->angle_source != ANGLE_ENCODER) ||
        (c->phase_loss_enabled &&
         (!c->selected_fault_policies || !c->phase_loss_latched || c->phase_loss_duration_us == 0 ||
          c->phase_loss_duration_us > 10000000u)))
        return false;
    if ((c->fault_enabled_mask & ~(uint32_t)FAULT_ALL) || !positive(c->adc_rail) || c->adc_rail >= 0.5f ||
        c->control_interval_limit_us < c->sample_period_us || !c->control_budget_us ||
        c->control_budget_us > c->sample_period_us)
        return false;
    if (((c->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) && !temperature_validate(&c->motor_temperature)) ||
        ((c->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) && !temperature_validate(&c->inverter_temperature)))
        return false;
    if (!calibration_validate(&c->calibration))
        return false;
    for (unsigned i = 0; i < 3; ++i)
        if (!positive(c->adc_current_scale_a[i]))
            return false;
    for (unsigned i = 0; i < TASK_COUNT; ++i)
        if (!c->task_period_us[i] || c->task_period_us[i] >= 0x80000000u)
            return false;
    s->realtime.config = *c;
    s->realtime.sample.output = s->previous_output;
    s->config = *c;
    s->encoder_direction = 1.0f;
    s->output_encoder_direction = 1.0f;
#if ABD_ENABLE_SPEED
    if (!observer_init(&s->observer, &c->speed_observer) || !speed_init(&c->speed, &s->speed))
        return false;
#endif
    s->configured = true;
    return true;
}
bool drive_set_alignment(DriveState *s, float offset, int direction) {
    if (s == NULL || !s->configured || s->previous_output.gate_enabled || !isfinite(offset) ||
        (direction != 1 && direction != -1))
        return false;
    s->electrical_offset_rad = remainderf(offset, TAU);
    s->encoder_direction = (float)direction;
    s->aligned = true;
    s->output_encoder_direction = 1.0f;
    s->output_direction_ready = true;
#if ABD_ENABLE_SPEED
    observer_reset(&s->observer);
    s->speed_valid = false;
    s->previous_output.speed_rad_s = 0.0f;
#endif
    return true;
}
bool drive_restore_alignment(DriveState *s, float offset, float motor_direction,
                             float output_direction, float output_ready) {
    if (!s || !s->configured || s->calibrating || s->previous_output.gate_enabled ||
        (s->faults & ~FAULT_ELECTRICAL_OFFSET) || (s->policy_faults & ~FAULT_ELECTRICAL_OFFSET) ||
        !isfinite(offset) || fabsf(offset) > PI ||
        (motor_direction != 1.0f && motor_direction != -1.0f) ||
        (output_direction != 1.0f && output_direction != -1.0f) ||
        (output_ready != 0.0f && output_ready != 1.0f))
        return false;
#if ABD_ENABLE_SPEED
    if (s->config.speed_output_axis && output_ready != 1.0f)
        return false;
#endif
    if (!drive_set_alignment(s, offset, (int)motor_direction))
        return false;
    s->output_encoder_direction = output_direction;
    s->output_direction_ready = output_ready == 1.0f;
    s->faults &= ~FAULT_ELECTRICAL_OFFSET;
    s->policy_faults &= ~FAULT_ELECTRICAL_OFFSET;
    s->calibration_error = 0;
    s->was_calibrate = false;
    return true;
}

void drive_observe(DriveState *s, const DriveSample *sample) {
    const float speed = s->previous_output.speed_rad_s;
    s->sample = *sample;
    s->previous_output = sample->output;
    s->previous_output.speed_rad_s = speed;
    drive_finish(s, &s->previous_output);
}
