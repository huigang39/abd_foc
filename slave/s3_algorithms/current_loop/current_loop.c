#include "current_loop.h"
#include "fault_bits.h"
#include "current_feedback.h"
#include "angle_math.h"
#include "profiler.h"
#include "event_log.h"
#include <math.h>
#include <string.h>

FAST_FUNC static void off(CurrentLoopState *realtime) {
    realtime->sample.output.gate_enabled = false;
    realtime->sample.output.short_circuit = false;
    realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
        realtime->sample.output.duty[2] = 0.5f;
    current_controller_reset(&realtime->current);
    realtime->sample.flux_observer = (FluxObserverOutput){0};
    realtime->sample.sliding_mode_observer = (SlidingModeObserverOutput){0};
    realtime->observer_voltage_ready = false;
    realtime->observer_cmd_lpf_valid = false;
    realtime->observer_cmd_lpf_alpha_v = 0;
    realtime->observer_cmd_lpf_beta_v = 0;
    realtime->observer_v_dc_alpha_v = 0;
    realtime->observer_v_dc_beta_v = 0;
    realtime->observer_dt_comp_alpha_v = 0;
    realtime->observer_dt_comp_beta_v = 0;
    realtime->observer_v_err_alpha_v = 0;
    realtime->observer_v_err_beta_v = 0;
    realtime->observer_blending = false;
    if (realtime->sensorless.elapsed_us || realtime->sensorless.output.error ||
        realtime->sensorless.position_ready)
        sensorless_drive_reset(&realtime->sensorless);
    if (!(realtime->pending_faults & FAULT_SENSORLESS_CONTROL)) {
        realtime->sample.sensorless = (SensorlessOutput){0};
        realtime->sample.output.sensorless_stage = 0;
    }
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
        config->adc_offset_tolerance >= 0.5f || !isfinite(config->adc_rail) ||
        config->adc_rail < 0.0f || config->adc_rail >= 0.5f || !config->offset_samples ||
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
        (config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX &&
         !config->flux_observer_enabled) ||
        (config->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE &&
         !config->sliding_mode_observer_enabled))
        return false;
    return true;
}

static void invalid(CurrentLoopState *realtime, uint32_t event) {
    const uint32_t newly_added = event & ~realtime->monitor.events;
    if (newly_added)
        event_log_record_isr((uint8_t)EVENT_KIND_ISR_FAULT,
                             (uint8_t)EVENT_LEVEL_ERROR,
                             realtime->pending_sensorless_reason,
                             realtime->sample.frame.now_us,
                             newly_added,
                             realtime->pending_faults |
                                 (realtime->sample.output.gate_enabled ? 0x80000000u : 0u));
    realtime->monitor.events |= event;
    const uint8_t reason = realtime->pending_sensorless_reason;
    const uint8_t flags = sensorless_reason(reason)
                              ? realtime->config.sensorless_policy[reason - SENSORLESS_LOCK_TIMEOUT]
                              : 0;
    if (event & FAULT_SENSORLESS_CONTROL)
        realtime->monitor.sensorless_reason = reason;
    const uint32_t enabled =
        sensorless_policy_mask(realtime->config.fault_enabled_mask, flags, CAL_POLICY_ENABLED);
    const uint32_t suppressed = sensorless_policy_mask(
        realtime->config.fault_warning_mask, flags, CAL_POLICY_WARNING | CAL_POLICY_SILENT);
    const uint32_t stopping = event & enabled & ~suppressed;
    realtime->pending_faults |=
        stopping & (FAULT_ADC | FAULT_NUMERIC | FAULT_TIMING | FAULT_SENSORLESS_CONTROL |
                    FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM | FAULT_ENCODER_DEVICE |
                    FAULT_HARDWARE | FAULT_OVERVOLTAGE | FAULT_UNDERVOLTAGE | FAULT_CURRENT |
                    FAULT_TORQUE_COMMUNICATION | FAULT_CALIBRATION);
    if (stopping || (event & (FAULT_NUMERIC | FAULT_ADC)) || realtime->pending_faults)
        off(realtime);
    const uint32_t active =
        realtime->pending_faults | (realtime->sample.output.faults & ~suppressed);
    if (!(realtime->pending_faults & FAULT_SENSORLESS_CONTROL))
        realtime->pending_sensorless_reason = 0;
    const uint32_t brake =
        sensorless_policy_mask(realtime->config.fault_brake_mask, flags, CAL_POLICY_BRAKE);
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

FAST_FUNC static void
measure_current(CurrentLoopState *realtime, CurrentVector phase, float sine, float cosine) {
    realtime->sample.output.id_a = cosine * phase.alpha_a + sine * phase.beta_a;
    realtime->sample.output.iq_a = -sine * phase.alpha_a + cosine * phase.beta_a;
}

FAST_FUNC static void
deadtime_voltage(CurrentVector current, float voltage, float *alpha_v, float *beta_v) {
    static const float inverse_band = 1.0f / 0.45f;
    const float a = current.alpha_a;
    const float half_a = -0.5f * a;
    const float b_term = 0.8660254037844386f * current.beta_a;
    const float c0 = voltage * fmaxf(-1.0f, fminf(1.0f, a * inverse_band));
    const float c1 = voltage * fmaxf(-1.0f, fminf(1.0f, (half_a + b_term) * inverse_band));
    const float c2 = voltage * fmaxf(-1.0f, fminf(1.0f, (half_a - b_term) * inverse_band));
    *alpha_v = (2.0f * c0 - c1 - c2) * 0.3333333432674408f;
    *beta_v = (c1 - c2) * 0.5773502691896258f;
}

FAST_FUNC static RotorObserverSource active_rotor_observer(const CurrentLoopConfig *config,
                                                           const DriveSetpoint *ref) {
    if (ref->encoder_calibration)
        return config->encoder_calibration_observer;
    if (ref->sensorless_config.source)
        return (RotorObserverSource)ref->sensorless_config.source;
    if (config->flux_observer_enabled && !config->sliding_mode_observer_enabled)
        return ROTOR_OBSERVER_FLUX;
    if (config->sliding_mode_observer_enabled && !config->flux_observer_enabled)
        return ROTOR_OBSERVER_SLIDING_MODE;
    return ROTOR_OBSERVER_NONE;
}

FAST_FUNC static void current_loop_step_body(CurrentLoopState *realtime,
                                             const DriveFrame *sample_frame,
                                             const DriveSetpoint *ref) {
    const CurrentLoopConfig *drive_config = &realtime->config;
    const uint32_t action_mask =
        drive_config->fault_enabled_mask & ~drive_config->fault_warning_mask;
    const DriveOutput *last = &realtime->sample.output;
    const uint32_t feedback_started = profiler_isr_begin();

    const struct {
        float duty[3], id_a, iq_a;
        bool gate_enabled;
    } previous = {
        {last->duty[0], last->duty[1], last->duty[2]}, last->id_a, last->iq_a, last->gate_enabled};

    realtime->sample.frame = *sample_frame;
    if (realtime->sample.sdo_revision != ref->sdo_revision) {
        CurrentLoopConfig *runtime = &realtime->config;
        if (ref->pole_pairs >= 1 && ref->pole_pairs <= 65535 &&
            ref->pole_pairs == floorf(ref->pole_pairs))
            runtime->pole_pairs = ref->pole_pairs;
        if (!ref->friction_calibration && isfinite(ref->current.current_limit_a) &&
            ref->current.current_limit_a > 0.0f)
            runtime->current.current_limit_a = ref->current.current_limit_a;
        if (runtime->flux_observer_enabled)
            runtime->flux_observer.pll_bandwidth_hz = ref->flux_pll_hz;
        if (runtime->sliding_mode_observer_enabled) {
            runtime->sliding_mode_observer.pll_bandwidth_hz = ref->sliding_pll_hz;
            runtime->sliding_mode_observer.gain_v = ref->sliding_gain_v;
        }
        if (ref->encoder_calibration_observer <= ROTOR_OBSERVER_SLIDING_MODE &&
            (ref->encoder_calibration_observer == ROTOR_OBSERVER_NONE ||
             (ref->encoder_calibration_observer == ROTOR_OBSERVER_FLUX &&
              runtime->flux_observer_enabled) ||
             (ref->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE &&
              runtime->sliding_mode_observer_enabled)))
            runtime->encoder_calibration_observer =
                (RotorObserverSource)ref->encoder_calibration_observer;
        observer_motor_parameters(
            &ref->current,
            runtime->flux_observer_enabled ? &runtime->flux_observer : 0,
            runtime->sliding_mode_observer_enabled ? &runtime->sliding_mode_observer : 0);
        realtime->sample.sdo_revision = ref->sdo_revision;
    }
    realtime->sample.output = ref->status;
    position_tracker_update(
        &realtime->motor_position, sample_frame->motor_angle_rad, sample_frame->motor_valid);
    position_tracker_update(
        &realtime->output_position, sample_frame->output_angle_rad, sample_frame->output_valid);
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
    const uint32_t control_elapsed =
        elapsed >= drive_config->sample_period_us / 2 &&
                elapsed <= drive_config->sample_period_us + drive_config->sample_period_us / 2
            ? drive_config->sample_period_us
            : elapsed;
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
    const bool output_active = ref->enabled || previous.gate_enabled || ref->status.calibrating;
    const uint32_t frame_source_faults =
        output_active ? sample_frame->source_faults
                      : (sample_frame->source_faults & ~(uint32_t)FAULT_TIMING);
    diagnostic_monitor->events |= frame_source_faults;
    uint32_t encoder_faults = 0;
    if (ref->enabled && !ref->sensorless &&
        (!ref->forced || (ref->status.calibrating && !ref->encoder_calibration)))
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
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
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
            profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
            return;
        }
    }
    if (!isfinite(sample_frame->bus_v) || sample_frame->bus_v <= 0) {
        invalid(realtime, !isfinite(sample_frame->bus_v) ? FAULT_ADC : FAULT_UNDERVOLTAGE);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    if (!elapsed || elapsed >= 0x80000000u ||
        ((drive_config->fault_enabled_mask & FAULT_TIMING) &&
         elapsed > drive_config->control_interval_limit_us)) {
        if (output_active)
            invalid(realtime, FAULT_TIMING);
        else
            off(realtime);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    if (frame_source_faults & action_mask) {
        invalid(realtime, frame_source_faults & action_mask);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    if (sample_frame->hardware_fault) {
        off(realtime);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    if (((action_mask & FAULT_MOTOR_TEMPERATURE) &&
         (!sample_frame->motor_temperature_valid ||
          !isfinite(sample_frame->motor_temperature_c))) ||
        ((action_mask & FAULT_INVERTER_TEMPERATURE) &&
         (!sample_frame->inverter_temperature_valid ||
          !isfinite(sample_frame->inverter_temperature_c)))) {
        off(realtime);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    if (realtime->pending_faults) {
        invalid(realtime, realtime->pending_faults);
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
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
        if (ref->offset_pwm_enabled && !realtime->sample.output.offset_ready &&
            isfinite(ref->offset_pwm_duty)) {
            const float d = fmaxf(ref->modulation.duty_min,
                                  fminf(ref->modulation.duty_max, ref->offset_pwm_duty));
            realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
                realtime->sample.output.duty[2] = d;
            realtime->sample.output.gate_enabled = true;
        }
        profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
        return;
    }
    const float phase_trip_limit_a =
        ref->phase_overcurrent_limit_a > 0.0f
            ? ref->phase_overcurrent_limit_a
            : current_phase_protection_limit_a(drive_config->current.current_limit_a,
                                               drive_config->adc_current_scale_a,
                                               drive_config->adc_rail);
    for (unsigned i = 0; i < 3; ++i) {
        const float phase = (sample_frame->phase_adc[i] - realtime->offset[i]) *
                            drive_config->adc_current_scale_a[i];
        realtime->sample.phase_a[i] = phase;
        diagnostic_monitor->phase_peak_a = fmaxf(diagnostic_monitor->phase_peak_a, fabsf(phase));
        if (!isfinite(phase)) {
            invalid(realtime, FAULT_NUMERIC);
            profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
            return;
        }
        if (drive_config->phase_current_protection_enabled && (action_mask & FAULT_CURRENT) &&
            phase_trip_limit_a > 0.0f && fabsf(phase) > phase_trip_limit_a) {
            invalid(realtime, FAULT_CURRENT);
            profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
            return;
        }
    }
    const CurrentVector phase_current = current_clarke(realtime->sample.phase_a);
    profiler_isr_end(PROFILER_ISR_FEEDBACK, feedback_started);
    const uint32_t observer_started = profiler_isr_begin();
    float observer_alpha_a = phase_current.alpha_a;
    float observer_beta_a = phase_current.beta_a;
    float observer_v_alpha_v = 0.0f, observer_v_beta_v = 0.0f;
    const bool hfi_low_velocity_seed =
        ref->sensorless && ref->sensorless_config.startup && realtime->sensorless.hfi_active &&
        realtime->sensorless.blend <= 0.0f &&
        (!realtime->sensorless.output.valid ||
         (fabsf(realtime->sensorless.hfi.velocity_rad_s) <
              ref->sensorless_config.switch_rad_s * 0.15f &&
          fabsf(ref->sensorless_velocity_rad_s) < ref->sensorless_config.switch_rad_s * 0.8f));
    const RotorObserverSource active_observer = active_rotor_observer(drive_config, ref);
    const bool run_flux =
        drive_config->flux_observer_enabled && active_observer == ROTOR_OBSERVER_FLUX;
    const bool run_sliding = drive_config->sliding_mode_observer_enabled &&
                             active_observer == ROTOR_OBSERVER_SLIDING_MODE;
    if (ref->enabled && (run_flux || run_sliding)) {
        float v_alpha_offset = 0.0f, v_beta_offset = 0.0f;
        if (ref->sensorless && ref->sensorless_config.startup && realtime->sensorless.hfi_active) {
            hfi_observer_fundamental(&realtime->sensorless.hfi,
                                     observer_alpha_a,
                                     observer_beta_a,
                                     &observer_alpha_a,
                                     &observer_beta_a);
            v_alpha_offset = realtime->sensorless.output.alpha_v;
            v_beta_offset = realtime->sensorless.output.beta_v;
        }
        if (realtime->observer_voltage_ready && previous.gate_enabled) {
            const float bus_v = (realtime->observer_bus_v + sample_frame->bus_v) * 0.5f;
            observer_v_alpha_v =
                bus_v * (2.0f * previous.duty[0] - previous.duty[1] - previous.duty[2]) *
                    0.3333333432674408f -
                v_alpha_offset;
            observer_v_beta_v =
                bus_v * (previous.duty[1] - previous.duty[2]) * 0.5773502691896258f - v_beta_offset;
            if (drive_config->deadtime_fraction > 0.0f && !ref->voltage_mode &&
                !ref->friction_calibration) {
                const float v_dt_obs = drive_config->deadtime_fraction * bus_v * 0.55f;
                float correction_alpha, correction_beta;
                deadtime_voltage((CurrentVector){observer_alpha_a, observer_beta_a},
                                 v_dt_obs,
                                 &correction_alpha,
                                 &correction_beta);
                observer_v_alpha_v -= correction_alpha;
                observer_v_beta_v -= correction_beta;
            }
            if (sample_frame->terminal_v_valid && drive_config->terminal_rc_s > 0.0f) {
                const float v_meas_alpha =
                    (2.0f * sample_frame->terminal_v[0] - sample_frame->terminal_v[1] -
                     sample_frame->terminal_v[2]) *
                    0.3333333432674408f;
                const float v_meas_beta =
                    (sample_frame->terminal_v[1] - sample_frame->terminal_v[2]) *
                    0.5773502691896258f;
                if (realtime->observer_filter_elapsed_us != control_elapsed) {
                    const float dt_obs = (float)control_elapsed * 1e-6f;
                    realtime->observer_rc_w = dt_obs / (drive_config->terminal_rc_s + dt_obs);
                    realtime->observer_dc_w = dt_obs / (0.08f + dt_obs);
                    realtime->observer_filter_elapsed_us = control_elapsed;
                }
                const float rc_w = realtime->observer_rc_w;
                const float dc_w = realtime->observer_dc_w;
                if (!realtime->observer_cmd_lpf_valid) {
                    realtime->observer_cmd_lpf_alpha_v = observer_v_alpha_v;
                    realtime->observer_cmd_lpf_beta_v = observer_v_beta_v;
                    realtime->observer_v_dc_alpha_v = v_meas_alpha - observer_v_alpha_v;
                    realtime->observer_v_dc_beta_v = v_meas_beta - observer_v_beta_v;
                    realtime->observer_cmd_lpf_valid = true;
                } else {
                    realtime->observer_cmd_lpf_alpha_v +=
                        rc_w * (observer_v_alpha_v - realtime->observer_cmd_lpf_alpha_v);
                    realtime->observer_cmd_lpf_beta_v +=
                        rc_w * (observer_v_beta_v - realtime->observer_cmd_lpf_beta_v);
                    const float raw_alpha = v_meas_alpha - realtime->observer_cmd_lpf_alpha_v;
                    const float raw_beta = v_meas_beta - realtime->observer_cmd_lpf_beta_v;
                    realtime->observer_v_dc_alpha_v +=
                        dc_w * (raw_alpha - realtime->observer_v_dc_alpha_v);
                    realtime->observer_v_dc_beta_v +=
                        dc_w * (raw_beta - realtime->observer_v_dc_beta_v);
                }
                const float v_err_alpha =
                    fmaxf(-2.5f,
                          fminf(2.5f,
                                v_meas_alpha - realtime->observer_cmd_lpf_alpha_v -
                                    realtime->observer_v_dc_alpha_v));
                const float v_err_beta =
                    fmaxf(-2.5f,
                          fminf(2.5f,
                                v_meas_beta - realtime->observer_cmd_lpf_beta_v -
                                    realtime->observer_v_dc_beta_v));
                realtime->observer_v_err_alpha_v = v_err_alpha;
                realtime->observer_v_err_beta_v = v_err_beta;
                const float obs_velocity_abs =
                    fabsf(run_sliding ? realtime->sliding_mode_observer.velocity_rad_s
                                      : realtime->flux_observer.velocity_rad_s);
                const float term_weight = obs_velocity_abs <= 250.0f ? 1.0f
                                          : obs_velocity_abs >= 500.0f
                                              ? 0.0f
                                              : (500.0f - obs_velocity_abs) * 0.004f;
                observer_v_alpha_v += term_weight * v_err_alpha;
                observer_v_beta_v += term_weight * v_err_beta;
            }
        }
    }
    (void)observer_alpha_a;
    (void)observer_beta_a;
    (void)observer_v_alpha_v;
    (void)observer_v_beta_v;
    (void)hfi_low_velocity_seed;
    (void)run_flux;
    (void)run_sliding;
#include "composition/current_observer_step.inc"
#include "composition/current_sliding_observer_step.inc"
    if (ref->enabled && (run_flux || run_sliding)) {
        realtime->observer_bus_v = sample_frame->bus_v;
        realtime->observer_voltage_ready = true;
    }
    const RotorObserverFeedback observed_feedback = current_loop_observer_feedback(
        &realtime->sample, drive_config->encoder_calibration_observer);
    profiler_isr_end(PROFILER_ISR_OBSERVER, observer_started);
    const uint32_t friction_started = profiler_isr_begin();
    realtime->current_dt_s += (float)control_elapsed * 1e-6f;
    FrictionCurrentMonitor *friction = &realtime->friction;
    if (!ref->friction_calibration) {
        realtime->sample.friction_overcurrent = false;
        friction->tracking = false;
    } else if (ref->enabled && !realtime->sample.friction_overcurrent) {
        const float alpha = phase_current.alpha_a;
        const float beta = phase_current.beta_a;
        const float limit = ref->current.current_limit_a;
        const float squared = alpha * alpha + beta * beta;
        if (!friction->tracking) {
            friction->count = 0;
            friction->peak_squared_a = 0;
            friction->velocity_rad_s = ref->electrical_velocity_rad_s;
            friction->tracking = true;
        }
        friction->velocity_rad_s += (float)control_elapsed / (8000.f + control_elapsed) *
                                    (ref->electrical_velocity_rad_s - friction->velocity_rad_s);
        friction->peak_squared_a = fmaxf(friction->peak_squared_a, squared);
        friction->samples[friction->count++ % FRICTION_HISTORY] =
            (FrictionCurrentSample){sample_frame->now_us,
                                    sample_frame->motor_sample_us,
                                    alpha,
                                    beta,
                                    ref->iq_a,
                                    sample_frame->motor_angle_rad,
                                    ref->electrical_velocity_rad_s,
                                    friction->velocity_rad_s,
                                    previous.duty[0],
                                    previous.duty[1],
                                    previous.duty[2],
                                    sample_frame->bus_v};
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
        if (isfinite(angle)) {
            float sine, cosine;
            angle_sincos(angle, &sine, &cosine);
            measure_current(realtime, phase_current, sine, cosine);
        }
        realtime->divider_count = 0;
        realtime->current_dt_s = 0;
        off(realtime);
#include "composition/current_sensorless_prepare.inc"
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (!isfinite(ref->observer_blend) || ref->observer_blend < 0 || ref->observer_blend > 1) {
        invalid(realtime, FAULT_NUMERIC);
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (ref->observer_blend > 0 &&
        (!drive_config->encoder_calibration_observer || !ref->forced || !ref->encoder_calibration ||
         ref->voltage_mode || ref->short_circuit)) {
        invalid(realtime, FAULT_CALIBRATION);
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (ref->observer_blend > 0 && !observed_feedback.valid) {
        if (ref->encoder_calibration &&
            ref->status.calibration_progress == ((0x10u << 16) | 999u)) {
            off(realtime);
            profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
            return;
        }
        realtime->pending_sensorless_reason = SENSORLESS_LOCK_LOST;
        invalid(realtime, FAULT_SENSORLESS_CONTROL);
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (++realtime->divider_count < drive_config->current_divider) {
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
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
        realtime->forced_angle_rad =
            angle_wrap_signed(realtime->forced_angle_rad + ref->electrical_velocity_rad_s * dt);
    }
    const float forced_angle = ref->angle_rad + realtime->forced_angle_rad;
    float angle = ref->sensorless ? realtime->sensorless.output.angle_rad
                  : ref->forced   ? forced_angle
                                  : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                    ref->encoder_direction,
                                                                    drive_config->pole_pairs,
                                                                    ref->electrical_offset_rad);
    realtime->sample.forced_angle_rad = forced_angle;
    float id_a = ref->id_a, iq_a = ref->iq_a;
    float sensorless_alpha_v = 0, sensorless_beta_v = 0;
    CurrentVector controller_phase = phase_current;
#include "composition/current_sensorless_step.inc"
    if (ref->observer_blend > 0) {
        const float observed = observed_feedback.angle_rad;
        const float blend = ref->observer_blend;
        const float phase = angle_wrap_signed(observed - forced_angle);
        realtime->observer_phase_delta =
            realtime->observer_blending
                ? realtime->observer_phase_delta +
                      angle_wrap_signed(phase - realtime->observer_phase_delta)
                : phase;
        realtime->observer_blending = true;
        angle = blend >= 1 ? observed : forced_angle + blend * realtime->observer_phase_delta;
        if (blend >= 1) {
            id_a = 0;
            iq_a = ref->iq_a;
        } else {
            float forced_sine, forced_cosine, observer_sine, observer_cosine;
            angle_sincos(forced_angle - angle, &forced_sine, &forced_cosine);
            angle_sincos(observed - angle, &observer_sine, &observer_cosine);
            id_a = (1 - blend) * ref->id_a * forced_cosine - blend * ref->iq_a * observer_sine;
            iq_a = (1 - blend) * ref->id_a * forced_sine + blend * ref->iq_a * observer_cosine;
        }
    } else
        realtime->observer_blending = false;
    if (!ref->forced && !ref->sensorless && !isfinite(sample_frame->motor_angle_rad)) {
        invalid(realtime, FAULT_ENCODER_CHECKSUM);
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (!ref->forced && !ref->sensorless &&
        !current_feedback_predict(&realtime->encoder_feedback,
                                  angle,
                                  sample_frame->motor_sample_us,
                                  sample_frame->now_us,
                                  &angle)) {
        invalid(realtime, FAULT_ENCODER_CHECKSUM);
        profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
        return;
    }
    if (ref->friction_calibration) {
        const float omega = friction->velocity_rad_s;
        const uint32_t raw_age_us = sample_frame->now_us - sample_frame->motor_sample_us;
        const float age = raw_age_us < 0x80000000u ? (float)raw_age_us * 1e-6f : 0.0f;
        const float observed = realtime->encoder_feedback.angle_rad + omega * age;
        if (friction->angle_ready) {
            const float predicted = friction->angle_rad + omega * dt;
            const float error = angle_wrap_signed(observed - predicted);
            angle = angle_wrap_signed(predicted + dt / (.0012f + dt) * error);
        } else {
            angle = angle_wrap_signed(observed);
            friction->angle_ready = true;
        }
        friction->angle_rad = angle;
    }
    realtime->sample.angle_rad = angle;
    profiler_isr_end(PROFILER_ISR_FRICTION, friction_started);
    CurrentControllerOutput current;
    if (ref->voltage_mode || ref->short_circuit) {
        const uint32_t current_started = profiler_isr_begin();
        current_controller_reset(&realtime->current);
        if (!isfinite(angle) || !isfinite(ref->voltage_v) || ref->voltage_v < 0) {
            invalid(realtime, FAULT_NUMERIC);
            profiler_isr_end(PROFILER_ISR_CURRENT, current_started);
            return;
        }
        float sine, cosine;
        angle_sincos(angle, &sine, &cosine);
        measure_current(realtime, phase_current, sine, cosine);
        if (drive_config->phase_current_protection_enabled && (action_mask & FAULT_CURRENT) &&
            phase_trip_limit_a > 0.0f && diagnostic_monitor->phase_peak_a > phase_trip_limit_a) {
            invalid(realtime, FAULT_CURRENT);
            profiler_isr_end(PROFILER_ISR_CURRENT, current_started);
            return;
        }
        if (ref->short_circuit) {
            profiler_isr_end(PROFILER_ISR_CURRENT, current_started);
            const uint32_t mod_started = profiler_isr_begin();
            realtime->sample.output.duty[0] = realtime->sample.output.duty[1] =
                realtime->sample.output.duty[2] = 0;
            profiler_isr_end(PROFILER_ISR_MODULATION, mod_started);
        } else {
            const float requested_voltage = fminf(
                ref->voltage_v, modulation_voltage_limit(&ref->modulation, sample_frame->bus_v));
            const float magnitude =
                angle_vector_norm(realtime->sample.output.id_a, realtime->sample.output.iq_a);
            const float limit = 0.8f * ref->current.current_limit_a;
            const float excess = magnitude - limit;
            const float gain = fmaxf(ref->current.ki, ref->current.kp_d);
            realtime->voltage_amplitude_v = fminf(
                requested_voltage, fmaxf(0, realtime->voltage_amplitude_v + gain * limit * dt));
            realtime->voltage_current_limit_v =
                fminf(sample_frame->bus_v,
                      fmaxf(0, realtime->voltage_current_limit_v + gain * excess * dt));
            const float voltage = realtime->voltage_amplitude_v;
            const float correction =
                magnitude > 1e-6f
                    ? (realtime->voltage_current_limit_v + ref->current.kp_d * fmaxf(0, excess)) /
                          magnitude
                    : 0;
            profiler_isr_end(PROFILER_ISR_CURRENT, current_started);
            const uint32_t mod_started = profiler_isr_begin();
            const bool modulated =
                modulation_step(&ref->modulation,
                                voltage * cosine - correction * phase_current.alpha_a,
                                voltage * sine - correction * phase_current.beta_a,
                                sample_frame->bus_v,
                                realtime->sample.output.duty);
            profiler_isr_end(PROFILER_ISR_MODULATION, mod_started);
            if (!modulated) {
                invalid(realtime, FAULT_NUMERIC);
                return;
            }
        }
        realtime->observer_dt_comp_alpha_v = 0.0f;
        realtime->observer_dt_comp_beta_v = 0.0f;
        realtime->sample.output.short_circuit = ref->short_circuit;
        realtime->sample.output.gate_enabled = true;
        return;
    }
    const uint32_t current_started = profiler_isr_begin();
    realtime->voltage_amplitude_v = 0;
    realtime->voltage_current_limit_v = 0;
    const float voltage_limit = modulation_voltage_limit(&ref->modulation, sample_frame->bus_v);
    float sound_vd_ff_v = 0.0f, sound_vq_ff_v = 0.0f;
#include "composition/current_sound_step.inc"
    const float electrical_velocity = ref->friction_calibration ? friction->velocity_rad_s
                                      : ref->forced             ? ref->electrical_velocity_rad_s
                                      : ref->sensorless ? realtime->sensorless.output.velocity_rad_s
                                                        : realtime->encoder_feedback.velocity_rad_s;
    const bool controlled = current_controller_step_ab(&ref->current,
                                                       &realtime->current,
                                                       controller_phase,
                                                       angle,
                                                       electrical_velocity,
                                                       id_a,
                                                       iq_a,
                                                       sound_vd_ff_v,
                                                       sound_vq_ff_v,
                                                       voltage_limit,
                                                       dt,
                                                       &current);
    float dt_comp_alpha_v = 0.0f, dt_comp_beta_v = 0.0f;
    if (controlled && drive_config->deadtime_fraction > 0.0f && !ref->voltage_mode &&
        !ref->friction_calibration) {
        const float v_dt = drive_config->deadtime_fraction * sample_frame->bus_v * 0.55f;
        const CurrentVector reference = {
            .alpha_a = current.cosine * id_a - current.sine * iq_a,
            .beta_a = current.sine * id_a + current.cosine * iq_a,
        };
        deadtime_voltage(reference, v_dt, &dt_comp_alpha_v, &dt_comp_beta_v);
    }
    realtime->observer_dt_comp_alpha_v = dt_comp_alpha_v;
    realtime->observer_dt_comp_beta_v = dt_comp_beta_v;
    profiler_isr_end(PROFILER_ISR_CURRENT, current_started);
    const uint32_t mod_started = profiler_isr_begin();
    const bool modulated =
        controlled && modulation_step(&ref->modulation,
                                      current.alpha_v + dt_comp_alpha_v + sensorless_alpha_v,
                                      current.beta_v + dt_comp_beta_v + sensorless_beta_v,
                                      sample_frame->bus_v,
                                      realtime->sample.output.duty);
    profiler_isr_end(PROFILER_ISR_MODULATION, mod_started);
    if (!modulated) {
        invalid(realtime, FAULT_NUMERIC);
        return;
    }
    if (ref->friction_calibration)
        realtime->sample.modulation_fraction =
            voltage_limit > 1 ? angle_vector_norm(current.alpha_v, current.beta_v) / voltage_limit
                              : INFINITY;
    realtime->sample.output.id_a = current.id_a;
    realtime->sample.output.iq_a = current.iq_a;
    realtime->sample.output.gate_enabled = true;
}

FAST_FUNC void current_loop_step(CurrentLoopState *realtime,
                                 const DriveFrame *sample_frame,
                                 const DriveSetpoint *ref) {
    const uint32_t total_started = profiler_isr_begin();
    current_loop_step_body(realtime, sample_frame, ref);
    profiler_isr_end(PROFILER_ISR_TOTAL, total_started);
}
