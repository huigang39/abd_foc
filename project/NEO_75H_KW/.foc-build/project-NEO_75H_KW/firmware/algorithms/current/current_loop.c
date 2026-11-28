#include "drive_internal.h"
#include <math.h>
#include <string.h>

static void off(DriveRealtime *s) {
    s->sample.output.gate_enabled = false;
    s->sample.output.duty[0] = s->sample.output.duty[1] = s->sample.output.duty[2] = 0.5f;
    current_reset(&s->current);
}
static void invalid(DriveRealtime *s, uint32_t event) {
    s->monitor.events |= event;
    s->pending_faults |=
        event & s->config.fault_enabled_mask &
        (FAULT_ADC | FAULT_NUMERIC | FAULT_TIMING | FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM | FAULT_HARDWARE);
    off(s);
}
void drive_current_timing_fault(DriveRealtime *s) {
    if (s->config.fault_enabled_mask & FAULT_TIMING)
        invalid(s, FAULT_TIMING);
}
void drive_current_step(DriveRealtime *s, const DriveFrame *f, const DriveSetpoint *ref) {
    const DriveConfig *c = &s->config;
    const DriveOutput previous = s->sample.output;
    s->sample.frame = *f;
    s->sample.parameter_revision = ref->parameter_revision;
    s->sample.output = ref->status;
    memcpy(s->sample.output.duty, previous.duty, sizeof(previous.duty));
    s->sample.output.gate_enabled = previous.gate_enabled;
    s->sample.output.id_a = previous.id_a;
    s->sample.output.iq_a = previous.iq_a;
    if (ref->reset_sequence != s->reset_sequence) {
        s->reset_sequence = ref->reset_sequence;
        s->monitor = (DriveMonitor){0};
        s->have_time = false;
        s->pending_faults = 0;
        s->divider_count = 0;
        s->current_dt_s = 0;
        if (s->offset_count < c->offset_samples) {
            s->offset_count = 0;
            memset(s->offset_sum, 0, sizeof(s->offset_sum));
        }
        off(s);
    }
    s->sample.reset_sequence = s->reset_sequence;
    s->sample.output.offset_ready = s->offset_count >= c->offset_samples;
    const uint32_t elapsed = s->have_time ? f->now_us - s->previous_us : c->sample_period_us;
    s->previous_us = f->now_us;
    s->have_time = true;
    s->sample.elapsed_us = elapsed;
    if (ref->mode_sequence != s->mode_sequence) {
        s->mode_sequence = ref->mode_sequence;
        off(s);
    }
    DriveMonitor *m = &s->monitor;
    if (!m->sampled) {
        m->bus_min_v = m->bus_max_v = f->bus_v;
        m->adc_min = 1.0f;
        m->adc_max = 0.0f;
        m->phase_peak_a = 0.0f;
        m->sampled = true;
    }
    m->bus_min_v = fminf(m->bus_min_v, f->bus_v);
    m->bus_max_v = fmaxf(m->bus_max_v, f->bus_v);
    m->events |= f->source_faults;
    uint32_t encoder_faults = 0;
    if (ref->enabled && (!ref->forced || ref->status.calibrating))
        encoder_faults |= drive_encoder_faults(f->motor_valid, f->motor_angle_rad, f->motor_encoder_faults);
    if (ref->enabled && ref->output_feedback_required)
        encoder_faults |= drive_encoder_faults(f->output_valid, f->output_angle_rad, f->output_encoder_faults);
    m->events |= encoder_faults;
    if (encoder_faults & c->fault_enabled_mask) {
        invalid(s, encoder_faults);
        return;
    }
    if (f->hardware_fault)
        m->events |= FAULT_HARDWARE;
    for (unsigned i = 0; i < 3; ++i) {
        m->adc_min = fminf(m->adc_min, f->phase_adc[i]);
        m->adc_max = fmaxf(m->adc_max, f->phase_adc[i]);
        if (!isfinite(f->phase_adc[i])) {
            invalid(s, FAULT_ADC);
            return;
        }
    }
    if (!isfinite(f->bus_v) || f->bus_v <= 0) {
        invalid(s, FAULT_VOLTAGE);
        return;
    }
    if (!elapsed || elapsed >= 0x80000000u ||
        ((c->fault_enabled_mask & FAULT_TIMING) && elapsed > c->control_interval_limit_us)) {
        invalid(s, FAULT_TIMING);
        return;
    }
    if (f->source_faults & c->fault_enabled_mask) {
        off(s);
        return;
    }
    if (f->hardware_fault && (c->fault_enabled_mask & FAULT_HARDWARE)) {
        off(s);
        return;
    }
    if (((c->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) &&
         (!f->motor_temperature_valid || !isfinite(f->motor_temperature_c))) ||
        ((c->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) &&
         (!f->inverter_temperature_valid || !isfinite(f->inverter_temperature_c)))) {
        off(s);
        return;
    }
    if (s->pending_faults) {
        off(s);
        return;
    }
    if (s->offset_count < c->offset_samples) {
        for (unsigned i = 0; i < 3; ++i)
            s->offset_sum[i] += (double)f->phase_adc[i];
        if (++s->offset_count == c->offset_samples) {
            bool invalid_offset = false;
            for (unsigned i = 0; i < 3; ++i) {
                s->offset[i] = (float)(s->offset_sum[i] / c->offset_samples);
                invalid_offset |= fabsf(s->offset[i] - 0.5f) > c->adc_offset_tolerance;
            }
            s->offset_fault = invalid_offset && c->offset_fault_enabled &&
                              (c->fault_enabled_mask & FAULT_CURRENT_OFFSET);
            if (s->offset_fault) {
                s->offset_count = 0;
                memset(s->offset_sum, 0, sizeof(s->offset_sum));
            }
        }
        memcpy(s->sample.offset, s->offset, sizeof(s->offset));
        s->sample.offset_fault = s->offset_fault;
        s->sample.output.offset_ready = s->offset_count >= c->offset_samples;
        off(s);
        return;
    }
    for (unsigned i = 0; i < 3; ++i) {
        const float phase = (f->phase_adc[i] - s->offset[i]) * c->adc_current_scale_a[i];
        s->sample.phase_a[i] = phase;
        m->phase_peak_a = fmaxf(m->phase_peak_a, fabsf(phase));
        if (!isfinite(phase)) {
            invalid(s, FAULT_NUMERIC);
            return;
        }
    }
    s->current_dt_s += (float)elapsed * 1e-6f;
    if (!ref->enabled) {
        s->divider_count = 0;
        s->current_dt_s = 0;
        off(s);
        return;
    }
    if (++s->divider_count < c->current_divider)
        return;
    s->divider_count = 0;
    const float dt = s->current_dt_s;
    s->current_dt_s = 0;
    const float angle =
        ref->forced ? ref->angle_rad
                    : feedback_electrical_angle(f->motor_angle_rad, ref->encoder_direction,
                                                c->pole_pairs, ref->electrical_offset_rad);
    s->sample.angle_rad = angle;
    if (!ref->forced && !isfinite(f->motor_angle_rad)) {
        invalid(s, FAULT_ENCODER_CHECKSUM);
        return;
    }
    CurrentOutput current;
    if (!current_step(&ref->current, &s->current, s->sample.phase_a, angle, ref->id_a, ref->iq_a,
                      modulation_voltage_limit(&ref->modulation, f->bus_v), dt, &current) ||
        !modulation_step(&ref->modulation, current.alpha_v, current.beta_v, f->bus_v,
                         s->sample.output.duty)) {
        invalid(s, FAULT_NUMERIC);
        return;
    }
    s->sample.output.id_a = current.id_a;
    s->sample.output.iq_a = current.iq_a;
    s->sample.output.gate_enabled = true;
}
