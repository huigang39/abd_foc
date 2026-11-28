#include "drive_internal.h"
#include <math.h>
#include <string.h>
#define PI 3.14159265358979323846f
#define TAU (2.0f * PI)
static bool fault_enabled(const DriveConfig *c, uint32_t fault) {
    return (c->fault_enabled_mask & fault) != 0;
}
static void phase_window_clear(DriveState *s) {
    s->phase_span = 0.0f;
    s->phase_samples = 0;
    s->phase_elapsed_us = 0;
    s->phase_weight = 0.0;
    memset(s->phase_square, 0, sizeof(s->phase_square));
    memset(s->phase_weighted, 0, sizeof(s->phase_weighted));
    memset(s->phase_sum, 0, sizeof(s->phase_sum));
}
static void phase_restart(DriveState *s) {
    phase_window_clear(s);
    s->phase_have_angle = false;
    s->phase_direction = 0.0f;
    s->phase_suspect_us = 0;
    s->phase_candidate = 0;
}
static void phase_check(DriveState *s, const float phase[3], float angle, uint32_t elapsed,
                        bool running) {
    if (!s->config.phase_loss_enabled || !fault_enabled(&s->config, FAULT_PHASE_LOSS) || !running ||
        !isfinite(angle)) {
        phase_restart(s);
        return;
    }
    if (!s->phase_have_angle) {
        s->phase_previous_angle = angle;
        s->phase_have_angle = true;
        return;
    }
    const float delta = remainderf(angle - s->phase_previous_angle, TAU);
    s->phase_previous_angle = angle;
    if (fabsf(delta) > PI * 0.5f || (fabsf(delta) > 0.0001f && s->phase_direction * delta < 0.0f)) {
        phase_restart(s);
        return;
    }
    if (fabsf(delta) > 0.0001f)
        s->phase_direction = delta > 0.0f ? 1.0f : -1.0f;
    s->phase_span += delta;
    s->phase_elapsed_us += elapsed;
    ++s->phase_samples;
    const double energy =
        (double)phase[0] * phase[0] + (double)phase[1] * phase[1] + (double)phase[2] * phase[2];
    const double weight = energy > 0.0025 ? (double)fabsf(delta) / energy : 0.0;
    s->phase_weight += weight;
    for (unsigned i = 0; i < 3; ++i) {
        s->phase_square[i] += (double)phase[i] * phase[i];
        s->phase_weighted[i] += weight * (double)phase[i] * phase[i];
        s->phase_sum[i] += weight * (double)phase[i];
    }
    if (s->phase_elapsed_us > 10000000u) {
        phase_restart(s);
        return;
    }
    if (fabsf(s->phase_span) < TAU || s->phase_elapsed_us < 10000u || s->phase_samples < 32u)
        return;
    double ac[3], rms[3], maximum = 0.0, total = 0.0;
    for (unsigned i = 0; i < 3; ++i) {
        rms[i] = s->phase_square[i] / s->phase_samples;
        ac[i] = s->phase_weight > 0.0
                    ? fmax(0.0, s->phase_weighted[i] -
                                    s->phase_sum[i] * s->phase_sum[i] / s->phase_weight)
                    : 0.0;
        maximum = fmax(maximum, ac[i]);
        total += s->phase_weighted[i];
    }
    uint32_t candidate = 0;
    if (total >= 0.95 * (double)fabsf(s->phase_span))
        for (unsigned i = 0; i < 3; ++i) {
            const unsigned j = (i + 1u) % 3u, k = (i + 2u) % 3u;
            if (rms[j] >= 0.25 && rms[k] >= 0.25 && ac[i] < 0.09 * maximum &&
                rms[i] < 0.09 * fmin(rms[j], rms[k]))
                candidate |= 1u << i;
        }
    if (candidate && candidate == s->phase_candidate) {
        const uint32_t remaining = s->config.phase_loss_duration_us - s->phase_suspect_us;
        s->phase_suspect_us += s->phase_elapsed_us < remaining ? s->phase_elapsed_us : remaining;
    } else {
        s->phase_candidate = candidate;
        s->phase_suspect_us = 0;
    }
    if (candidate && s->phase_suspect_us >= s->config.phase_loss_duration_us)
        s->phase_loss_active = true;
    phase_window_clear(s);
}

static void temperature_check(DriveState *s, const TemperatureProtection *p, uint32_t bit,
                              float temperature, bool valid) {
    if (!fault_enabled(&s->config, bit)) {
        s->temperature_active &= ~bit;
        s->temperature_warnings &= ~bit;
        return;
    }
    bool active = (s->temperature_active & bit) != 0;
    bool warning = (s->temperature_warnings & bit) != 0;
    temperature_update(p, temperature, valid, &active, &warning);
    s->temperature_active = (s->temperature_active & ~bit) | (active ? bit : 0u);
    s->temperature_warnings = (s->temperature_warnings & ~bit) | (warning ? bit : 0u);
}

void drive_diagnostics(DriveState *s, const DriveMonitor *monitor, uint32_t now,
                       uint32_t elapsed_us) {
    const DriveConfig *c = &s->config;
    const DriveFrame *f = &s->sample.frame;
    const DriveCommand *cmd = &s->command;
    DriveOutput *out = &s->previous_output;
    temperature_check(s, &c->motor_temperature, FAULT_MOTOR_TEMPERATURE,
                      f->motor_temperature_c, f->motor_temperature_valid);
    temperature_check(s, &c->inverter_temperature, FAULT_INVERTER_TEMPERATURE,
                      f->inverter_temperature_c, f->inverter_temperature_valid);
    if (s->reset_pending && !cmd->enable && !cmd->calibrate && !f->hardware_fault &&
        !s->temperature_active) {
        s->reset_pending = false;
        s->faults = 0;
        s->policy_faults = 0;
        s->calibrating = false;
        s->calibration_error = 0;
        s->was_enable = s->was_calibrate = false;
        s->phase_loss_active = false;
        phase_restart(s);
        ++s->reset_sequence;
        ++s->mode_sequence;
#if ABD_ENABLE_SPEED
        observer_reset(&s->observer);
        s->speed_valid = false;
#endif
        drive_off(s, out);
        drive_finish(s, out);
        return;
    }
    uint32_t active = s->temperature_active, latched = 0;
    if (c->motor_temperature.latched) latched |= FAULT_MOTOR_TEMPERATURE;
    if (c->inverter_temperature.latched) latched |= FAULT_INVERTER_TEMPERATURE;
    const float bus_min = monitor->sampled ? monitor->bus_min_v : f->bus_v;
    const float bus_max = monitor->sampled ? monitor->bus_max_v : f->bus_v;
    if (c->bus_protection_enabled && (bus_min < c->bus_min_v || bus_max > c->bus_max_v))
        active |= FAULT_VOLTAGE;
    if (c->phase_current_protection_enabled && monitor->phase_peak_a > c->current.current_limit_a)
        active |= FAULT_CURRENT;
    if (c->offset_fault_enabled && s->sample.offset_fault)
        active |= FAULT_CURRENT_OFFSET;
    phase_check(s, s->sample.phase_a, s->sample.angle_rad, elapsed_us,
                out->gate_enabled && (cmd->enable || cmd->calibrate));
    if (c->phase_loss_enabled && s->phase_loss_active)
        active |= FAULT_PHASE_LOSS;
    if (c->electrical_fault_enabled && c->angle_source == ANGLE_ENCODER &&
        (!s->aligned || !isfinite(s->electrical_offset_rad) ||
         (s->encoder_direction != 1 && s->encoder_direction != -1)))
        active |= FAULT_ELECTRICAL_OFFSET;
    if (c->bus_fault_latched)
        latched |= FAULT_VOLTAGE;
    if (c->current_fault_latched)
        latched |= FAULT_CURRENT;
    if (c->offset_fault_latched)
        latched |= FAULT_CURRENT_OFFSET;
    if (c->phase_loss_latched)
        latched |= FAULT_PHASE_LOSS;
    if (c->electrical_fault_latched)
        latched |= FAULT_ELECTRICAL_OFFSET;
    if (!c->selected_fault_policies)
        latched = UINT32_MAX;
    s->policy_faults = (active | (s->policy_faults & latched)) & c->fault_enabled_mask;
    uint32_t events = s->sample.reset_sequence == s->reset_sequence ? monitor->events : 0;
    if (monitor->sampled &&
        (monitor->adc_min <= c->adc_rail || monitor->adc_max >= 1.0f - c->adc_rail))
        events |= FAULT_ADC;
    if ((cmd->enable || cmd->calibrate) &&
        (!cmd->valid || (c->command_timeout_us &&
                        (uint32_t)(now - cmd->issued_us) > c->command_timeout_us)))
        events |= FAULT_COMMAND;
    if ((cmd->calibrate && !c->calibration_enabled) || (cmd->calibrate && cmd->enable))
        events |= FAULT_COMMAND;
    if (cmd->calibrate || (cmd->enable && c->angle_source == ANGLE_ENCODER))
        events |= drive_encoder_faults(f->motor_valid, f->motor_angle_rad, f->motor_encoder_faults);
    if (cmd->enable && ((!isfinite(cmd->id_a) || !isfinite(cmd->iq_a)) ||
                        (cmd->mode == MODE_SPEED && !isfinite(cmd->speed_rad_s)) ||
                        (c->angle_source == ANGLE_FORCED && !isfinite(cmd->forced_angle_rad))))
        events |= FAULT_NUMERIC;
    if (cmd->enable && cmd->mode != MODE_CURRENT && cmd->mode != MODE_SPEED)
        events |= FAULT_COMMAND;
#if ABD_ENABLE_SPEED
    if (cmd->enable && cmd->mode == MODE_SPEED && c->speed_output_axis)
        events |= drive_encoder_faults(f->output_valid, f->output_angle_rad, f->output_encoder_faults);
#else
    if (cmd->enable && cmd->mode == MODE_SPEED)
        events |= FAULT_COMMAND;
#endif
    s->faults |= events & c->fault_enabled_mask;
    const uint32_t blocking =
        s->faults | (s->policy_faults & ~(cmd->calibrate ? (uint32_t)FAULT_ELECTRICAL_OFFSET : 0u));
    if (blocking) {
        s->calibrating = false;
        drive_off(s, out);
    }
    drive_finish(s, out);
}
