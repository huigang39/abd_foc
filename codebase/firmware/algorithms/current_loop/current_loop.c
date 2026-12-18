#include "current_loop.h"
#include "fault_flags.h"
#include "current_feedback.h"
#include "current_math.h"
#include <math.h>
#include <string.h>

static void off(CurrentLoopState *realtime) {
    realtime->sample.output.gate_enabled = false;
    realtime->sample.output.short_circuit = false;
    realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
        realtime->sample.output.duty[2] = 0.5f;
    current_controller_reset(&realtime->current);
    realtime->sample.flux_observer = (FluxObserverOutput){0};
    realtime->sample.sliding_mode_observer = (SlidingModeObserverOutput){0};
    realtime->observer_voltage_ready = false;
    realtime->observer_blending = false;
    if (realtime->sensorless.elapsed_us || realtime->sensorless.output.error || realtime->sensorless.position_ready)
        realtime->sensorless = (SensorlessState){0};
    if (!(realtime->pending_faults & FAULT_SENSORLESS_CONTROL))
        realtime->sample.sensorless = (SensorlessOutput){0};
    realtime->sample.output.sensorless_error = realtime->sample.sensorless.error;
    realtime->voltage_amplitude_v = 0;
    realtime->voltage_current_limit_v = 0;
    realtime->sound = (HighFrequencyInjection){0};
    realtime->sample.sound_amplitude_a = 0;
    realtime->sample.sound_available_a = 0;
    realtime->encoder_feedback = (CurrentAngleFeedback){0};
    realtime->friction.angle_ready = false;
#include "composition/current_observer_reset.inc"
#include "composition/current_sliding_observer_reset.inc"
}

bool current_loop_init(CurrentLoopState *state, const CurrentLoopConfig *config) {
    if (!state)
        return false;
    memset(state, 0, sizeof(*state));
    off(state);
    if (!config || !current_controller_validate(&config->current) ||
        !isfinite(config->pole_pairs) || config->pole_pairs < 1 || config->pole_pairs > 65535 ||
        floorf(config->pole_pairs) != config->pole_pairs ||
        !isfinite(config->adc_offset_tolerance) || config->adc_offset_tolerance < 0 ||
        config->adc_offset_tolerance >= 0.5f || !config->offset_samples ||
        config->offset_samples > 65536u || !config->sample_period_us ||
        config->sample_period_us > 1000000u || !config->current_divider ||
        config->current_divider > 65536u)
        return false;
    for (unsigned i = 0; i < 3; ++i)
        if (!isfinite(config->adc_current_scale_a[i]) || config->adc_current_scale_a[i] <= 0)
            return false;
    state->config = *config;
#include "composition/current_observer_validate.inc"
#include "composition/current_sliding_observer_validate.inc"
    if (config->encoder_calibration_observer > ROTOR_OBSERVER_SLIDING_MODE ||
        (config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX && !config->flux_observer_enabled) ||
        (config->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE && !config->sliding_mode_observer_enabled))
        return false;
    return true;
}

static void invalid(CurrentLoopState *realtime, uint32_t event) {
    realtime->monitor.events |= event;
    const uint8_t reason = realtime->pending_sensorless_reason;
    const uint8_t flags = sensorless_reason(reason)
        ? realtime->config.sensorless_policy[reason - SENSORLESS_LOCK_TIMEOUT] : 0;
    if (event & FAULT_SENSORLESS_CONTROL)
        realtime->monitor.sensorless_reason = reason;
    const uint32_t enabled = sensorless_policy_mask(realtime->config.fault_enabled_mask,
                                                    flags, CAL_POLICY_ENABLED);
    const uint32_t ignored = sensorless_policy_mask(realtime->config.fault_ignore_mask,
                                                    flags, CAL_POLICY_REPORT);
    realtime->pending_faults |= event & enabled & ~ignored &
                                (FAULT_ADC | FAULT_NUMERIC | FAULT_TIMING | FAULT_SENSORLESS_CONTROL |
                                 FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM | FAULT_ENCODER_DEVICE |
                                 FAULT_HARDWARE | FAULT_CURRENT | FAULT_TORQUE_COMMUNICATION |
                                 FAULT_TORQUE_SENSOR | FAULT_CALIBRATION);
    off(realtime);
    const uint32_t active = realtime->pending_faults |
                            (realtime->sample.output.faults & ~ignored);
    if (!(realtime->pending_faults & FAULT_SENSORLESS_CONTROL))
        realtime->pending_sensorless_reason = 0;
    const uint32_t brake = sensorless_policy_mask(realtime->config.fault_brake_mask,
                                                  flags, CAL_POLICY_BRAKE);
    if (fault_requests_brake(active, brake) &&
        !(event & (FAULT_ADC | FAULT_NUMERIC | FAULT_TIMING | FAULT_HARDWARE)) &&
        !realtime->sample.frame.hardware_fault && realtime->sample.output.offset_ready &&
        isfinite(realtime->sample.frame.bus_v) && realtime->sample.frame.bus_v > 0) {
        realtime->sample.output.gate_enabled = realtime->sample.output.short_circuit = true;
        realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
            realtime->sample.output.duty[2] = 0;
    }
}

void current_loop_timing_fault(CurrentLoopState *realtime) {
    if (realtime->config.fault_enabled_mask & FAULT_TIMING)
        invalid(realtime, FAULT_TIMING);
}

static void measure_current(CurrentLoopState *realtime, float angle) {
    const float alpha = (2.0f * realtime->sample.phase_a[0] - realtime->sample.phase_a[1] -
                         realtime->sample.phase_a[2]) /
                        3.0f;
    const float beta =
        (realtime->sample.phase_a[1] - realtime->sample.phase_a[2]) * 0.5773502691896258f;
    float sine, cosine;
    current_sincos(angle, &sine, &cosine);
    realtime->sample.output.id_a = cosine * alpha + sine * beta;
    realtime->sample.output.iq_a = -sine * alpha + cosine * beta;
}

void current_loop_step(CurrentLoopState *realtime,
                       const DriveFrame *sample_frame,
                       const DriveSetpoint *ref) {
    const CurrentLoopConfig *drive_config = &realtime->config;
    const uint32_t action_mask =
        drive_config->fault_enabled_mask & ~drive_config->fault_ignore_mask;
    const DriveOutput previous = realtime->sample.output;
    realtime->sample.frame = *sample_frame;
    if (realtime->sample.parameter_revision != ref->parameter_revision) {
        CurrentLoopConfig *runtime = &realtime->config;
        if (ref->pole_pairs >= 1 && ref->pole_pairs <= 65535 &&
            ref->pole_pairs == floorf(ref->pole_pairs))
            runtime->pole_pairs = ref->pole_pairs;
        if (runtime->flux_observer_enabled)
            runtime->flux_observer.pll_bandwidth_hz = ref->flux_pll_hz;
        if (runtime->sliding_mode_observer_enabled) {
            runtime->sliding_mode_observer.pll_bandwidth_hz = ref->sliding_pll_hz;
            runtime->sliding_mode_observer.gain_v = ref->sliding_gain_v;
        }
        observer_motor_parameters(&ref->current,
                                  runtime->flux_observer_enabled ? &runtime->flux_observer : 0,
                                  runtime->sliding_mode_observer_enabled ? &runtime->sliding_mode_observer : 0);
        realtime->sample.parameter_revision = ref->parameter_revision;
    }
    realtime->sample.output = ref->status;
    position_tracker_update(&realtime->motor_position,
                            sample_frame->motor_angle_rad,
                            sample_frame->motor_valid);
    position_tracker_update(&realtime->output_position,
                            sample_frame->output_angle_rad,
                            sample_frame->output_valid);
    realtime->sample.motor_position_rad =
        position_tracker_radians(&realtime->motor_position, ref->encoder_direction);
    realtime->sample.output_position_rad =
        position_tracker_radians(&realtime->output_position, ref->status.output_direction);
    realtime->sample.output.motor_position_rad = (float)realtime->sample.motor_position_rad;
    realtime->sample.output.output_position_rad = (float)realtime->sample.output_position_rad;
    realtime->sample.output.motor_position_valid = realtime->motor_position.valid;
    realtime->sample.output.output_position_valid =
        realtime->output_position.valid && ref->status.output_direction_ready;
    memcpy(realtime->sample.output.duty, previous.duty, sizeof(previous.duty));
    realtime->sample.output.gate_enabled = previous.gate_enabled;
    realtime->sample.output.id_a = previous.id_a;
    realtime->sample.output.iq_a = previous.iq_a;
    if (ref->reset_sequence != realtime->reset_sequence) {
        realtime->reset_sequence = ref->reset_sequence;
        realtime->monitor = (DriveMonitor){0};
        realtime->have_time = false;
        realtime->pending_faults = 0;
        realtime->pending_sensorless_reason = 0;
        realtime->divider_count = 0;
        realtime->current_dt_s = 0;
        if (realtime->offset_count < drive_config->offset_samples) {
            realtime->offset_count = 0;
            memset(realtime->offset_sum, 0, sizeof(realtime->offset_sum));
        }
        off(realtime);
    }
    if (ref->capture_offset && !realtime->capture_requested) {
        realtime->offset_count = 0;
        memset(realtime->offset_sum, 0, sizeof(realtime->offset_sum));
        realtime->offset_fault = false;
        realtime->divider_count = 0;
        realtime->current_dt_s = 0;
        off(realtime);
    }
    realtime->capture_requested = ref->capture_offset;
    realtime->sample.reset_sequence = realtime->reset_sequence;
    realtime->sample.output.offset_ready = realtime->offset_count >= drive_config->offset_samples;
    const uint32_t elapsed = realtime->have_time ? sample_frame->now_us - realtime->previous_us
                                                 : drive_config->sample_period_us;
    realtime->previous_us = sample_frame->now_us;
    realtime->have_time = true;
    realtime->sample.elapsed_us = elapsed;
    const uint32_t control_elapsed = elapsed >= drive_config->sample_period_us / 2 &&
        elapsed <= drive_config->sample_period_us + drive_config->sample_period_us / 2
        ? drive_config->sample_period_us : elapsed;
    if (ref->mode_sequence != realtime->mode_sequence) {
        realtime->mode_sequence = ref->mode_sequence;
        realtime->forced_angle_rad = 0;
        realtime->have_ref_angle = false;
        off(realtime);
    }
    DriveMonitor *diagnostic_monitor = &realtime->monitor;
    if (!diagnostic_monitor->sampled) {
        diagnostic_monitor->bus_min_v = diagnostic_monitor->bus_max_v = sample_frame->bus_v;
        diagnostic_monitor->adc_min = 1.0f;
        diagnostic_monitor->adc_max = 0.0f;
        diagnostic_monitor->phase_peak_a = 0.0f;
        diagnostic_monitor->sampled = true;
    }
    diagnostic_monitor->bus_min_v = fminf(diagnostic_monitor->bus_min_v, sample_frame->bus_v);
    diagnostic_monitor->bus_max_v = fmaxf(diagnostic_monitor->bus_max_v, sample_frame->bus_v);
    diagnostic_monitor->events |= sample_frame->source_faults;
    uint32_t encoder_faults = 0;
    if (ref->enabled && !ref->sensorless && (!ref->forced || (ref->status.calibrating && !ref->encoder_calibration)))
        encoder_faults |= fault_encoder_flags(sample_frame->motor_valid,
                                              sample_frame->motor_angle_rad,
                                              sample_frame->motor_encoder_faults);
    if (ref->enabled && !ref->sensorless && ref->output_feedback_required)
        encoder_faults |= fault_encoder_flags(sample_frame->output_valid,
                                              sample_frame->output_angle_rad,
                                              sample_frame->output_encoder_faults);
    diagnostic_monitor->events |= encoder_faults;
    if (encoder_faults & action_mask) {
        invalid(realtime, encoder_faults);
        return;
    }
    if (sample_frame->hardware_fault)
        diagnostic_monitor->events |= FAULT_HARDWARE;
    for (unsigned i = 0; i < 3; ++i) {
        diagnostic_monitor->adc_min =
            fminf(diagnostic_monitor->adc_min, sample_frame->phase_adc[i]);
        diagnostic_monitor->adc_max =
            fmaxf(diagnostic_monitor->adc_max, sample_frame->phase_adc[i]);
        if (!isfinite(sample_frame->phase_adc[i])) {
            invalid(realtime, FAULT_ADC);
            return;
        }
    }
    if (!isfinite(sample_frame->bus_v) || sample_frame->bus_v <= 0) {
        invalid(realtime, FAULT_VOLTAGE);
        return;
    }
    if (!elapsed || elapsed >= 0x80000000u ||
        ((drive_config->fault_enabled_mask & FAULT_TIMING) &&
         elapsed > drive_config->control_interval_limit_us)) {
        invalid(realtime, FAULT_TIMING);
        return;
    }
    if (sample_frame->source_faults & action_mask) {
        invalid(realtime, sample_frame->source_faults & action_mask);
        return;
    }
    if (sample_frame->hardware_fault) {
        off(realtime);
        return;
    }
    if (((action_mask & FAULT_MOTOR_TEMPERATURE) &&
         (!sample_frame->motor_temperature_valid ||
          !isfinite(sample_frame->motor_temperature_c))) ||
        ((action_mask & FAULT_INVERTER_TEMPERATURE) &&
         (!sample_frame->inverter_temperature_valid ||
          !isfinite(sample_frame->inverter_temperature_c)))) {
        off(realtime);
        return;
    }
    if (realtime->pending_faults) {
        invalid(realtime, realtime->pending_faults);
        return;
    }
    if (realtime->offset_count < drive_config->offset_samples) {
        for (unsigned i = 0; i < 3; ++i)
            realtime->offset_sum[i] += (double)sample_frame->phase_adc[i];
        if (++realtime->offset_count == drive_config->offset_samples) {
            bool invalid_offset = false;
            for (unsigned i = 0; i < 3; ++i) {
                realtime->offset[i] =
                    (float)(realtime->offset_sum[i] / drive_config->offset_samples);
                invalid_offset |=
                    fabsf(realtime->offset[i] - 0.5f) > drive_config->adc_offset_tolerance;
            }
            realtime->offset_fault = invalid_offset && drive_config->offset_fault_enabled &&
                                     (drive_config->fault_enabled_mask & FAULT_CURRENT_OFFSET);
            if (realtime->offset_fault) {
                realtime->offset_count = 0;
                memset(realtime->offset_sum, 0, sizeof(realtime->offset_sum));
            }
        }
        memcpy(realtime->sample.offset, realtime->offset, sizeof(realtime->offset));
        realtime->sample.offset_fault = realtime->offset_fault;
        realtime->sample.output.offset_ready =
            realtime->offset_count >= drive_config->offset_samples;
        off(realtime);
        return;
    }
    for (unsigned i = 0; i < 3; ++i) {
        const float phase = (sample_frame->phase_adc[i] - realtime->offset[i]) *
                            drive_config->adc_current_scale_a[i];
        realtime->sample.phase_a[i] = phase;
        diagnostic_monitor->phase_peak_a = fmaxf(diagnostic_monitor->phase_peak_a, fabsf(phase));
        if (!isfinite(phase)) {
            invalid(realtime, FAULT_NUMERIC);
            return;
        }
    }
#include "composition/current_observer_step.inc"
#include "composition/current_sliding_observer_step.inc"
    if (ref->enabled && (drive_config->flux_observer_enabled || drive_config->sliding_mode_observer_enabled)) {
        realtime->observer_bus_v = sample_frame->bus_v;
        realtime->observer_voltage_ready = true;
    }
    const RotorObserverFeedback observed_feedback = current_loop_observer_feedback(
        &realtime->sample, drive_config->encoder_calibration_observer);
    realtime->current_dt_s += (float)control_elapsed * 1e-6f;
    /* Check each phase sample, including those between controller updates.
     * The Clarke vector has the same norm as Id/Iq. Keep the gate off until
     * the slower calibration task has seen the trip and left this workflow. */
    FrictionCurrentMonitor *friction = &realtime->friction;
    if (!ref->friction_calibration) {
        realtime->sample.friction_overcurrent = false;
        friction->tracking = false;
    } else if (ref->enabled && !realtime->sample.friction_overcurrent) {
        const float *phase = realtime->sample.phase_a;
        const float alpha = (2 * phase[0] - phase[1] - phase[2]) / 3;
        const float beta = (phase[1] - phase[2]) * 0.5773502691896258f;
        const float limit = ref->current.current_limit_a;
        const float squared = alpha * alpha + beta * beta;
        if (!friction->tracking) {
            friction->count = 0;
            friction->peak_squared_a = 0;
            friction->speed_rad_s = ref->electrical_speed_rad_s;
            friction->tracking = true;
        }
        /* The slow S-curve needs no PWM-rate speed changes. Reject encoder
         * timing ripple in voltage feedforward only, never in current checks. */
        friction->speed_rad_s += (float)control_elapsed / (8000.f + control_elapsed) *
            (ref->electrical_speed_rad_s - friction->speed_rad_s);
        friction->peak_squared_a = fmaxf(friction->peak_squared_a, squared);
        friction->samples[friction->count++ % FRICTION_HISTORY] = (FrictionCurrentSample){
            sample_frame->now_us, sample_frame->motor_sample_us, alpha, beta, ref->iq_a,
            sample_frame->motor_angle_rad, ref->electrical_speed_rad_s, friction->speed_rad_s,
            previous.duty[0], previous.duty[1], previous.duty[2], sample_frame->bus_v};
        if (!(limit > 0 && squared <= limit * limit))
            realtime->sample.friction_overcurrent = true;
    }
    if (!ref->enabled || realtime->sample.friction_overcurrent) {
        const float angle = ref->forced
                                ? ref->angle_rad + realtime->forced_angle_rad
                                : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                    ref->encoder_direction,
                                                                    drive_config->pole_pairs,
                                                                    ref->electrical_offset_rad);
        if (isfinite(angle))
            measure_current(realtime, angle);
        realtime->divider_count = 0;
        realtime->current_dt_s = 0;
        off(realtime);
#include "composition/current_sensorless_prepare.inc"
        return;
    }
    if (!isfinite(ref->observer_blend) || ref->observer_blend < 0 || ref->observer_blend > 1) {
        invalid(realtime, FAULT_NUMERIC);
        return;
    }
    if (ref->observer_blend > 0 &&
        (!drive_config->encoder_calibration_observer || !ref->forced ||
         !ref->encoder_calibration || ref->voltage_mode ||
         ref->short_circuit)) {
        invalid(realtime, FAULT_CALIBRATION);
        return;
    }
    if (ref->observer_blend > 0 && !observed_feedback.valid) {
        realtime->pending_sensorless_reason = SENSORLESS_LOCK_LOST;
        invalid(realtime, FAULT_SENSORLESS_CONTROL);
        return;
    }
    if (++realtime->divider_count < drive_config->current_divider)
        return;
    realtime->divider_count = 0;
    realtime->sample.sound_amplitude_a = 0;
    realtime->sample.sound_available_a = 0;
    const float dt = realtime->current_dt_s;
    realtime->current_dt_s = 0;
    if (!realtime->have_ref_angle || ref->angle_rad != realtime->last_ref_angle_rad) {
        realtime->last_ref_angle_rad = ref->angle_rad;
        realtime->have_ref_angle = true;
        realtime->forced_angle_rad = 0;
    } else {
        realtime->forced_angle_rad = current_wrap_angle(
            realtime->forced_angle_rad + ref->electrical_speed_rad_s * dt);
    }
    const float forced_angle = ref->angle_rad + realtime->forced_angle_rad;
    float angle = ref->sensorless ? realtime->sensorless.output.angle_rad : ref->forced
                            ? forced_angle
                            : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                ref->encoder_direction,
                                                                drive_config->pole_pairs,
                                                                ref->electrical_offset_rad);
    realtime->sample.forced_angle_rad = forced_angle;
    float id_a = ref->id_a, iq_a = ref->iq_a;
    float sensorless_alpha_v = 0, sensorless_beta_v = 0;
    float filtered_phase_a[3];
    const float *controller_phase_a = realtime->sample.phase_a;
    (void)filtered_phase_a;
#include "composition/current_sensorless_step.inc"
    if (ref->observer_blend > 0) {
        const float observed = observed_feedback.angle_rad;
        const float blend = ref->observer_blend;
        const float phase = current_wrap_angle(observed - forced_angle);
        realtime->observer_phase_delta = realtime->observer_blending
            ? realtime->observer_phase_delta + current_wrap_angle(
                phase - realtime->observer_phase_delta) : phase;
        realtime->observer_blending = true;
        angle = blend >= 1 ? observed : forced_angle + blend * realtime->observer_phase_delta;
        if (blend >= 1) {
            id_a = 0;
            iq_a = ref->iq_a;
        } else {
            float forced_sine, forced_cosine, observer_sine, observer_cosine;
            current_sincos(forced_angle - angle, &forced_sine, &forced_cosine);
            current_sincos(observed - angle, &observer_sine, &observer_cosine);
            id_a = (1 - blend) * ref->id_a * forced_cosine -
                   blend * ref->iq_a * observer_sine;
            iq_a = (1 - blend) * ref->id_a * forced_sine +
                   blend * ref->iq_a * observer_cosine;
        }
    } else
        realtime->observer_blending = false;
    if (!ref->forced && !ref->sensorless && !isfinite(sample_frame->motor_angle_rad)) {
        invalid(realtime, FAULT_ENCODER_CHECKSUM);
        return;
    }
    if (!ref->forced && !ref->sensorless &&
        !current_feedback_predict(&realtime->encoder_feedback, angle,
                                   sample_frame->motor_sample_us, sample_frame->now_us, &angle)) {
        invalid(realtime, FAULT_ENCODER_CHECKSUM);
        return;
    }
    if (ref->friction_calibration) {
        /* Transport jitter can move an encoder update by a PWM period.
         * Propagate the electrical angle continuously and correct the wrapped
         * phase error, rather than low-pass filtering a rotating angle. */
        const float omega = friction->speed_rad_s;
        const float age = (sample_frame->now_us - sample_frame->motor_sample_us) * 1e-6f;
        const float observed = realtime->encoder_feedback.angle_rad + omega * age;
        if (friction->angle_ready) {
            const float predicted = friction->angle_rad + omega * dt;
            const float error = current_wrap_angle(observed - predicted);
            angle = current_wrap_angle(predicted + dt / (.0012f + dt) * error);
        } else {
            angle = current_wrap_angle(observed);
            friction->angle_ready = true;
        }
        friction->angle_rad = angle;
    }
    realtime->sample.angle_rad = angle;
    CurrentControllerOutput current;
    if (ref->voltage_mode || ref->short_circuit) {
        current_controller_reset(&realtime->current);
        measure_current(realtime, angle);
        if (!isfinite(angle) || !isfinite(ref->voltage_v) || ref->voltage_v < 0) {
            invalid(realtime, FAULT_NUMERIC);
            return;
        }
        if (drive_config->phase_current_protection_enabled && (action_mask & FAULT_CURRENT) &&
            diagnostic_monitor->phase_peak_a > ref->current.current_limit_a) {
            invalid(realtime, FAULT_CURRENT);
            return;
        }
        if (ref->short_circuit) {
            realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
                realtime->sample.output.duty[2] = 0;
        } else {
            const float requested_voltage = fminf(
                ref->voltage_v, modulation_voltage_limit(&ref->modulation, sample_frame->bus_v));
            const float magnitude = hypotf(realtime->sample.output.id_a, realtime->sample.output.iq_a);
            const float limit = 0.8f * ref->current.current_limit_a;
            const float excess = magnitude - limit;
            const float gain = fmaxf(ref->current.ki, ref->current.kp_d);
            realtime->voltage_amplitude_v = fminf(requested_voltage, fmaxf(0,
                realtime->voltage_amplitude_v + gain * limit * dt));
            realtime->voltage_current_limit_v = fminf(sample_frame->bus_v, fmaxf(0,
                realtime->voltage_current_limit_v + gain * excess * dt));
            const float voltage = realtime->voltage_amplitude_v;
            const float correction = magnitude > 1e-6f
                ? (realtime->voltage_current_limit_v +
                   ref->current.kp_d * fmaxf(0, excess)) / magnitude : 0;
            const float alpha_a = (2 * realtime->sample.phase_a[0] -
                realtime->sample.phase_a[1] - realtime->sample.phase_a[2]) / 3;
            const float beta_a = (realtime->sample.phase_a[1] - realtime->sample.phase_a[2]) *
                                 0.5773502691896258f;
            if (!modulation_step(&ref->modulation,
                                 voltage * cosf(angle) - correction * alpha_a,
                                 voltage * sinf(angle) - correction * beta_a,
                                 sample_frame->bus_v,
                                 realtime->sample.output.duty)) {
                invalid(realtime, FAULT_NUMERIC);
                return;
            }
        }
        realtime->sample.output.short_circuit = ref->short_circuit;
        realtime->sample.output.gate_enabled = true;
        return;
    }
    realtime->voltage_amplitude_v = 0;
    realtime->voltage_current_limit_v = 0;
    const float voltage_limit = modulation_voltage_limit(&ref->modulation, sample_frame->bus_v);
#include "composition/current_sound_step.inc"
    const float electrical_speed = ref->friction_calibration ? friction->speed_rad_s
        : ref->forced ? ref->electrical_speed_rad_s
        : ref->sensorless ? realtime->sensorless.output.speed_rad_s
                          : realtime->encoder_feedback.speed_rad_s;
    const bool controlled = current_controller_step_with_speed(
        &ref->current, &realtime->current, controller_phase_a, angle, electrical_speed,
        id_a, iq_a, voltage_limit, dt, &current);
    if (!controlled ||
        !modulation_step(&ref->modulation,
                         current.alpha_v + sensorless_alpha_v,
                         current.beta_v + sensorless_beta_v,
                         sample_frame->bus_v,
                         realtime->sample.output.duty)) {
        invalid(realtime, FAULT_NUMERIC);
        return;
    }
    if (ref->friction_calibration)
        realtime->sample.modulation_fraction = voltage_limit > 1 ?
            hypotf(current.alpha_v, current.beta_v) / voltage_limit : INFINITY;
    realtime->sample.output.id_a = current.id_a;
    realtime->sample.output.iq_a = current.iq_a;
    realtime->sample.output.gate_enabled = true;
}
