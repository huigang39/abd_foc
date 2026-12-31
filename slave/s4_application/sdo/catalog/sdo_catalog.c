#include "math_constants.h"
#include "sdo_internal.h"
#include <math.h>

__attribute__((noinline)) static void add(SdoService *,
                                          const DriveConfig *,
                                          uint32_t,
                                          uint32_t,
                                          uint32_t,
                                          const char *,
                                          const char *,
                                          const char *,
                                          float,
                                          float);

#include "runtime_sdo.h"

static float current_capacity(const DriveConfig *config) {
    float capacity = INFINITY;
    for (unsigned i = 0; i < 3; ++i) {
        const float scale = config->adc_current_scale_a[i];
        if (!isfinite(scale) || scale <= 0)
            return 0;
        capacity =
            fminf(capacity, scale * (0.5f - config->adc_offset_tolerance - config->adc_rail));
    }
    return capacity;
}

static float current_limit(const DriveConfig *config) {
    return fminf(fminf(config->actuator_peak_current_a, config->board_peak_current_a),
                 current_capacity(config));
}

float sdo_config_value(const DriveConfig *drive_config, uint32_t id) {
    if (id >= 0xE302u && id <= 0xE30du) {
        const unsigned slot = id - 0xE302u;
        return slot & 1u
                   ? drive_config->torque.harmonic_reducer_torque_harmonic.sine_nm[slot / 2u]
                   : drive_config->torque.harmonic_reducer_torque_harmonic.cosine_nm[slot / 2u];
    }
    if (id >= 0x8301u && id <= 0x8308u)
        return drive_config->torque.filter.motor_orders[id - 0x8301u];
    switch (id) {
    case 0x420C:
        return drive_config->torque.dob.gain;
    case 0x420D:
        return drive_config->torque.dob.cutoff_hz;
    case 0x420E:
        return drive_config->torque.dob.slew_nm_s;
    case 0x420F:
        return drive_config->torque.dob.limit_nm;
    case 0x7301:
        return drive_config->torque.thermal_gradient.gain;
    case 0x7302:
        return drive_config->torque.thermal_gradient.temp_gain_nm_per_c;
    case 0x7303:
        return drive_config->torque.thermal_gradient.conduction_tau_s;
    case 0x7304:
        return drive_config->torque.thermal_gradient.friction_gain;
    case 0x7305:
        return drive_config->torque.thermal_gradient.friction_tau_s;
    case 0x7306:
        return drive_config->torque.thermal_gradient.limit_nm;
    case 0x1106:
        return drive_config->motor_inertia_kg_m2;
    case 0x6105:
        return drive_config->flux_observer.pll_bandwidth_hz;
    case 0x6103:
        return drive_config->sliding_mode_observer.gain_v;
    case 0x6104:
        return drive_config->sliding_mode_observer.pll_bandwidth_hz;
    case 0x6102:
        return drive_config->sensorless.startup;
    case 0x6101:
        return drive_config->sensorless.source;
    case 0x6106:
        return drive_config->sensorless.current_a;
    case 0x6107:
        return drive_config->sensorless.switch_rad_s * MATH_INV_TAU;
    case 0x6108:
        return drive_config->sensorless.acceleration_rad_s2 * MATH_INV_TAU;
    case 0x6109:
        return drive_config->sensorless.blend_s * 1000;
    case 0x610A:
        return drive_config->sensorless.hfi.frequency_hz;
    case 0x610B:
        return drive_config->sensorless.hfi.voltage_v;
    case 0x610C:
        return drive_config->sensorless.hfi.polarity_current_a;

    case 0x7201:
        return drive_config->torque.harmonic_reducer_torque_harmonic.gain;
    case 0x7202:
        return drive_config->torque.harmonic_reducer_torque_harmonic.limit_nm;
    case 0x7103:
        return drive_config->torque.cogging.gain;
    case 0x7104:
        return drive_config->torque.cogging.limit_a;
    case 0xE301:
        return drive_config->torque.harmonic_reducer_torque_harmonic.delay_us;
    case 0x9401:
        return drive_config->harmonic_reducer_torque_ripple_identification.velocity_rad_s;
    case 0x9402:
        return drive_config->harmonic_reducer_torque_ripple_identification.current_a;
    case 0x9501:
        return drive_config->torque.zero.velocity_rad_s;
    case 0x9502:
        return drive_config->torque.zero.travel_rad;
    case 0x9503:
        return drive_config->torque.zero.current_a;
    case 0x9305:
        return drive_config->cogging_identification.current_a;
    case 0x8101:
        return drive_config->motor_temperature_cutoff_hz;
    case 0x8102:
        return drive_config->inverter_temperature_cutoff_hz;
    case 0x8201:
        return drive_config->torque.filter.cutoff_hz;
    case 0x420A:
        return drive_config->torque.velocity_cutoff_hz;
    case 0x420B:
        return drive_config->torque.output_velocity_cutoff_hz;
    case 0x8309:
        return drive_config->torque.filter.tracking_q;
    case 0x1108:
        return drive_config->actuator_peak_current_a;
    case 0x1501:
        return (float)drive_config->torque_calibration.count;
    case 0x1601:
        return (float)drive_config->stall_curve.count;
    case 0x2102:
        return drive_config->board_peak_current_a;
    case 0x2103:
        return drive_config->board_shunt_ohm;
    case 0x2104:
        return drive_config->board_amp_gain;
    case 0x2105:
        return drive_config->phase_scale_a;
    case 0x2106:
        return drive_config->offset_on_enable;
    case 0x2107:
        return (float)drive_config->offset_samples * drive_config->sample_period_us / 1000.0f;
    case 0x2108:
        return drive_config->offset_pwm_enabled ? 1 : 0;
    case 0x2109:
        return drive_config->offset_pwm_duty * 100.0f;
    case 0x2401:
        return (float)drive_config->board_pwm_hz * 1.0e-3f;
    case 0x2402:
        return (float)drive_config->board_deadtime_ns;
    case 0xD401:
        return drive_config->overvelocity_limit_rad_s;
    case 0xD402:
        return (float)drive_config->overvelocity_duration_us * 0.001f;
    case 0xD403:
        return drive_config->oscillation_amplitude_a;
    case 0x2501:
        return (float)drive_config->gate_driver_model;
    case 0x2601:
        return (float)drive_config->encoder_uart_instance;
    case 0x2701:
        return (float)drive_config->torque_uart_instance;
    case 0xD404:
        return (float)drive_config->oscillation_cycles;
    case 0xD405:
        return (float)drive_config->oscillation_window_us * 0.001f;
    case 0xB102:
        return (float)drive_config->default_mode;
    case 0xB103:
        return drive_config->profile.trapezoid_forced ? 0.0f : 1.0f;
    case 0xB10C:
        return (float)drive_config->profile.homing_method;
    case 0xA101:
        return drive_config->profiling_enabled ? 1 : 0;
    case 0xA102:
        return drive_config->event_log_enabled ? 1 : 0;
    case 0xD601:
        return drive_config->adc_offset_tolerance * 100.0f;
    case 0xD602:
        return drive_config->adc_rail * 100.0f;
    case 0xD603:
        return drive_config->foc_margin_percent;
    case 0xD604:
        return drive_config->sample_period_us
                   ? 100.0f * (float)drive_config->control_interval_limit_us /
                         (float)drive_config->sample_period_us
                   : 150.0f;
    case 0x3102:
        return drive_config->current.kp_d / (MATH_TAU * drive_config->current.inductance_d_h);
    case 0x3103:
        return drive_config->current.feedforward ? 1 : 0;
    case 0x3105:
        return drive_config->current.angle_delay_cycles;
    case 0x3106:
        return drive_config->current.deadtime_compensation;
    case 0x3101:
        return (float)drive_config->current_divider;
    case 0x3104:
        return (float)drive_config->angle_source;
    case 0x5102:
        return drive_config->modulation.duty_max;
    case 0x5101:
        return (float)drive_config->modulation.method;
#include "composition/sdo_catalog_feedback_read.inc"
    case 0x4503:
        return drive_config->position.kp;
    case 0x4502:
        return drive_config->position.full_closed_loop ? 1.0f : 0.0f;
    case 0x4302:
    case 0x4304:
        return drive_config->pd_kp;
    case 0x4303:
    case 0x4305:
        return drive_config->pd_kd;
    case 0x9201:
        return drive_config->calibration_current_a;
    case 0x9202:
        return MATH_THREE_PI /
               (drive_config->pole_pairs * drive_config->ratio * drive_config->calibration.sweep_s);
    case 0x9102:
        return drive_config->encoder_calibration_current_a;
    case 0x9103:
        return drive_config->encoder_calibration_velocity_rad_s;
    case 0x9101:
        return drive_config->encoder_calibration_observer ? 1.0f : 0.0f;
    case 0x9302:
        return drive_config->friction_identification.velocity_rad_s;
    case 0x9303:
        return drive_config->friction_heat_rate > 0 ? drive_config->friction_heat_rate : .2f;
    case 0x9304:
        return drive_config->friction_heat_limit_a;
    case 0x9301:
        return (float)drive_config->friction_identification.model;
    case 0x7101:
        return drive_config->torque.friction.gain;
    case 0x7102:
        return drive_config->torque.friction.limit_a;
    case 0xE201:
        return drive_config->torque.friction.coulomb_a;
    case 0xE202:
        return drive_config->torque.friction.viscous_a_s;
    case 0xE203:
        return drive_config->torque.friction.transition_rad_s;
    case 0xE204:
        return drive_config->torque.friction.slew_a_s;
    case 0xE205:
        return drive_config->torque.friction.static_positive_a;
    case 0xE206:
        return drive_config->torque.friction.static_negative_a;
    case 0xE207:
        return drive_config->torque.friction.stribeck_rad_s;
    case 0xE208:
        return drive_config->torque.friction.sigma0_a_rad;
    case 0xE209:
        return drive_config->torque.friction.sigma1_a_s_rad;
    case 0xDF01:
        return drive_config->position_offset_rad;
    case 0x4202:
        return drive_config->torque.controller.enabled ? 1 : 0;
    case 0x4203:
        return drive_config->torque.controller.kt;
    case 0x4204:
        return drive_config->torque.controller.ks;
    case 0x4205:
        return drive_config->torque.controller.kv;
    case 0x4207:
        return drive_config->torque.controller.reference_cutoff_hz;
    case 0x4206:
        return drive_config->torque.controller.slew_nm_s;
    case 0x4208:
        return drive_config->torque.controller.measurement_cutoff_hz;
    case 0x4209:
        return drive_config->torque.controller.rate_cutoff_hz;
    case 0x4210:
        return drive_config->torque.controller.limit_nm;
    case 0x1403:
        return drive_config->torque.sensor_gain;
    case 0x1404:
        return (float)drive_config->torque.residual.mode;
    case 0x1405:
        return drive_config->torque.residual.noise_nm;
    case 0xE401:
        return drive_config->torque.zero_nm;
    case 0xE402:
        return drive_config->torque.residual.model.positive_nm;
    case 0xE403:
        return drive_config->torque.residual.model.stiffness_nm_rad;
    default:
        return runtime_sdo_value(drive_config, id);
    }
}

void sdo_config_assign(DriveConfig *drive_config, uint32_t id, float v) {
    if (id >= 0xE302u && id <= 0xE30du) {
        const unsigned slot = id - 0xE302u;
        if (slot & 1u)
            drive_config->torque.harmonic_reducer_torque_harmonic.sine_nm[slot / 2u] = v;
        else
            drive_config->torque.harmonic_reducer_torque_harmonic.cosine_nm[slot / 2u] = v;
        return;
    }
    if (id >= 0x8301u && id <= 0x8308u) {
        drive_config->torque.filter.motor_orders[id - 0x8301u] = v;
        return;
    }
    switch (id) {
    case 0x420C:
        drive_config->torque.dob.gain = v;
        break;
    case 0x420D:
        drive_config->torque.dob.cutoff_hz = v;
        break;
    case 0x420E:
        drive_config->torque.dob.slew_nm_s = v;
        break;
    case 0x420F:
        drive_config->torque.dob.limit_nm = v;
        break;
    case 0x7301:
        drive_config->torque.thermal_gradient.gain = v;
        break;
    case 0x7302:
        drive_config->torque.thermal_gradient.temp_gain_nm_per_c = v;
        break;
    case 0x7303:
        drive_config->torque.thermal_gradient.conduction_tau_s = v;
        break;
    case 0x7304:
        drive_config->torque.thermal_gradient.friction_gain = v;
        break;
    case 0x7305:
        drive_config->torque.thermal_gradient.friction_tau_s = v;
        break;
    case 0x7306:
        drive_config->torque.thermal_gradient.limit_nm = v;
        break;
    case 0x6105:
        drive_config->flux_observer.pll_bandwidth_hz = v;
        break;
    case 0x6103:
        drive_config->sliding_mode_observer.gain_v = v;
        break;
    case 0x6104:
        drive_config->sliding_mode_observer.pll_bandwidth_hz = v;
        break;
    case 0x6102:
        drive_config->sensorless.startup = (uint32_t)v;
        break;
    case 0x6101:
        drive_config->sensorless.source = (uint32_t)v;
        if (drive_config->encoder_calibration_observer)
            drive_config->encoder_calibration_observer =
                (RotorObserverSource)drive_config->sensorless.source;
        break;
    case 0x6106:
        drive_config->sensorless.current_a = v;
        break;
    case 0x6107:
        drive_config->sensorless.switch_rad_s = v * MATH_TAU;
        break;
    case 0x6108:
        drive_config->sensorless.acceleration_rad_s2 = v * MATH_TAU;
        break;
    case 0x6109:
        drive_config->sensorless.blend_s = v * 0.001f;
        break;
    case 0x610A:
        drive_config->sensorless.hfi.frequency_hz = v;
        break;
    case 0x610B:
        drive_config->sensorless.hfi.voltage_v = v;
        break;
    case 0x610C:
        drive_config->sensorless.hfi.polarity_current_a = v;
        break;

    case 0x7201:
        drive_config->torque.harmonic_reducer_torque_harmonic.gain = v;
        break;
    case 0x7202:
        drive_config->torque.harmonic_reducer_torque_harmonic.limit_nm = v;
        break;
    case 0x7103:
        drive_config->torque.cogging.gain = v;
        break;
    case 0x7104:
        drive_config->torque.cogging.limit_a = v;
        break;
    case 0xE301:
        drive_config->torque.harmonic_reducer_torque_harmonic.delay_us = v;
        break;
    case 0x9401:
        drive_config->harmonic_reducer_torque_ripple_identification.velocity_rad_s = v;
        break;
    case 0x9402:
        drive_config->harmonic_reducer_torque_ripple_identification.current_a = v;
        break;
    case 0x9501:
        drive_config->torque.zero.velocity_rad_s = v;
        break;
    case 0x9502:
        drive_config->torque.zero.travel_rad = v;
        break;
    case 0x9503:
        drive_config->torque.zero.current_a = v;
        break;
    case 0x9305:
        drive_config->cogging_identification.current_a = v;
        break;
    case 0x8101:
        drive_config->motor_temperature_cutoff_hz = v;
        break;
    case 0x8102:
        drive_config->inverter_temperature_cutoff_hz = v;
        break;
    case 0x8201:
        drive_config->torque.filter.cutoff_hz = v;
        break;
    case 0x420A:
        drive_config->torque.velocity_cutoff_hz = v;
        break;
    case 0x420B:
        drive_config->torque.output_velocity_cutoff_hz = v;
        break;
    case 0x8309:
        drive_config->torque.filter.tracking_q = v;
        break;
    case 0x1106:
        drive_config->motor_inertia_kg_m2 = v;
        if (drive_config->torque.dob.cutoff_hz > 0.0f)
            drive_config->torque.dob.inertia_output_kg_m2 =
                v * drive_config->ratio * drive_config->ratio;
        break;
    case 0x1101:
        if (v > 0.0f)
            drive_config->calibration.sweep_s *= drive_config->pole_pairs / v;
        drive_config->pole_pairs = v;
        break;
    case 0x1201: {
        if (v > 0.0f && drive_config->ratio > 0.0f) {
            const float scale = v / drive_config->ratio;
            drive_config->torque.dob.inertia_output_kg_m2 *= scale * scale;
            drive_config->torque.zero.max_velocity_rad_s /= scale;
            drive_config->calibration.sweep_s /= scale;
            drive_config->open_loop.velocity_limit_rad_s /= scale;
        }
        drive_config->harmonic_reducer_torque_ripple_identification.ratio = v;
        drive_config->cogging_identification.ratio = v;
        drive_config->ratio = v;
        break;
    }
    case 0x110A:
        drive_config->motor_max_velocity_rpm = v;
        if (drive_config->ratio > 0.0f)
            drive_config->open_loop.velocity_limit_rad_s =
                (v / drive_config->ratio) * 0.10471975512f;
        break;
    case 0x1102:
    case 0x1103:
    case 0x1104:
    case 0x1105: {
        CurrentControllerConfig *motor = &drive_config->current;
        const float omega =
            motor->inductance_d_h > 0.0f ? motor->kp_d / motor->inductance_d_h : 0.0f;
        runtime_sdo_assign(drive_config, id, v);
        motor->kp_d = omega * motor->inductance_d_h;
        motor->kp_q = omega * motor->inductance_q_h;
        motor->ki = omega * motor->resistance_ohm;
        observer_motor_parameters(
            motor,
            drive_config->flux_observer_enabled ? &drive_config->flux_observer : 0,
            drive_config->sliding_mode_observer_enabled ? &drive_config->sliding_mode_observer : 0);
        break;
    }
    case 0x1108:
        drive_config->actuator_peak_current_a = v;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0x2103:
    case 0x2104:
    case 0x2105: {
        const float old = drive_config->phase_scale_a;
        if (id == 0x2103)
            drive_config->board_shunt_ohm = v;
        if (id == 0x2104)
            drive_config->board_amp_gain = v;
        const float denom = drive_config->board_shunt_ohm * drive_config->board_amp_gain;
        const float next = id == 0x2105 ? v : (denom > 0.0f ? 1.0f / denom : 0.0f);
        if (next > 0.0f && old != next) {
            if (old > 0.0f)
                for (unsigned i = 0; i < 3; ++i)
                    drive_config->adc_current_scale_a[i] *= next / old;
            drive_config->phase_scale_a = next;
            drive_config->current.current_limit_a = current_limit(drive_config);
        }
        break;
    }
    case 0x2106:
        drive_config->offset_on_enable = v != 0;
        break;
    case 0x2107: {
        if (drive_config->sample_period_us > 0u) {
            const float count = v * 1000.0f / drive_config->sample_period_us;
            const float rounded = roundf(count);
            drive_config->offset_samples =
                (uint32_t)(rounded >= 1 && fabsf(count - rounded) <= count * 2e-7f ? rounded
                                                                                   : ceilf(count));
        }
        break;
    }
    case 0x2108:
        drive_config->offset_pwm_enabled = v != 0;
        break;
    case 0x2109:
        drive_config->offset_pwm_duty = v * 0.01f;
        break;
    case 0x2401: {
        const uint32_t old_sample = drive_config->sample_period_us;
        const float hz = v * 1000.0f;
        drive_config->board_pwm_hz = (uint32_t)roundf(hz);
        if (hz > 0.0f) {
            const uint32_t trig = drive_config->board_adc_trigger_divider
                                      ? drive_config->board_adc_trigger_divider
                                      : 1u;
            const uint32_t next_sample = (uint32_t)roundf(1000000.0f * (float)trig / hz);
            if (next_sample > 0u) {
                drive_config->sample_period_us = next_sample;
                if (old_sample > 0u) {
                    drive_config->control_interval_limit_us =
                        (uint32_t)roundf((float)drive_config->control_interval_limit_us *
                                         (float)next_sample / (float)old_sample);
                    if (drive_config->offset_samples > 0u) {
                        const float scaled = roundf((float)drive_config->offset_samples *
                                                    (float)old_sample / (float)next_sample);
                        drive_config->offset_samples =
                            scaled >= 1.0f ? (scaled <= 65536.0f ? (uint32_t)scaled : 65536u) : 1u;
                    }
                }
                if (drive_config->control_budget_us > next_sample)
                    drive_config->control_budget_us = next_sample;
                if (drive_config->foc_budget_us > 0u) {
                    const uint32_t budget = (uint32_t)floorf(
                        (float)next_sample * (1.0f - drive_config->foc_margin_percent * 0.01f));
                    drive_config->foc_budget_us = budget > 0u ? budget : 1u;
                    if (drive_config->foc_budget_us > drive_config->control_budget_us)
                        drive_config->foc_budget_us = drive_config->control_budget_us;
                }
            }
            drive_config->deadtime_fraction =
                fminf(0.1f, (float)drive_config->board_deadtime_ns * 1e-9f * hz);
            if (drive_config->board_pwm_hz > 40000u && drive_config->board_deadtime_ns > 0u) {
                const float ticks =
                    ceilf(2.0f * (float)drive_config->board_deadtime_ns / 5.0f) + 1.0f;
                const float floor_duty = ticks * hz / 200000000.0f;
                if (floor_duty > drive_config->modulation.duty_min)
                    drive_config->modulation.duty_min = floor_duty;
            }
        }
        break;
    }
    case 0x2402:
        drive_config->board_deadtime_ns = (uint32_t)roundf(v);
        if (drive_config->board_pwm_hz > 0u) {
            drive_config->deadtime_fraction =
                fminf(0.1f, v * 1e-9f * (float)drive_config->board_pwm_hz);
            if (drive_config->board_pwm_hz > 40000u && v > 0.0f) {
                const float ticks = ceilf(2.0f * v / 5.0f) + 1.0f;
                const float floor_duty = ticks * (float)drive_config->board_pwm_hz / 200000000.0f;
                if (floor_duty > drive_config->modulation.duty_min)
                    drive_config->modulation.duty_min = floor_duty;
            }
        }
        break;
    case 0x2501:
        drive_config->gate_driver_model = (uint32_t)roundf(v);
        drive_config->gate_driver_enable_level = drive_config->gate_driver_model == 1u ? 1u : 0u;
        break;
    case 0x2601: {
        const uint32_t next = (uint32_t)roundf(v);
        drive_config->encoder_uart_instance = next;
        if (drive_config->board_hardware_profile == 1u) {
            if (next == 0u) {
                drive_config->encoder_uart_tx = 0x60u;
                drive_config->encoder_uart_rx = 0x61u;
                drive_config->encoder_uart_de = 0x62u;
            } else if (next == 4u) {
                drive_config->encoder_uart_tx = 0x70u;
                drive_config->encoder_uart_rx = 0x71u;
                drive_config->encoder_uart_de = 0x72u;
            }
        } else if (next == 2u || next == 3u) {
            if (next == 2u) {
                drive_config->encoder_uart_tx = 0x45u;
                drive_config->encoder_uart_rx = 0x46u;
                drive_config->encoder_uart_de = 0x44u;
            } else {
                drive_config->encoder_uart_tx = 0x48u;
                drive_config->encoder_uart_rx = 0x49u;
                drive_config->encoder_uart_de = 0x4cu;
            }
            if (drive_config->torque_uart_instance == next) {
                const uint32_t other = next == 2u ? 3u : 2u;
                drive_config->torque_uart_instance = other;
                if (other == 2u) {
                    drive_config->torque_uart_tx = 0x45u;
                    drive_config->torque_uart_rx = 0x46u;
                    drive_config->torque_uart_de = 0x44u;
                } else {
                    drive_config->torque_uart_tx = 0x48u;
                    drive_config->torque_uart_rx = 0x49u;
                    drive_config->torque_uart_de = 0x4cu;
                }
            }
        }
        break;
    }
    case 0x2701: {
        const uint32_t next = (uint32_t)roundf(v);
        drive_config->torque_uart_instance = next;
        if (drive_config->board_hardware_profile == 0u && (next == 2u || next == 3u)) {
            if (next == 2u) {
                drive_config->torque_uart_tx = 0x45u;
                drive_config->torque_uart_rx = 0x46u;
                drive_config->torque_uart_de = 0x44u;
            } else {
                drive_config->torque_uart_tx = 0x48u;
                drive_config->torque_uart_rx = 0x49u;
                drive_config->torque_uart_de = 0x4cu;
            }
            if (drive_config->encoder_uart_instance == next) {
                const uint32_t other = next == 2u ? 3u : 2u;
                drive_config->encoder_uart_instance = other;
                if (other == 2u) {
                    drive_config->encoder_uart_tx = 0x45u;
                    drive_config->encoder_uart_rx = 0x46u;
                    drive_config->encoder_uart_de = 0x44u;
                } else {
                    drive_config->encoder_uart_tx = 0x48u;
                    drive_config->encoder_uart_rx = 0x49u;
                    drive_config->encoder_uart_de = 0x4cu;
                }
            }
        }
        break;
    }
    case 0x2102:
        drive_config->board_peak_current_a = v;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0xD401:
        drive_config->overvelocity_limit_rad_s = v;
        break;
    case 0xD402:
        drive_config->overvelocity_duration_us = (uint32_t)roundf(v * 1000.0f);
        break;
    case 0xD403:
        drive_config->oscillation_amplitude_a = v;
        break;
    case 0xD404:
        drive_config->oscillation_cycles = (uint32_t)roundf(v);
        break;
    case 0xD405:
        drive_config->oscillation_window_us = (uint32_t)roundf(v * 1000.0f);
        break;
    case 0xB102:
        drive_config->default_mode = (int32_t)roundf(v);
        drive_config->default_velocity_mode = drive_config->default_mode == 9;
        drive_config->default_pd_mode = drive_config->default_mode == -128;
        break;
    case 0xB103:
        drive_config->profile.trapezoid_forced = v == 0.0f;
        if (!drive_config->profile.trapezoid_forced && !drive_config->profile.smoothing_us)
            drive_config->profile.smoothing_us = 50000u;
        break;
    case 0xB10C:
        drive_config->profile.homing_method = (int32_t)roundf(v);
        break;
    case 0xA101:
        drive_config->profiling_enabled = v != 0;
        break;
    case 0xA102:
        drive_config->event_log_enabled = v != 0;
        break;
    case 0xD601:
        drive_config->adc_offset_tolerance = v * 0.01f;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0xD602:
        drive_config->adc_rail = v * 0.01f;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0xD603: {
        drive_config->foc_margin_percent = v;
        if (drive_config->sample_period_us > 0u) {
            const uint32_t budget =
                (uint32_t)floorf((float)drive_config->sample_period_us * (1.0f - v * 0.01f));
            drive_config->foc_budget_us = budget > 0u ? budget : 1u;
            if (drive_config->foc_budget_us > drive_config->control_budget_us)
                drive_config->foc_budget_us = drive_config->control_budget_us;
        }
        break;
    }
    case 0xD604:
        if (drive_config->sample_period_us > 0u) {
            const uint32_t limit_us =
                (uint32_t)roundf((float)drive_config->sample_period_us * v * 0.01f);
            drive_config->control_interval_limit_us = limit_us >= drive_config->sample_period_us
                                                          ? limit_us
                                                          : drive_config->sample_period_us;
        }
        break;
    case 0x3102:
        drive_config->current.kp_d = MATH_TAU * v * drive_config->current.inductance_d_h;
        drive_config->current.kp_q = MATH_TAU * v * drive_config->current.inductance_q_h;
        drive_config->current.ki = MATH_TAU * v * drive_config->current.resistance_ohm;
        break;
    case 0x3103:
        drive_config->current.feedforward = v != 0;
        break;
    case 0x3105:
        drive_config->current.angle_delay_cycles = v;
        break;
    case 0x3106:
        drive_config->current.deadtime_compensation = v;
        break;
    case 0x3101:
        drive_config->current_divider = (uint32_t)roundf(v);
        break;
    case 0x3104: {
        const int mode = (int)lroundf(v);
        drive_config->angle_source = mode == 2 ? ANGLE_SENSORLESS : ANGLE_ENCODER;
        break;
    }
    case 0x5102:
        drive_config->modulation.duty_max = v;
        break;
    case 0x5101:
        drive_config->modulation.method = (uint8_t)roundf(v);
        break;
#include "composition/sdo_catalog_feedback_write.inc"
    case 0x4503:
        drive_config->position.kp = v;
        break;
    case 0x4502:
        drive_config->position.full_closed_loop = v != 0.0f;
        break;
    case 0x4302:
    case 0x4304:
        drive_config->pd_kp = v;
        break;
    case 0x4303:
    case 0x4305:
        drive_config->pd_kd = v;
        break;
    case 0x9201:
        drive_config->calibration_current_a = v;
        break;
    case 0x9202: {
        const float denom = drive_config->pole_pairs * drive_config->ratio * v;
        if (denom > 0.0f)
            drive_config->calibration.sweep_s = MATH_THREE_PI / denom;
        break;
    }
    case 0x9102:
        drive_config->encoder_calibration_current_a = v;
        break;
    case 0x9103:
        drive_config->encoder_calibration_velocity_rad_s = v;
        break;
    case 0x9101:
        if (v == 0.0f) {
            drive_config->encoder_calibration_observer = ROTOR_OBSERVER_NONE;
        } else if (drive_config->sensorless.source == ROTOR_OBSERVER_SLIDING_MODE &&
                   drive_config->sliding_mode_observer_enabled) {
            drive_config->encoder_calibration_observer = ROTOR_OBSERVER_SLIDING_MODE;
        } else if (drive_config->flux_observer_enabled) {
            drive_config->encoder_calibration_observer = ROTOR_OBSERVER_FLUX;
        } else if (drive_config->sliding_mode_observer_enabled) {
            drive_config->encoder_calibration_observer = ROTOR_OBSERVER_SLIDING_MODE;
        } else {
            drive_config->encoder_calibration_observer = ROTOR_OBSERVER_FLUX;
        }
        break;
    case 0x9302:
        drive_config->friction_identification.velocity_rad_s = v;
        break;
    case 0x9303:
        drive_config->friction_heat_rate = v;
        break;
    case 0x9304:
        drive_config->friction_heat_limit_a = v;
        break;
    case 0x9301:
        drive_config->friction_identification.model = (uint32_t)v;
        break;
    case 0x7101:
        drive_config->torque.friction.gain = v;
        break;
    case 0x7102:
        drive_config->torque.friction.limit_a = v;
        break;
    case 0xE201:
        drive_config->torque.friction.coulomb_a = v;
        break;
    case 0xE202:
        drive_config->torque.friction.viscous_a_s = v;
        break;
    case 0xE203:
        drive_config->torque.friction.transition_rad_s = v;
        break;
    case 0xE204:
        drive_config->torque.friction.slew_a_s = v;
        break;
    case 0xE205:
        drive_config->torque.friction.static_positive_a = v;
        break;
    case 0xE206:
        drive_config->torque.friction.static_negative_a = v;
        break;
    case 0xE207:
        drive_config->torque.friction.stribeck_rad_s = v;
        break;
    case 0xE208:
        drive_config->torque.friction.sigma0_a_rad = v;
        break;
    case 0xE209:
        drive_config->torque.friction.sigma1_a_s_rad = v;
        break;
    case 0xDF01:
        drive_config->position_offset_rad = v;
        break;
    case 0x4202:
        drive_config->torque.controller.enabled = v != 0;
        break;
    case 0x4203:
        drive_config->torque.controller.kt = v;
        break;
    case 0x4204:
        drive_config->torque.controller.ks = v;
        break;
    case 0x4205:
        drive_config->torque.controller.kv = v;
        break;
    case 0x4207:
        drive_config->torque.controller.reference_cutoff_hz = v;
        break;
    case 0x4206:
        drive_config->torque.controller.slew_nm_s = v;
        break;
    case 0x4208:
        drive_config->torque.controller.measurement_cutoff_hz = v;
        break;
    case 0x4209:
        drive_config->torque.controller.rate_cutoff_hz = v;
        break;
    case 0x4210:
        drive_config->torque.controller.limit_nm = v;
        break;
    case 0x1403:
        drive_config->torque.sensor_gain = v;
        break;
    case 0x1404:
        drive_config->torque.residual.mode = (uint32_t)v;
        break;
    case 0x1405:
        drive_config->torque.residual.noise_nm = v;
        break;
    case 0xE401:
        drive_config->torque.zero_nm = v;
        break;
    case 0xE402:
        drive_config->torque.residual.model.positive_nm = v;
        break;
    case 0xE403:
        drive_config->torque.residual.model.stiffness_nm_rad = v;
        break;
    default:
        runtime_sdo_assign(drive_config, id, v);
        break;
    }
}

bool sdo_value_valid(const SdoDefinition *definition, float v) {
    const bool integer = (definition->flags & SDO_FLAG_INTEGER) != 0;
    return isfinite(v) && (!integer || v == floorf(v)) && v >= definition->minimum &&
           v <= definition->maximum && (definition->type != SDO_TYPE_BOOLEAN || v == 0 || v == 1);
}

static bool valid_pin_pad(uint32_t code) {
    const uint32_t port = (code >> 4u) & 0x0fu;
    const uint32_t pin = code & 0x0fu;
    if (code > 0xffu || port < 1u || port > 8u || pin > 15u)
        return false;
    switch (code) {
    case 0x1du:
    case 0x1eu:
    case 0x23u:
    case 0x3eu:
    case 0x3fu:
    case 0x80u:
    case 0x81u:
        return false;
    default:
        return true;
    }
}

static bool pin_in_list(uint32_t code, const uint8_t *list, unsigned count) {
    for (unsigned i = 0; i < count; ++i)
        if (list[i] == code)
            return true;
    return false;
}

static bool record_physical_pad(uint32_t *used, unsigned *count, uint32_t key) {
    for (unsigned i = 0; i < *count; ++i)
        if (used[i] == key)
            return false;
    if (*count >= 32u)
        return false;
    used[(*count)++] = key;
    return true;
}

static bool
valid_pwm_pins(uint32_t timer, const uint32_t pins[6], uint32_t *used, unsigned *count) {
    if (timer == 0u) {
        static const uint8_t hrtim[6] = {0x36u, 0x37u, 0x38u, 0x18u, 0x19u, 0x1au};
        for (unsigned i = 0; i < 6u; ++i)
            if (pins[i] != hrtim[i] || !record_physical_pad(used, count, pins[i]))
                return false;
        return true;
    }
    if (timer == 1u) {
        static const uint8_t c0[] = {0x18u, 0x59u};
        static const uint8_t c1[] = {0x17u, 0x2du, 0x58u};
        static const uint8_t c2[] = {0x19u, 0x5bu};
        static const uint8_t c3[] = {0x20u, 0x2eu, 0x5au};
        static const uint8_t c4[] = {0x1au, 0x5du};
        static const uint8_t c5[] = {0x21u, 0x2fu, 0x5cu};
        if (!pin_in_list(pins[0], c0, 2u) || !pin_in_list(pins[1], c1, 3u) ||
            !pin_in_list(pins[2], c2, 2u) || !pin_in_list(pins[3], c3, 3u) ||
            !pin_in_list(pins[4], c4, 2u) || !pin_in_list(pins[5], c5, 3u))
            return false;
    } else if (timer == 8u) {
        static const uint8_t c1[] = {0x15u, 0x17u, 0x8du};
        static const uint8_t c3[] = {0x20u, 0x2eu, 0x8eu};
        static const uint8_t c5[] = {0x21u, 0x2fu, 0x8fu};
        if (pins[0] != 0x36u || !pin_in_list(pins[1], c1, 3u) || pins[2] != 0x37u ||
            !pin_in_list(pins[3], c3, 3u) || pins[4] != 0x38u || !pin_in_list(pins[5], c5, 3u))
            return false;
    } else {
        return false;
    }
    for (unsigned i = 0; i < 6u; ++i)
        if (!record_physical_pad(used, count, pins[i]))
            return false;
    return true;
}

static bool valid_adc_pin_code(uint32_t code, uint32_t *used, unsigned *count) {
    const uint32_t ch = code >> 8u;
    const uint32_t pad = code & 0xffu;
    if (ch >= 20u || !valid_pin_pad(pad))
        return false;
    const uint32_t key = ((ch <= 1u ? 1u : 0u) << 8u) | pad;
    return record_physical_pad(used, count, key);
}

static bool valid_uart_pins(
    uint32_t inst, uint32_t tx, uint32_t rx, uint32_t de, uint32_t *used, unsigned *count) {
    static const uint8_t u2_tx[] = {0x12u, 0x45u};
    static const uint8_t u2_rx[] = {0x13u, 0x46u};
    static const uint8_t u2_de[] = {0x11u, 0x44u};
    static const uint8_t u3_tx[] = {0x2au, 0x3au, 0x48u};
    static const uint8_t u3_rx[] = {0x2bu, 0x3bu, 0x49u};
    static const uint8_t u3_de[] = {0x2eu, 0x4cu};
    if (inst == 2u) {
        if (!pin_in_list(tx, u2_tx, 2u) || !pin_in_list(rx, u2_rx, 2u) ||
            !pin_in_list(de, u2_de, 2u))
            return false;
    } else if (inst == 3u) {
        if (!pin_in_list(tx, u3_tx, 3u) || !pin_in_list(rx, u3_rx, 3u) ||
            !pin_in_list(de, u3_de, 2u))
            return false;
    } else {
        return false;
    }
    return record_physical_pad(used, count, tx) && record_physical_pad(used, count, rx) &&
           record_physical_pad(used, count, de);
}

static bool
valid_hpm_pwm_pins(uint32_t timer, const uint32_t pins[6], uint32_t *used, unsigned *count) {
    if (timer != 0u)
        return false;
    for (unsigned i = 0; i < 6u; ++i)
        if (pins[i] != 0xa0u + i || !record_physical_pad(used, count, pins[i]))
            return false;
    return true;
}

static bool valid_hpm_adc_pin_code(uint32_t code, uint32_t *used, unsigned *count) {
    static const uint16_t allowed[6] = {0x2d5u, 0x3d4u, 0x4ddu, 0x5dcu, 0x6deu, 0x7dfu};
    bool ok = false;
    for (unsigned i = 0; i < 6u; ++i)
        if (code == allowed[i])
            ok = true;
    return ok && record_physical_pad(used, count, code & 0xffu);
}

static bool valid_hpm_uart_pins(
    uint32_t inst, uint32_t tx, uint32_t rx, uint32_t de, uint32_t *used, unsigned *count) {
    if (inst == 0u) {
        if (tx != 0x60u || rx != 0x61u || de != 0x62u)
            return false;
    } else if (inst == 4u) {
        if (tx != 0x70u || rx != 0x71u || de != 0x72u)
            return false;
    } else {
        return false;
    }
    return record_physical_pad(used, count, tx) && record_physical_pad(used, count, rx) &&
           record_physical_pad(used, count, de);
}

enum {
    DRV8353_SOURCE_STEP_MA = 50u,
    DRV8353_SOURCE_VALID_MASK = 0x000F3DE7u
};

static bool drv8353_source_valid(uint32_t value) {
    if (value == 0u)
        return true;
    if (value < DRV8353_SOURCE_STEP_MA || value > 1000u || (value % DRV8353_SOURCE_STEP_MA) != 0u)
        return false;
    return ((DRV8353_SOURCE_VALID_MASK >> (value / DRV8353_SOURCE_STEP_MA - 1u)) & 1u) != 0u;
}

static bool drv8353_sink_valid(uint32_t value) {
    return value == 0u || ((value & 1u) == 0u && drv8353_source_valid(value >> 1u));
}

static bool drv8353_vds_valid(uint32_t value) {
    return value == 0u || (value >= 60u && value <= 100u && (value % 10u) == 0u) ||
           (value >= 200u && value <= 1000u && (value % 100u) == 0u) || value == 1500u ||
           value == 2000u;
}

static bool drv8353_deadtime_valid(uint32_t value) {
    return value == 0u || value == 50u || value == 100u || value == 200u || value == 400u;
}

static bool drv8353_deglitch_valid(uint32_t value) {
    return value <= 8u && (value & (value - 1u)) == 0u;
}

static bool startup_settings_valid(const DriveConfig *config) {
    const bool hpm = config->board_hardware_profile == 1u;
    if (config->state_machine != 0u)
        return false;
    if ((config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_HM)) &&
        config->profile.homing_method != 37)
        return false;
    const uint32_t clock = 100000000u;
    if (config->encoder_model > 2u)
        return false;
    if (config->encoder_baud && (config->encoder_baud < 9600u || config->encoder_baud > 6250000u ||
                                 clock % config->encoder_baud != 0u))
        return false;
    if (config->torque_sensor_baud) {
        const uint32_t baud = config->torque_sensor_baud;
        if (baud < 9600u || baud > 6250000u)
            return false;
        const uint32_t divider = (clock + baud / 2u) / baud;
        const uint32_t target = baud * divider;
        const uint32_t difference = target > clock ? target - clock : clock - target;
        if (divider < 16u || divider > 65535u || difference * 100u > target)
            return false;
    }
    if (config->board_ntc_model && (config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE)) {
        static const float low[] = {0, -50, -40, -30, -40};
        static const float high[] = {0, 300, 125, 230, 200};
        const uint32_t model = config->board_ntc_model;
        if (model > 4 || config->inverter_temperature.recovery_c < low[model] ||
            config->inverter_temperature.trip_c > high[model])
            return false;
    }
    if (config->encoder_motor_bits > 24u || config->encoder_output_bits > 24u)
        return false;
    if (config->motor_ntc_divider_ohm != 0.0f &&
        (!isfinite(config->motor_ntc_divider_ohm) || config->motor_ntc_divider_ohm < 1.0f ||
         config->motor_ntc_divider_ohm > 1000000.0f))
        return false;
    if (config->motor_ntc_model > 4u)
        return false;
    if (!config->motor_ntc_model && (config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE))
        return false;
    if (config->motor_ntc_model && (config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE)) {
        static const float low[] = {0, -50, -40, -30, -40};
        static const float high[] = {0, 300, 125, 230, 200};
        const uint32_t model = config->motor_ntc_model;
        if (config->motor_temperature.recovery_c < low[model] ||
            config->motor_temperature.trip_c > high[model])
            return false;
    }
    if (hpm) {
        if (config->board_pwm_hz &&
            (config->board_pwm_hz < 10000u || config->board_pwm_hz > 40000u ||
             200000000u % config->board_pwm_hz != 0u))
            return false;
        if (config->board_deadtime_ns < 100u || config->board_deadtime_ns > 2000u ||
            (config->board_deadtime_ns * 400u) % 1000u != 0u)
            return false;
        if (config->board_adc_bits && config->board_adc_bits != 16u)
            return false;
    } else {
        if (config->board_pwm_hz &&
            (config->board_pwm_hz < 10000u || config->board_pwm_hz > 100000u ||
             (200000000u % config->board_pwm_hz != 0u && 90000000u % config->board_pwm_hz != 0u)))
            return false;
        if (config->board_deadtime_ns > 2555u)
            return false;
        if (config->board_adc_bits && config->board_adc_bits != 8u &&
            config->board_adc_bits != 10u && config->board_adc_bits != 12u &&
            config->board_adc_bits != 14u && config->board_adc_bits != 16u)
            return false;
    }
    if (config->canfd_enabled) {
        if (config->canfd_node_id < 1u || config->canfd_node_id > 31u)
            return false;
        if (config->canfd_nominal_bps != 500000u && config->canfd_nominal_bps != 1000000u)
            return false;
        if (config->canfd_data_bps != 1000000u && config->canfd_data_bps != 2000000u &&
            config->canfd_data_bps != 4000000u && config->canfd_data_bps != 5000000u)
            return false;
    }
    uint32_t used_pads[32];
    unsigned used_count = 0u;
    if (hpm) {
        if (config->board_pwm_pins[0] &&
            !valid_hpm_pwm_pins(
                config->board_pwm_timer, config->board_pwm_pins, used_pads, &used_count))
            return false;
        for (unsigned i = 0; i < 6u; ++i)
            if (config->board_adc_pins[i] &&
                !valid_hpm_adc_pin_code(config->board_adc_pins[i], used_pads, &used_count))
                return false;
        if (config->gate_driver_configurable) {
            if (config->gate_driver_model != 0u || config->gate_driver_enable_level > 1u ||
                config->gate_driver_enable_pin != 0xc6u ||
                !record_physical_pad(used_pads, &used_count, config->gate_driver_enable_pin))
                return false;
        }
        if ((config->encoder_uart_tx || config->encoder_uart_instance) &&
            !valid_hpm_uart_pins(config->encoder_uart_instance,
                                 config->encoder_uart_tx,
                                 config->encoder_uart_rx,
                                 config->encoder_uart_de,
                                 used_pads,
                                 &used_count))
            return false;
        if ((config->torque_uart_tx || config->torque_uart_instance) &&
            !valid_hpm_uart_pins(config->torque_uart_instance,
                                 config->torque_uart_tx,
                                 config->torque_uart_rx,
                                 config->torque_uart_de,
                                 used_pads,
                                 &used_count))
            return false;
        return true;
    }
    if (config->board_pwm_pins[0] &&
        !valid_pwm_pins(config->board_pwm_timer, config->board_pwm_pins, used_pads, &used_count))
        return false;
    for (unsigned i = 0; i < 6u; ++i)
        if (config->board_adc_pins[i] &&
            !valid_adc_pin_code(config->board_adc_pins[i], used_pads, &used_count))
            return false;
    for (unsigned i = 0; i < 3u; ++i)
        if (config->board_terminal_adc_pins[i] &&
            !valid_adc_pin_code(config->board_terminal_adc_pins[i], used_pads, &used_count))
            return false;
    if (config->gate_driver_configurable) {
        if (config->gate_driver_model > 1u || config->gate_driver_enable_level > 1u ||
            !valid_pin_pad(config->gate_driver_enable_pin) ||
            !record_physical_pad(used_pads, &used_count, config->gate_driver_enable_pin))
            return false;
        if (config->gate_driver_model == 1u && config->gate_driver_enable_level != 1u)
            return false;
        if (!drv8353_source_valid(config->gate_driver_source_high_ma) ||
            !drv8353_sink_valid(config->gate_driver_sink_high_ma) ||
            !drv8353_source_valid(config->gate_driver_source_low_ma) ||
            !drv8353_sink_valid(config->gate_driver_sink_low_ma) ||
            !drv8353_deadtime_valid(config->gate_driver_deadtime_ns) ||
            !drv8353_vds_valid(config->gate_driver_vds_mv) ||
            !drv8353_deglitch_valid(config->gate_driver_deglitch_us))
            return false;
        if (config->gate_driver_spi_instance) {
            static const uint8_t spi2_sck[] = {0x1cu, 0x2au, 0x2du, 0x43u};
            static const uint8_t spi2_nss[] = {0x1bu, 0x24u, 0x29u, 0x2cu};
            static const uint8_t spi2_mosi[] = {0x2fu, 0x31u, 0x33u};
            static const uint8_t spi2_miso[] = {0x2eu, 0x32u};
            if (config->gate_driver_spi_instance != 2u ||
                !pin_in_list(config->gate_driver_spi_sck, spi2_sck, 4u) ||
                !pin_in_list(config->gate_driver_spi_nss, spi2_nss, 4u) ||
                !pin_in_list(config->gate_driver_spi_mosi, spi2_mosi, 3u) ||
                !pin_in_list(config->gate_driver_spi_miso, spi2_miso, 2u))
                return false;
            if (config->gate_driver_model == 1u &&
                (!record_physical_pad(used_pads, &used_count, config->gate_driver_spi_sck) ||
                 !record_physical_pad(used_pads, &used_count, config->gate_driver_spi_nss) ||
                 !record_physical_pad(used_pads, &used_count, config->gate_driver_spi_mosi) ||
                 !record_physical_pad(used_pads, &used_count, config->gate_driver_spi_miso)))
                return false;
        }
    }
    if (config->encoder_uart_instance && config->torque_uart_instance &&
        config->encoder_uart_instance == config->torque_uart_instance)
        return false;
    if (config->encoder_uart_instance && !valid_uart_pins(config->encoder_uart_instance,
                                                          config->encoder_uart_tx,
                                                          config->encoder_uart_rx,
                                                          config->encoder_uart_de,
                                                          used_pads,
                                                          &used_count))
        return false;
    if (config->torque_uart_instance && !valid_uart_pins(config->torque_uart_instance,
                                                         config->torque_uart_tx,
                                                         config->torque_uart_rx,
                                                         config->torque_uart_de,
                                                         used_pads,
                                                         &used_count))
        return false;
    return true;
}

static bool runtime_limits_valid(const DriveConfig *config) {
    if (!startup_settings_valid(config))
        return false;
    if (!config->current_divider || config->current_divider > 65536u ||
        (config->angle_source != ANGLE_ENCODER &&
         !(config->angle_source == ANGLE_SENSORLESS && config->sensorless.source &&
           (config->fault_enabled_mask & FAULT_SENSORLESS_CONTROL))) ||
        config->modulation.method > MODULATION_SPWM || !isfinite(config->adc_offset_tolerance) ||
        config->adc_offset_tolerance < 0.0f || !isfinite(config->adc_rail) ||
        config->adc_rail <= 0.0f || config->adc_offset_tolerance >= 0.5f - config->adc_rail)
        return false;
    if (config->sample_period_us > 0u && config->current.inductance_d_h > 0.0f) {
        const float bw = config->current.kp_d / (MATH_TAU * config->current.inductance_d_h);
        const float nyquist =
            500000.0f / ((float)config->sample_period_us * (float)config->current_divider);
        if (!isfinite(bw) || bw <= 0.0f || bw >= nyquist)
            return false;
    }
    if (config->default_mode != 0) {
        ControlMode decoded;
        if (!control_mode_decode((int8_t)config->default_mode, &decoded) ||
            !(config->supported_modes & CONTROL_MODE_BIT(decoded)))
            return false;
    }
    for (unsigned i = 0; i < TASK_COUNT; ++i)
        if (!config->task_period_us[i] || config->task_period_us[i] >= 0x80000000u ||
            !config->task_priority[i] || config->task_priority[i] > 15u)
            return false;
    if ((config->fault_enabled_mask & FAULT_COMMAND) && config->command_timeout_us > 0u &&
        config->task_period_us[TASK_COMMUNICATION] >= config->command_timeout_us)
        return false;
    const DetectionLimits *dl = &config->detection_limits;
    if (dl->phase_min_window_us > 0u && dl->phase_max_window_us <= dl->phase_min_window_us)
        return false;
    if (dl->encoder_single_us > 0u && dl->encoder_both_us < dl->encoder_single_us)
        return false;
    if (dl->friction_soak_us > 0u && (dl->friction_soak_us <= dl->friction_soak_min_us ||
                                      dl->friction_soak_us <= dl->friction_stable_us))
        return false;
    if (config->sensorless.source &&
        (config->sensorless.lock_us >= config->sensorless.timeout_us ||
         config->sensorless.hfi.lock_us >= config->sensorless.hfi.timeout_us))
        return false;
    if (config->board_rated_current_a > config->board_peak_current_a ||
        config->offset_samples > 65536u ||
        (config->phase_scale_a &&
         !(config->phase_scale_a >= .001f && config->phase_scale_a <= 1e6f)))
        return false;
    if (config->actuator_rated_current_a > config->actuator_peak_current_a ||
        config->motor_rated_velocity_rpm > config->motor_max_velocity_rpm ||
        config->rated_output_torque_nm > config->max_output_torque_nm ||
        !isfinite(config->motor_inertia_kg_m2) || config->motor_inertia_kg_m2 < 0.0f ||
        !isfinite(config->torque.dob.inertia_output_kg_m2) ||
        (config->torque.dob.cutoff_hz > 0.0f && !torque_dob_validate(&config->torque.dob)) ||
        !cogging_validate(&config->torque.cogging) ||
        !actuator_torque_validate(&config->torque_calibration) ||
        !actuator_stall_validate(&config->stall_curve) ||
        (torque_controller_configured(&config->torque.controller) &&
         !config->torque_calibration.count) ||
        (config->stall_enabled && config->stall_curve.count == 0u))
        return false;
    if (config->calibration_enabled && config->motor_max_velocity_rpm > 0 &&
        (!(config->calibration.sweep_s >= 0.01f && config->calibration.sweep_s <= 30.0f) ||
         sdo_config_value(config, 0x9202) > config->open_loop.velocity_limit_rad_s))
        return false;
    const ControlDividers *d = &config->loop_dividers;
    const float period = config->task_period_us[TASK_CONTROL];
    if (!d->torque || !d->velocity || !d->position || !d->pd ||
        period * d->torque * d->velocity * d->position > 1000000.0f ||
        period * d->torque * d->pd > 1000000.0f)
        return false;
    if (!(config->modulation.duty_min >= 0 && config->modulation.duty_max <= 1 &&
          config->modulation.duty_min < config->modulation.duty_max) ||
        !(config->bus_min_v >= 0 && config->bus_min_v < config->bus_max_v))
        return false;
    if ((config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) &&
        !temperature_validate(&config->motor_temperature))
        return false;
    if ((config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) &&
        !temperature_validate(&config->inverter_temperature))
        return false;
    if ((config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_PP)) &&
        config->profile.velocity_limit > config->open_loop.velocity_limit_rad_s)
        return false;
    return true;
}

bool sdo_config_valid(const DriveConfig *drive_config) {
    if (!runtime_limits_valid(drive_config))
        return false;
#include "composition/sdo_catalog_flux_validation.inc"
#include "composition/sdo_catalog_sliding_validation.inc"
    if (drive_config->torque.dob.gain > 0 &&
        drive_config->torque.dob.cutoff_hz * fmaxf(drive_config->torque.sensor_period_us,
                                                   drive_config->task_period_us[TASK_CONTROL] *
                                                       drive_config->loop_dividers.torque) >=
            100000.0f)
        return false;
    if (drive_config->sensorless.source &&
        ((drive_config->sensorless.source == 1 && !drive_config->flux_observer_enabled) ||
         (drive_config->sensorless.source == 2 && !drive_config->sliding_mode_observer_enabled) ||
         drive_config->sensorless.source > 2 || drive_config->sensorless.startup > 1 ||
         drive_config->sensorless.current_a > drive_config->current.current_limit_a ||
         drive_config->sensorless.hfi.polarity_current_a > drive_config->current.current_limit_a))
        return false;
    if (drive_config->actuator_peak_current_a != 0 || drive_config->board_peak_current_a != 0) {
        const float limit = current_limit(drive_config);
        if (!isfinite(drive_config->actuator_peak_current_a) ||
            drive_config->actuator_peak_current_a <= 0 ||
            !isfinite(drive_config->board_peak_current_a) ||
            drive_config->board_peak_current_a <= 0 || !isfinite(limit) || limit <= 0 ||
            fabsf(drive_config->current.current_limit_a - limit) > fmaxf(1e-6f, limit * 1e-6f))
            return false;
    }
    if (drive_config->harmonic_reducer_torque_ripple_identification_enabled &&
        (!harmonic_reducer_torque_ripple_identification_validate(
             &drive_config->harmonic_reducer_torque_ripple_identification) ||
         drive_config->harmonic_reducer_torque_ripple_identification.current_a >
             drive_config->current.current_limit_a ||
         drive_config->harmonic_reducer_torque_ripple_identification.velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s))
        return false;
    if (drive_config->friction_identification_enabled && drive_config->cogging_configured &&
        (!cogging_identification_validate(&drive_config->cogging_identification) ||
         drive_config->cogging_identification.current_a > drive_config->current.current_limit_a ||
         drive_config->cogging_identification.velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s))
        return false;
    if (drive_config->friction_identification_enabled && drive_config->friction_configured &&
        (!friction_identification_validate(&drive_config->friction_identification) ||
         drive_config->friction_identification.current_a > drive_config->current.current_limit_a ||
         drive_config->friction_identification.velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s))
        return false;
    if (!calibration_validate(&drive_config->calibration) ||
        !isfinite(drive_config->calibration_current_a) ||
        drive_config->calibration_current_a <= 0 ||
        drive_config->calibration_current_a > drive_config->current.current_limit_a)
        return false;
    if (drive_config->encoder_calibration_enabled &&
        (!isfinite(drive_config->encoder_calibration_current_a) ||
         drive_config->encoder_calibration_current_a <= 0 ||
         drive_config->encoder_calibration_current_a > drive_config->current.current_limit_a ||
         !isfinite(drive_config->encoder_calibration_velocity_rad_s) ||
         drive_config->encoder_calibration_velocity_rad_s <= 0 ||
         drive_config->encoder_calibration_velocity_rad_s >
             drive_config->open_loop.velocity_limit_rad_s ||
         drive_config->encoder_calibration_observer > ROTOR_OBSERVER_SLIDING_MODE ||
         (drive_config->encoder_calibration_observer &&
          (drive_config->velocity.kp <= 0 || drive_config->velocity.ki <= 0)) ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX &&
          (!drive_config->flux_observer_enabled ||
           drive_config->encoder_calibration_velocity_rad_s * drive_config->ratio *
                   drive_config->pole_pairs <=
               MATH_PI * drive_config->flux_observer.drift_cutoff_hz)) ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE &&
          (!drive_config->sliding_mode_observer_enabled ||
           drive_config->encoder_calibration_velocity_rad_s * drive_config->ratio *
                   drive_config->pole_pairs * drive_config->current.flux_wb <=
               2 * drive_config->sliding_mode_observer.signal_floor_v))))
        return false;
    if (!isfinite(drive_config->position.kp) || drive_config->position.kp < 0.0f ||
        !isfinite(drive_config->position.ki) || drive_config->position.ki < 0.0f ||
        !isfinite(drive_config->position.kd) || drive_config->position.kd < 0.0f ||
        !isfinite(drive_config->pd_kp) || drive_config->pd_kp < 0.0f ||
        !isfinite(drive_config->pd_kd) || drive_config->pd_kd < 0.0f)
        return false;
    if (drive_config->position.full_closed_loop &&
        !(drive_config->position_output_axis || drive_config->torque.zero_output_encoder))
        return false;
    if (!isfinite(drive_config->position_offset_rad))
        return false;
    if (!torque_control_validate(&drive_config->torque))
        return false;
    if (drive_config->torque.zero_enabled &&
        (!isfinite(drive_config->torque.zero.velocity_rad_s) ||
         drive_config->torque.zero.velocity_rad_s <= 0.0f ||
         drive_config->torque.zero.velocity_rad_s > drive_config->open_loop.velocity_limit_rad_s ||
         !isfinite(drive_config->torque.zero.travel_rad) ||
         drive_config->torque.zero.travel_rad <= 0.0f ||
         drive_config->torque.zero.travel_rad > MATH_TAU ||
         !isfinite(drive_config->torque.zero.current_a) ||
         drive_config->torque.zero.current_a < 0.0f ||
         drive_config->torque.zero.current_a > drive_config->current.current_limit_a))
        return false;
    if (!current_controller_validate(&drive_config->current))
        return false;
    if (drive_config->overvelocity_enabled && (!isfinite(drive_config->overvelocity_limit_rad_s) ||
                                               drive_config->overvelocity_limit_rad_s < 0.1f ||
                                               drive_config->overvelocity_limit_rad_s > 10000.0f ||
                                               drive_config->overvelocity_duration_us < 1000u ||
                                               drive_config->overvelocity_duration_us > 10000000u))
        return false;
    if (drive_config->oscillation_enabled &&
        (!isfinite(drive_config->oscillation_amplitude_a) ||
         drive_config->oscillation_amplitude_a < 0.1f ||
         drive_config->oscillation_amplitude_a > 500.0f || drive_config->oscillation_cycles < 2u ||
         drive_config->oscillation_cycles > 32u || drive_config->oscillation_window_us < 20000u ||
         drive_config->oscillation_window_us > 10000000u))
        return false;
#include "composition/sdo_catalog_feedback_validation.inc"
    return true;
}

void sdo_config_apply(DriveState *drive, const DriveConfig *drive_config) {
    const bool geometry_changed = drive->config.pole_pairs != drive_config->pole_pairs ||
                                  drive->config.ratio != drive_config->ratio;
    if (geometry_changed) {
        drive->aligned = false;
        drive->output_direction_ready = false;
        drive->mode_sequence++;
        drive->torque.residual = (TorqueResidualState){0};
        torque_control_reset_output(&drive->torque);
    }
    const TorqueResidualConfig *old = &drive->config.torque.residual;
    const TorqueResidualConfig *next = &drive_config->torque.residual;
    if (old->model.positive_nm != next->model.positive_nm ||
        old->model.stiffness_nm_rad != next->model.stiffness_nm_rad ||
        drive->config.torque.sensor_gain != drive_config->torque.sensor_gain ||
        drive->config.torque.zero_nm != drive_config->torque.zero_nm)
        drive->torque.residual = (TorqueResidualState){0};
    if (drive_config->torque.dob.gain == 0.0f ||
        drive->config.torque.dob.inertia_output_kg_m2 !=
            drive_config->torque.dob.inertia_output_kg_m2) {
        torque_dob_reset(&drive->torque.dob);
        drive->torque.compensation_nm = 0;
    }
    if (!drive_config->torque.thermal_gradient.configured) {
        torque_thermal_gradient_reset(&drive->torque.thermal_gradient);
        drive->torque.thermal_nm = 0;
    }
    if (drive->config.torque.controller.enabled != drive_config->torque.controller.enabled)
        torque_control_transition_loop(&drive->torque, &drive_config->torque);
    if (drive->config.torque.sensor_gain != drive_config->torque.sensor_gain ||
        drive->config.torque.zero_nm != drive_config->torque.zero_nm) {
        torque_filter_reset(&drive->torque.report_filter);
        torque_controller_reset(&drive->torque.controller);
        torque_control_reset_output(&drive->torque);
        drive->torque.sample_ready = drive->torque.valid = false;
    }
    bool tracking_changed = geometry_changed || drive->config.torque.filter.tracking_q !=
                                                    drive_config->torque.filter.tracking_q;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        tracking_changed |= drive->config.torque.filter.motor_orders[i] !=
                            drive_config->torque.filter.motor_orders[i];
    if (tracking_changed) {
        for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
            drive->torque.report_filter.tracking[i] = (TorqueNotchState){0};
        torque_dob_reset(&drive->torque.dob);
    }
    if (drive->config.overvelocity_limit_rad_s != drive_config->overvelocity_limit_rad_s ||
        drive->config.overvelocity_duration_us != drive_config->overvelocity_duration_us) {
        drive->overvelocity_elapsed_us = 0u;
    }
    if (drive->config.oscillation_amplitude_a != drive_config->oscillation_amplitude_a ||
        drive->config.oscillation_cycles != drive_config->oscillation_cycles ||
        drive->config.oscillation_window_us != drive_config->oscillation_window_us) {
        memset(&drive->oscillation_cmd, 0, sizeof(drive->oscillation_cmd));
        memset(&drive->oscillation_meas, 0, sizeof(drive->oscillation_meas));
    }
    if (drive->config.position.full_closed_loop != drive_config->position.full_closed_loop) {
        drive->position_origin_ready = false;
        drive->position_turn_offset_rad = 0.0;
        drive->motion.initialized = false;
        drive->motion_requested = false;
    }
    if (memcmp(&drive->config.stall_curve, &drive_config->stall_curve, sizeof(StallCurve)))
        drive->stall_accumulator = 0.0f;
    if (memcmp(&drive->config.torque_calibration,
               &drive_config->torque_calibration,
               sizeof(TorqueCalibration))) {
        torque_controller_reset(&drive->torque.controller);
        torque_control_reset_output(&drive->torque);
    }
    if (memcmp(&drive->config.loop_dividers, &drive_config->loop_dividers, sizeof(ControlDividers)))
        drive->control_timing = (ControlTiming){0};
    drive->config = *drive_config;
    if (drive->config.detection_limits.phase_min_window_us == 0u)
        drive->config.detection_limits = detection_limits_defaults();
    runtime_detection_limits = drive->config.detection_limits;
#include "composition/sdo_catalog_feedback_apply.inc"
}

static void add(SdoService *sdo,
                const DriveConfig *drive_config,
                uint32_t id,
                uint32_t type,
                uint32_t flags,
                const char *group,
                const char *name,
                const char *unit,
                float lo,
                float hi) {
    if (sdo->count >= SDO_MAX_ENTRIES || !id || id > 0xffffu)
        return;
    const uint16_t key = (uint16_t)id;
    unsigned lo_idx = 0u, hi_idx = sdo->count;
    while (lo_idx < hi_idx) {
        const unsigned mid = lo_idx + (hi_idx - lo_idx) / 2u;
        if (sdo->definitions[mid].id == key)
            return;
        if (sdo->definitions[mid].id < key)
            lo_idx = mid + 1u;
        else
            hi_idx = mid;
    }
    unsigned at = sdo->count++;
    while (at > lo_idx) {
        sdo->definitions[at] = sdo->definitions[at - 1u];
        --at;
    }
    sdo->definitions[at] = (SdoDefinition){key,
                                           (uint8_t)type,
                                           (uint8_t)flags,
                                           name,
                                           group,
                                           unit,
                                           lo,
                                           hi,
                                           sdo_config_value(drive_config, id)};
}

void sdo_catalog_init(SdoService *sdo, const DriveConfig *limits) {
    runtime_sdo_init(sdo, limits);
    if (limits->torque.sensor_enabled && limits->torque.thermal_gradient.configured) {
        add(sdo, limits, 0x7301, SDO_TYPE_FLOAT32, 0, "力矩传感器热梯度补偿", "增益", "", 0, 5);
        add(sdo,
            limits,
            0x7302,
            SDO_TYPE_FLOAT32,
            0,
            "力矩传感器热梯度补偿",
            "电机温差系数",
            "N*m/C",
            -1.0f,
            1.0f);
        add(sdo,
            limits,
            0x7303,
            SDO_TYPE_FLOAT32,
            0,
            "力矩传感器热梯度补偿",
            "热传导时间常数",
            "s",
            5.0f,
            1800.0f);
        add(sdo,
            limits,
            0x7304,
            SDO_TYPE_FLOAT32,
            0,
            "力矩传感器热梯度补偿",
            "减速器发热系数",
            "N*m*s^2/rad^2",
            -1.0f,
            1.0f);
        add(sdo,
            limits,
            0x7305,
            SDO_TYPE_FLOAT32,
            0,
            "力矩传感器热梯度补偿",
            "减速器散热时间常数",
            "s",
            10.0f,
            3600.0f);
        add(sdo,
            limits,
            0x7306,
            SDO_TYPE_FLOAT32,
            0,
            "力矩传感器热梯度补偿",
            "力矩限幅",
            "N*m",
            0.0f,
            10.0f);
    }
    const float observer_hz = 1000000.0f / (MATH_TAU * limits->sample_period_us);
    if (limits->flux_observer_enabled) {
        add(sdo,
            limits,
            0x6105,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "磁链锁相环带宽",
            "Hz",
            .001f,
            .25f * observer_hz);
    }
    if (limits->sliding_mode_observer_enabled) {
        add(sdo,
            limits,
            0x6103,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "滑模注入幅值",
            "V",
            nextafterf(limits->sliding_mode_observer.signal_floor_v, INFINITY),
            10000);
        add(sdo,
            limits,
            0x6104,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "滑模锁相环带宽",
            "Hz",
            .001f,
            .25f * observer_hz);
    }
    if (limits->sensorless.source) {
        add(sdo,
            limits,
            0x6102,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
            "无感控制",
            "零速启动",
            "",
            0,
            1);
        add(sdo,
            limits,
            0x6101,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
            "无感控制",
            "观测器",
            "",
            limits->flux_observer_enabled ? 1 : 2,
            limits->sliding_mode_observer_enabled ? 2 : 1);
        add(sdo,
            limits,
            0x6106,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "强拖 d 轴电流",
            "A",
            .001f,
            current_capacity(limits));
        add(sdo,
            limits,
            0x6107,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "切换电频率",
            "Hz",
            2,
            1000);
        add(sdo,
            limits,
            0x6108,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "启动加速度",
            "Hz/s",
            .01f,
            1000);
        add(sdo,
            limits,
            0x6109,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "切换时长",
            "ms",
            100,
            5000);
        add(sdo,
            limits,
            0x610A,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "注入频率",
            "Hz",
            500,
            500000.0f / (limits->sample_period_us * limits->current_divider));
        add(sdo,
            limits,
            0x610B,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "注入电压",
            "V",
            .01f,
            15);
        add(sdo,
            limits,
            0x610C,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "无感控制",
            "极性检测电流",
            "A",
            .01f,
            current_capacity(limits));
    }
    const float temperature_hz = 450000.0f / fmaxf(1, limits->task_period_us[TASK_TEMPERATURE]);
    if (limits->motor_temperature_cutoff_hz > 0.0f)
        add(sdo,
            limits,
            0x8101,
            SDO_TYPE_FLOAT32,
            0,
            "温度低通滤波器",
            "电机",
            "Hz",
            .001f,
            temperature_hz);
    if (limits->inverter_temperature_cutoff_hz > 0.0f)
        add(sdo,
            limits,
            0x8102,
            SDO_TYPE_FLOAT32,
            0,
            "温度低通滤波器",
            "驱动板",
            "Hz",
            .001f,
            temperature_hz);
    if (limits->torque.filter.cutoff_hz > 0)
        add(sdo,
            limits,
            0x8201,
            SDO_TYPE_FLOAT32,
            0,
            "负载力矩低通滤波器",
            "截止频率",
            "Hz",
            .001f,
            450000.0f / fmaxf(1,
                              fmaxf(limits->torque.sensor_period_us,
                                    limits->task_period_us[TASK_CONTROL])));
    if (limits->torque.tracking_filter_configured) {
        add(sdo,
            limits,
            0x8309,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "谐波减速机力矩倍频动态陷波器",
            "Q",
            "",
            .1f,
            1000);
        const char *names[TORQUE_FILTER_NOTCHES] = {
            "倍频 1", "倍频 2", "倍频 3", "倍频 4", "倍频 5", "倍频 6", "倍频 7", "倍频 8"};
        for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
            add(sdo,
                limits,
                0x8301u + i,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED,
                "谐波减速机力矩倍频动态陷波器",
                names[i],
                "",
                0,
                1000);
    }
    if (torque_controller_configured(&limits->torque.controller)) {
        add(sdo,
            limits,
            0x420A,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "电机轴速度低通",
            "Hz",
            1,
            200);
        add(sdo,
            limits,
            0x420B,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "输出轴速度低通",
            "Hz",
            0,
            200);
    }
    if (limits->actuator_peak_current_a > 0 && limits->board_peak_current_a > 0) {
        const float capacity = current_capacity(limits);
        add(sdo,
            limits,
            0x1108,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "电机参数",
            "峰值相电流",
            "A",
            .001f,
            fmaxf(limits->actuator_peak_current_a, capacity));
        add(sdo,
            limits,
            0x2102,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "电流采样",
            "峰值相电流",
            "A",
            .001f,
            fmaxf(limits->board_peak_current_a, capacity));
    }
    add(sdo,
        limits,
        SDO_TORQUE_TABLE_ID,
        SDO_TYPE_CURVE,
        SDO_FLAG_DISABLED,
        "电流力矩数据",
        "电流力矩数据",
        "组",
        0,
        (float)ACTUATOR_TORQUE_POINTS);
    add(sdo,
        limits,
        SDO_STALL_TABLE_ID,
        SDO_TYPE_CURVE,
        SDO_FLAG_DISABLED,
        "堵转数据",
        "堵转数据",
        "组",
        0,
        (float)ACTUATOR_STALL_POINTS);
    if (limits->board_shunt_ohm > 0 && limits->board_amp_gain > 0 && limits->phase_scale_a > 0) {
        add(sdo,
            limits,
            0x2103,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_REBOOT,
            "电流采样",
            "采样电阻",
            "Ω",
            1e-7f,
            100);
        add(sdo,
            limits,
            0x2104,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_REBOOT,
            "电流采样",
            "电流运放增益",
            "倍",
            .001f,
            10000);
        add(sdo,
            limits,
            0x2105,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_REBOOT,
            "电流采样",
            "相电流满量程",
            "A",
            .001f,
            1e6f);
    }
    if (limits->offset_samples && limits->sample_period_us) {
        add(sdo,
            limits,
            0x2106,
            SDO_TYPE_BOOLEAN,
            SDO_FLAG_DISABLED,
            "电流采样",
            "每次使能前采集零偏",
            "",
            0,
            1);
        add(sdo,
            limits,
            0x2107,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_REBOOT,
            "电流采样",
            "零偏采样时长",
            "ms",
            .001f,
            65536.f * limits->sample_period_us / 1000.f);
        add(sdo,
            limits,
            0x2108,
            SDO_TYPE_BOOLEAN,
            SDO_FLAG_DISABLED,
            "电流采样",
            "采集时开启 PWM",
            "",
            0,
            1);
        add(sdo,
            limits,
            0x2109,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "电流采样",
            "PWM 占空比",
            "%",
            0,
            100);
    }
    if (limits->overvelocity_enabled) {
        add(sdo,
            limits,
            0xD401,
            SDO_TYPE_FLOAT32,
            0,
            "超速保护",
            "超速阈值",
            "rad/s",
            0.1f,
            10000.0f);
        add(sdo,
            limits,
            0xD402,
            SDO_TYPE_FLOAT32,
            0,
            "超速保护",
            "超速触发时间",
            "ms",
            1.0f,
            10000.0f);
    }
    if (limits->oscillation_enabled) {
        add(sdo,
            limits,
            0xD403,
            SDO_TYPE_FLOAT32,
            0,
            "振荡保护",
            "振荡电流阈值",
            "A",
            0.1f,
            fmaxf(0.1f, current_capacity(limits)));
        add(sdo,
            limits,
            0xD404,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_INTEGER,
            "振荡保护",
            "振荡触发周数",
            "",
            2.0f,
            32.0f);
        add(sdo,
            limits,
            0xD405,
            SDO_TYPE_FLOAT32,
            0,
            "振荡保护",
            "振荡检测窗口",
            "ms",
            20.0f,
            10000.0f);
    }
    if (limits->friction_configured) {
        add(sdo, limits, 0x7101, SDO_TYPE_FLOAT32, 0, "摩擦与齿槽补偿", "摩擦增益", "", 0, 2);
        add(sdo,
            limits,
            0x7102,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽补偿",
            "摩擦 q 轴电流限幅",
            "A",
            .000001f,
            1e6f);
        add(sdo,
            limits,
            0xE201,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "库仑摩擦",
            "A",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE202,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "黏滞系数",
            "A*s/rad",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE203,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "过渡速度",
            "rad/s",
            .000001f,
            1e6f);
        add(sdo,
            limits,
            0xE204,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "变化率",
            "A/s",
            .000001f,
            1e9f);
        add(sdo,
            limits,
            0xE205,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "正向静摩擦",
            "A",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE206,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "反向静摩擦",
            "A",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE207,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "Stribeck 速度",
            "rad/s",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE208,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "LuGre 刚度",
            "A/rad",
            0,
            1e6f);
        add(sdo,
            limits,
            0xE209,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "摩擦辨识",
            "LuGre 阻尼",
            "A*s/rad",
            0,
            1e6f);
    }
    if (limits->harmonic_reducer_torque_harmonic_configured) {
        add(sdo, limits, 0x7201, SDO_TYPE_FLOAT32, 0, "谐波减速机力矩倍频补偿", "增益", "", 0, 2);
        add(sdo,
            limits,
            0x7202,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "谐波减速机力矩倍频补偿",
            "力矩限幅",
            "N*m",
            .000001f,
            1e6f);
        add(sdo,
            limits,
            0xE301,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "谐波减速机力矩倍频辨识",
            "采样延迟",
            "us",
            0,
            1e6f);
        const char *names[HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS] = {"电机轴 1 阶 cos",
                                                                     "电机轴 1 阶 sin",
                                                                     "电机轴 2 阶 cos",
                                                                     "电机轴 2 阶 sin",
                                                                     "电机轴 4 阶 cos",
                                                                     "电机轴 4 阶 sin",
                                                                     "电机轴 8 阶 cos",
                                                                     "电机轴 8 阶 sin",
                                                                     "电机轴 20 阶 cos",
                                                                     "电机轴 20 阶 sin",
                                                                     "输出轴 2 阶 cos",
                                                                     "输出轴 2 阶 sin"};
        for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS; ++i)
            add(sdo,
                limits,
                0xE302u + i,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
                "谐波减速机力矩倍频辨识",
                names[i],
                "N*m",
                -1e6f,
                1e6f);
    }
    if (limits->harmonic_reducer_torque_ripple_identification_enabled) {
        add(sdo,
            limits,
            0x9401,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "谐波减速机力矩倍频辨识",
            "辨识速度",
            "rad/s",
            .01f,
            limits->open_loop.velocity_limit_rad_s);
        add(sdo,
            limits,
            0x9402,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "谐波减速机力矩倍频辨识",
            "q 轴电流限幅",
            "A",
            .01f,
            limits->current.current_limit_a);
    }
    if (limits->torque.zero_enabled) {
        const float min_travel =
            fmaxf(.025f, 4.0f * limits->torque.zero.position_tolerance_rad + .0001f);
        add(sdo,
            limits,
            0x9501,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩传感器零位校准",
            "校准速度",
            "rad/s",
            .001f,
            limits->open_loop.velocity_limit_rad_s);
        add(sdo,
            limits,
            0x9502,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩传感器零位校准",
            "往返行程",
            "rad",
            min_travel,
            MATH_TAU);
        add(sdo,
            limits,
            0x9503,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩传感器零位校准",
            "q 轴电流限幅",
            "A",
            .01f,
            limits->current.current_limit_a);
    }
    if (limits->cogging_configured) {
        add(sdo, limits, 0x7103, SDO_TYPE_FLOAT32, 0, "摩擦与齿槽补偿", "齿槽增益", "", 0, 2);
        add(sdo,
            limits,
            0x7104,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽补偿",
            "齿槽 q 轴电流限幅",
            "A",
            .000001f,
            1e6f);
    }
    if (limits->friction_identification_enabled && limits->cogging_configured) {
        add(sdo,
            limits,
            0x9305,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽辨识",
            "q 轴电流限幅",
            "A",
            .01f,
            limits->current.current_limit_a);
    }
    if (limits->friction_identification_enabled && limits->friction_configured) {
        add(sdo,
            limits,
            0x9301,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
            "摩擦与齿槽辨识",
            "辨识模型",
            "",
            0,
            2);
        add(sdo,
            limits,
            0x9302,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽辨识",
            "速度限幅",
            "rad/s",
            .02f,
            limits->open_loop.velocity_limit_rad_s);
        add(sdo,
            limits,
            0x9303,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽辨识",
            "目标温升率",
            "°C/s",
            .04f,
            .45f);
        add(sdo,
            limits,
            0x9304,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "摩擦与齿槽辨识",
            "d 轴电流限幅",
            "A",
            0,
            fminf(22, limits->current.current_limit_a));
    }
    if (limits->supported_modes &
        (CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_CSP))) {
        add(sdo, limits, 0x4502, SDO_TYPE_BOOLEAN, SDO_FLAG_DISABLED, "位置环", "全闭环", "", 0, 1);
        add(sdo, limits, 0x4503, SDO_TYPE_FLOAT32, 0, "位置环", "Kp", "1/s", 0, 1000);
    }
    if (limits->pd_enabled) {
        const bool torque_units = limits->torque_calibration.count != 0u;
        const uint32_t base = torque_units ? 0x4304u : 0x4302u;
        add(sdo,
            limits,
            base,
            SDO_TYPE_FLOAT32,
            0,
            "PD环",
            "Kp",
            torque_units ? "N*m/rad" : "A/rad",
            0,
            1000);
        add(sdo,
            limits,
            base + 1u,
            SDO_TYPE_FLOAT32,
            0,
            "PD环",
            "Kd",
            torque_units ? "N*m/(rad/s)" : "A/(rad/s)",
            0,
            1000);
    }
    if (limits->output_zero_enabled)
        add(sdo,
            limits,
            0xDF01,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "其他",
            "输出轴零位",
            "rad",
            -1e9f,
            1e9f);
    if (torque_controller_configured(&limits->torque.controller)) {
        add(sdo, limits, 0x4202, SDO_TYPE_BOOLEAN, 0, "力矩环", "力矩闭环", "", 0, 1);
        add(sdo,
            limits,
            0x4207,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "指令低通",
            "Hz",
            0,
            200);
        add(sdo,
            limits,
            0x4206,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "指令变化率",
            "N*m/s",
            0,
            1000);
        add(sdo,
            limits,
            0x4208,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "测量低通",
            "Hz",
            0,
            450);
        add(sdo,
            limits,
            0x4209,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩环",
            "微分低通",
            "Hz",
            0,
            450);
        add(sdo, limits, 0x4203, SDO_TYPE_FLOAT32, 0, "力矩环", "Kt", "", 0, 1000);
        add(sdo, limits, 0x4204, SDO_TYPE_FLOAT32, 0, "力矩环", "Ks", "s", 0, 100);
        add(sdo, limits, 0x4205, SDO_TYPE_FLOAT32, 0, "力矩环", "Kv", "N*m/(rad/s)", 0, 1000);
    }
    if (torque_controller_configured(&limits->torque.controller) &&
        limits->torque.dob.inertia_output_kg_m2 > 0) {
        const float period =
            fmaxf(limits->torque.sensor_period_us,
                  limits->task_period_us[TASK_CONTROL] * limits->loop_dividers.torque);
        add(sdo, limits, 0x420C, SDO_TYPE_FLOAT32, 0, "力矩环", "DOB 增益", "", 0, 1);
        add(sdo,
            limits,
            0x420D,
            SDO_TYPE_FLOAT32,
            0,
            "力矩环",
            "DOB 截止频率",
            "Hz",
            .001f,
            99000.0f / fmaxf(1, period));
        add(sdo, limits, 0x420E, SDO_TYPE_FLOAT32, 0, "力矩环", "DOB 变化率限幅", "N*m/s", 0, 1000);
        add(sdo,
            limits,
            0x420F,
            SDO_TYPE_FLOAT32,
            0,
            "力矩环",
            "DOB 力矩限幅",
            "N*m",
            .000001f,
            1e6f);
    }
    if (torque_controller_configured(&limits->torque.controller) ||
        limits->torque_calibration.count != 0u) {
        add(sdo, limits, 0x4210, SDO_TYPE_FLOAT32, 0, "力矩环", "力矩限幅", "N*m", 0, 1e6f);
    }
    if (limits->torque.sensor_enabled) {
        add(sdo,
            limits,
            0x1403,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "力矩传感器",
            "增益系数",
            "",
            -1000,
            1000);
        add(sdo,
            limits,
            0xE401,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
            "力矩传感器零位校准",
            "标零结果",
            "N*m",
            -1e6f,
            1e6f);
        if (limits->torque.zero.output_step_rad > 0) {
            add(sdo,
                limits,
                0x1404,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
                "力矩传感器",
                "上报补偿",
                "",
                0,
                2);
            add(sdo,
                limits,
                0xE402,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
                "力矩传感器零位校准",
                "正向残余",
                "N*m",
                -1e6f,
                1e6f);
            add(sdo,
                limits,
                0xE403,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED | SDO_FLAG_CALIBRATION,
                "力矩传感器零位校准",
                "辨识刚度",
                "N*m/rad",
                0,
                1e6f);
            add(sdo,
                limits,
                0x1405,
                SDO_TYPE_FLOAT32,
                SDO_FLAG_DISABLED,
                "力矩传感器",
                "上报零点噪声带",
                "N*m",
                0,
                .1f);
        }
    }
    const float current_nyquist =
        500000.0f / ((float)limits->sample_period_us * limits->current_divider);
    add(sdo,
        limits,
        0x3101,
        SDO_TYPE_FLOAT32,
        SDO_FLAG_DISABLED | SDO_FLAG_INTEGER | SDO_FLAG_REBOOT,
        "电流环",
        "PWM 分频系数",
        "",
        1,
        65536);
    add(sdo,
        limits,
        0x3102,
        SDO_TYPE_FLOAT32,
        0,
        "电流环",
        "带宽",
        "Hz",
        0.001f,
        nextafterf(current_nyquist, 0));
    add(sdo, limits, 0x3103, SDO_TYPE_BOOLEAN, SDO_FLAG_DISABLED, "电流环", "电压前馈", "", 0, 1);
    const bool sensorless_ready =
        limits->sensorless.source && (limits->fault_enabled_mask & FAULT_SENSORLESS_CONTROL);
    add(sdo,
        limits,
        0x3104,
        SDO_TYPE_FLOAT32,
        sensorless_ready ? SDO_FLAG_INTEGER
                         : (SDO_FLAG_DISABLED | SDO_FLAG_INTEGER | SDO_FLAG_REBOOT),
        "电流环",
        "电角度源",
        "",
        1,
        sensorless_ready ? 2 : 1);
    add(sdo,
        limits,
        0x3105,
        SDO_TYPE_FLOAT32,
        SDO_FLAG_DISABLED,
        "电流环",
        "角度延迟补偿",
        "周期",
        0,
        100);
    add(sdo, limits, 0x3106, SDO_TYPE_FLOAT32, 0, "电流环", "死区补偿", "", 0, 2.0f);
    add(sdo,
        limits,
        0x5101,
        SDO_TYPE_FLOAT32,
        SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
        "调制器",
        "调制方式",
        "",
        0,
        1);
    add(sdo, limits, 0x5102, SDO_TYPE_FLOAT32, 0, "调制器", "最大占空比", "", 0, 1.0f);
    add(sdo, limits, 0xA101, SDO_TYPE_BOOLEAN, 0, "调度器", "模块耗时测量", "", 0, 1);
    add(sdo, limits, 0xA102, SDO_TYPE_BOOLEAN, 0, "调度器", "运行事件记录", "", 0, 1);
#include "composition/sdo_catalog_feedback_definitions.inc"
    if (limits->calibration_enabled) {
        add(sdo,
            limits,
            0x9201,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "电角度零位校准",
            "强拖 d 轴电流",
            "A",
            0.001f,
            limits->current.current_limit_a);
        const float coefficient = MATH_THREE_PI / (limits->pole_pairs * limits->ratio);
        add(sdo,
            limits,
            0x9202,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "电角度零位校准",
            "校准速度",
            "rad/s",
            coefficient / 30.0f,
            fminf(coefficient / 0.01f, limits->open_loop.velocity_limit_rad_s));
    }
    if (limits->encoder_calibration_enabled) {
        const bool sensorless_cal_available =
            (limits->flux_observer_enabled || limits->sliding_mode_observer_enabled) &&
            limits->velocity.kp > 0 && limits->velocity.ki > 0;
        add(sdo,
            limits,
            0x9101,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
            "编码器校准",
            "校准方式",
            "",
            0,
            sensorless_cal_available ? 1 : 0);
        add(sdo,
            limits,
            0x9102,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "编码器校准",
            "强拖 d 轴电流",
            "A",
            0.001f,
            limits->current.current_limit_a);
        add(sdo,
            limits,
            0x9103,
            SDO_TYPE_FLOAT32,
            SDO_FLAG_DISABLED,
            "编码器校准",
            "校准速度",
            "rad/s",
            0.001f,
            limits->open_loop.velocity_limit_rad_s);
    }
}
