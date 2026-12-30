#ifndef CURRENT_TYPES_H
#define CURRENT_TYPES_H

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include "current_controller.h"
#include "current_feedback.h"
#include "modulation.h"
#include "position_tracker.h"
#include "flux_observer.h"
#include "sliding_mode_observer.h"
#include "observer_types.h"
#include "sensorless_drive.h"
#include "high_frequency_injection.h"

#define CURRENT_PHASE_OVERCURRENT_MARGIN 1.25f

typedef struct {
    CurrentControllerConfig current;
    float adc_current_scale_a[3], adc_offset_tolerance, adc_rail, pole_pairs;
    uint32_t control_interval_limit_us, foc_max_overruns, sample_period_us, current_divider,
        offset_samples;
    uint32_t fault_enabled_mask, fault_warning_mask, fault_brake_mask;
    bool phase_current_protection_enabled, offset_fault_enabled;
    uint8_t sensorless_policy[5];
    FluxObserverConfig flux_observer;
    bool flux_observer_enabled;
    SlidingModeObserverConfig sliding_mode_observer;
    bool sliding_mode_observer_enabled;
    RotorObserverSource encoder_calibration_observer;
    float deadtime_fraction, terminal_rc_s;
} CurrentLoopConfig;

typedef struct DriveFrame {
    float phase_adc[3], bus_v, terminal_v[3], motor_angle_rad, output_angle_rad;
    bool terminal_v_valid;
    float inverter_temperature_c, motor_temperature_c;
    bool inverter_temperature_valid, motor_temperature_valid;
    bool motor_valid, output_valid, hardware_fault;
    float load_torque_nm;
    float raw_load_torque_nm;
    uint32_t load_torque_sample_us, load_torque_sequence, motor_sample_us;
    bool load_torque_valid;
    uint32_t now_us, source_faults;
    uint32_t motor_encoder_faults, output_encoder_faults;
    bool encoder_calibration_active, encoder_calibration_completed, encoder_calibration_failed;
    uint32_t encoder_calibration_progress;
} DriveFrame;

typedef struct DriveOutput {
    float duty[3], id_a, iq_a, velocity_rad_s, input_power_w;

    float motor_direction, output_direction;
    uint32_t faults, warnings, calibration_progress;
    uint32_t fault_words[6], warning_words[6];
    bool gate_enabled, offset_ready, alignment_ready, calibrating, output_direction_ready;
    bool short_circuit, position_valid, torque_limited;
    bool sensorless;
    uint32_t sensorless_stage, sensorless_error;
    float position_rad;
    float motor_position_rad, output_position_rad;
    bool motor_position_valid, output_position_valid;
    uint16_t mode_status, error_code;
} DriveOutput;

typedef struct DriveMonitor {
    float bus_min_v, bus_max_v, adc_min, adc_max, phase_peak_a;
    uint32_t events;
    bool sampled;
    uint8_t sensorless_reason;
} DriveMonitor;

typedef struct DriveSample {
    DriveFrame frame;
    DriveOutput output;
    double motor_position_rad, output_position_rad;
    float phase_a[3], offset[3], angle_rad, modulation_fraction;
    uint32_t elapsed_us, reset_sequence, sdo_revision;
    bool offset_fault, friction_overcurrent;
    FluxObserverOutput flux_observer;
    SlidingModeObserverOutput sliding_mode_observer;
    SensorlessOutput sensorless;
    float forced_angle_rad;
    float sound_amplitude_a, sound_available_a;
    float id_filtered_a, iq_filtered_a;
    bool filtered_current_valid;
} DriveSample;

typedef struct DriveSetpoint {
    SensorlessConfig sensorless_config;
    bool sensorless;
    float sensorless_velocity_rad_s;
    SoundFrame sound;
    CurrentControllerConfig current;
    float flux_pll_hz, sliding_pll_hz, sliding_gain_v;
    ModulationConfig modulation;
    DriveOutput status;
    float id_a, iq_a, angle_rad, electrical_offset_rad, encoder_direction, pole_pairs;
    float phase_overcurrent_limit_a;
    uint32_t reset_sequence, mode_sequence, sdo_revision;
    bool enabled, forced, sound_only, output_feedback_required;
    bool voltage_mode, short_circuit;
    bool encoder_calibration;
    bool capture_offset, friction_calibration;
    bool offset_pwm_enabled;
    uint8_t encoder_calibration_observer;
    float offset_pwm_duty;
    float short_circuit_duty;
    float voltage_v, electrical_velocity_rad_s;
    float observer_blend;
} DriveSetpoint;

typedef struct {
    uint32_t now_us, motor_sample_us;
    float alpha_a, beta_a, iq_ref_a, motor_angle_rad;
    float velocity_rad_s, filtered_rad_s, duty_a, duty_b, duty_c, bus_v;
} FrictionCurrentSample;

enum {
    FRICTION_HISTORY = 32
};

typedef struct {
    uint32_t count, overcurrent_us;
    float peak_squared_a, velocity_rad_s;
    bool tracking;
    FrictionCurrentSample samples[FRICTION_HISTORY];
    float angle_rad;
    bool angle_ready;
} FrictionCurrentMonitor;

typedef struct CurrentLoopState {
    FrictionCurrentMonitor friction;
    SensorlessState sensorless;
    HighFrequencyInjection sound;
    PositionTracker motor_position, output_position;
    CurrentControllerState current;
    CurrentLoopConfig config;
    DriveSample sample;
    DriveMonitor monitor;
    double offset_sum[3];
    float offset[3], current_dt_s;
    uint32_t offset_count, previous_us, divider_count, reset_sequence, mode_sequence,
        pending_faults, interval_overrun_streak;
    uint8_t pending_sensorless_reason;
    bool have_time, offset_fault;
    bool capture_requested;
    float forced_angle_rad;
    float last_ref_angle_rad;
    bool have_ref_angle;
    float voltage_amplitude_v;
    float voltage_current_limit_v;
    FluxObserverState flux_observer;
    SlidingModeObserverState sliding_mode_observer;
    float observer_bus_v;
    bool observer_voltage_ready;
    float observer_cmd_lpf_alpha_v, observer_cmd_lpf_beta_v;
    float observer_v_dc_alpha_v, observer_v_dc_beta_v;
    float observer_dt_comp_alpha_v, observer_dt_comp_beta_v;
    float dt_current_alpha_a, dt_current_beta_a;
    bool dt_current_ready;
    float observer_v_err_alpha_v, observer_v_err_beta_v;
    float observer_rc_w, observer_dc_w;
    uint32_t observer_filter_elapsed_us;
    bool observer_cmd_lpf_valid;
    float observer_phase_delta;
    bool observer_blending;
    float observer_acc_v_alpha, observer_acc_v_beta;
    uint32_t observer_acc_us;
    uint8_t observer_decim;
    bool status_copied;
    bool idle_clean;
    float prev_id_a, prev_iq_a;
    bool prev_dq_ready;
    float input_power_w, prev_power_v_alpha_v, prev_power_v_beta_v;
    bool power_prev_ready, input_power_valid;
    float cached_phase_trip_limit_a;
    CurrentAngleFeedback encoder_feedback;
} CurrentLoopState;

static inline float current_phase_adc_ceiling_a(const float adc_current_scale_a[3],
                                                float adc_rail) {
    const float rail = isfinite(adc_rail) && adc_rail > 0.0f ? adc_rail : 0.0f;
    const float headroom = 0.5f - rail;
    if (!isfinite(headroom) || headroom <= 0.0f)
        return 0.0f;
    float ceiling = INFINITY;
    bool have_scale = false;
    for (unsigned i = 0; i < 3; ++i) {
        const float scale = adc_current_scale_a[i];
        if (!isfinite(scale) || scale <= 0.0f)
            continue;
        have_scale = true;
        ceiling = fminf(ceiling, scale * headroom);
    }
    return have_scale ? ceiling : INFINITY;
}

static inline float current_phase_protection_limit_a(float command_limit_a,
                                                     const float adc_current_scale_a[3],
                                                     float adc_rail) {
    if (!isfinite(command_limit_a) || command_limit_a <= 0.0f)
        return 0.0f;
    const float desired = command_limit_a * CURRENT_PHASE_OVERCURRENT_MARGIN;
    const float ceiling = current_phase_adc_ceiling_a(adc_current_scale_a, adc_rail);
    return fmaxf(command_limit_a, fminf(desired, ceiling));
}

static inline __attribute__((always_inline)) void
observer_motor_parameters(const CurrentControllerConfig *motor,
                          FluxObserverConfig *flux,
                          SlidingModeObserverConfig *sliding) {
    if (flux) {
        flux->resistance_ohm = motor->resistance_ohm;
        flux->inductance_d_h = motor->inductance_d_h;
        flux->inductance_q_h = motor->inductance_q_h;
        flux->magnet_flux_wb = motor->flux_wb;
        flux->signal_floor_wb = motor->flux_wb < 0.004f ? 0.25f * motor->flux_wb : 0.001f;
    }
    if (sliding) {
        sliding->resistance_ohm = motor->resistance_ohm;
        sliding->inductance_d_h = motor->inductance_d_h;
        sliding->inductance_q_h = motor->inductance_q_h;
    }
}

static inline RotorObserverFeedback current_loop_observer_feedback(const DriveSample *sample,
                                                                   RotorObserverSource source) {
    if (source == ROTOR_OBSERVER_FLUX)
        return (RotorObserverFeedback){sample->flux_observer.angle_rad,
                                       sample->flux_observer.velocity_rad_s,
                                       sample->flux_observer.valid};
    if (source == ROTOR_OBSERVER_SLIDING_MODE)
        return (RotorObserverFeedback){sample->sliding_mode_observer.angle_rad,
                                       sample->sliding_mode_observer.velocity_rad_s,
                                       sample->sliding_mode_observer.valid};
    return (RotorObserverFeedback){0};
}

#endif
