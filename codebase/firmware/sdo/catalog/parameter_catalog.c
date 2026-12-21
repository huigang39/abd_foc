#include "parameter_internal.h"
#include <math.h>

__attribute__((noinline)) static void add(Parameters *,
                                          const DriveConfig *,
                                          uint32_t,
                                          uint32_t,
                                          uint32_t,
                                          const char *,
                                          const char *,
                                          const char *,
                                          float,
                                          float);

#include "runtime_parameters.h"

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

float parameter_config_value(const DriveConfig *drive_config, uint32_t id) {
    if (id >= 0x6504u && id <= 0x650fu) {
        const unsigned slot = id - 0x6504u;
        return slot & 1u ? drive_config->torque.harmonic.sine_nm[slot / 2u]
                         : drive_config->torque.harmonic.cosine_nm[slot / 2u];
    }
    if (id >= 0x6412u && id <= 0x6419u)
        return drive_config->torque.filter.motor_orders[id - 0x6412u];
    switch (id) {
    case 0x6701:
        return drive_config->torque.dob.gain;
    case 0x6702:
        return drive_config->torque.dob.cutoff_hz;
    case 0x6703:
        return drive_config->torque.dob.limit_nm;
    case 0x6704:
        return drive_config->torque.dob.slew_nm_s;
    case 0x6a01:
        return drive_config->torque.vibration_damping.gain;
    case 0x6a02:
        return drive_config->torque.vibration_damping.rate_gain;
    case 0x6a03:
        return drive_config->torque.vibration_damping.velocity_gain;
    case 0x6a04:
        return drive_config->torque.vibration_damping.highpass_hz;
    case 0x6a05:
        return drive_config->torque.vibration_damping.lowpass_hz;
    case 0x6a06:
        return drive_config->torque.vibration_damping.limit_nm;
    case 0x7002:
        return drive_config->torque.dob.inertia_output_kg_m2 /
               (drive_config->ratio * drive_config->ratio);
    case 0x6802:
        return drive_config->flux_observer.pll_bandwidth_hz;
    case 0x6901:
        return drive_config->sliding_mode_observer.gain_v;
    case 0x6904:
        return drive_config->sliding_mode_observer.pll_bandwidth_hz;
    case 0x6601:
        return drive_config->sensorless.startup;
    case 0x6602:
        return drive_config->sensorless.source;
    case 0x6603:
        return drive_config->sensorless.current_a;
    case 0x6604:
        return drive_config->sensorless.switch_rad_s / 6.283185307179586f;
    case 0x6605:
        return drive_config->sensorless.acceleration_rad_s2 / 6.283185307179586f;
    case 0x6606:
        return drive_config->sensorless.blend_s * 1000;
    case 0x6607:
        return drive_config->sensorless.hfi.frequency_hz;
    case 0x6608:
        return drive_config->sensorless.hfi.voltage_v;
    case 0x6609:
        return drive_config->sensorless.hfi.polarity_current_a;

    case 0x6501:
        return drive_config->torque.harmonic.gain;
    case 0x6502:
        return drive_config->torque.harmonic.limit_nm;
    case 0x6503:
        return drive_config->torque.harmonic.delay_us;
    case 0x5031:
        return drive_config->torque_ripple_identification.current_a;
    case 0x5032:
        return drive_config->torque_ripple_identification.speed_rad_s;
    case 0x5033:
        return drive_config->torque_ripple_identification.speed_kp;
    case 0x5034:
        return drive_config->torque_ripple_identification.speed_ki;
    case 0x5041:
        return drive_config->torque.zero.speed_kp;
    case 0x5042:
        return drive_config->torque.zero.speed_ki;
    case 0x6301:
        return drive_config->motor_temperature_filter_us
                   ? 159154.943091895f / drive_config->motor_temperature_filter_us
                   : 0;
    case 0x6302:
        return drive_config->inverter_temperature_filter_us
                   ? 159154.943091895f / drive_config->inverter_temperature_filter_us
                   : 0;
    case 0x6401:
        return drive_config->torque.filter.cutoff_hz;
    case 0x6402:
        return drive_config->torque.velocity_cutoff_hz;
    case 0x6403:
        return drive_config->torque.output_velocity_cutoff_hz;
    case 0x6411:
        return drive_config->torque.filter.tracking_q;
    case 0x7001:
        return drive_config->actuator_peak_current_a;
    case 0x7101:
        return drive_config->board_peak_current_a;
    case 0x7102:
        return drive_config->current.current_limit_a;
    case 0x7103:
        return drive_config->board_shunt_ohm;
    case 0x7104:
        return drive_config->board_amp_gain;
    case 0x7105:
        return drive_config->phase_scale_a;
    case 0x7107:
        return (float)drive_config->offset_samples * drive_config->sample_period_us / 1000.0f;
    case 0x7109:
        return drive_config->offset_on_enable;
    case 0x7201:
        return drive_config->overspeed_limit_rad_s;
    case 0x7202:
        return (float)drive_config->overspeed_duration_us * 0.001f;
    case 0x7203:
        return drive_config->oscillation_amplitude_a;
    case 0x7204:
        return (float)drive_config->oscillation_cycles;
    case 0x7205:
        return (float)drive_config->oscillation_window_us * 0.001f;
    case 0x1001:
        return drive_config->current.kp_d /
               (6.28318530717958647692f * drive_config->current.inductance_d_h);
    case 0x1002:
        return drive_config->current.feedforward ? 1 : 0;
    case 0x1003:
        return drive_config->current.angle_delay_cycles;
    case 0x2001:
        return drive_config->modulation.duty_max;
#include "composition/parameter_catalog_feedback_read.inc"
    case 0x4201:
        return drive_config->position.kp;
    case 0x4301:
    case 0x4311:
        return drive_config->pd_kp;
    case 0x4302:
    case 0x4312:
        return drive_config->pd_kd;
    case 0x5001:
        return drive_config->calibration_current_a;
    case 0x5002:
        return 9.42477796076938f /
               (drive_config->pole_pairs * drive_config->ratio * drive_config->calibration.sweep_s);
    case 0x5011:
        return drive_config->encoder_calibration_current_a;
    case 0x5012:
        return drive_config->encoder_calibration_speed_rad_s;
    case 0x5021:
        return drive_config->friction_identification.current_a;
    case 0x5022:
        return drive_config->friction_identification.speed_rad_s;
    case 0x5023:
        return drive_config->friction_identification.speed_kp;
    case 0x5024:
        return drive_config->friction_identification.speed_ki;
    case 0x5025:
        return drive_config->friction_heat_limit_a;
    case 0x5026:
        return drive_config->friction_heat_rate > 0 ? drive_config->friction_heat_rate : .18f;
    case 0x6201:
        return drive_config->torque.friction.gain;
    case 0x6202:
        return drive_config->torque.friction.coulomb_a;
    case 0x6203:
        return drive_config->torque.friction.viscous_a_s;
    case 0x6204:
        return drive_config->torque.friction.transition_rad_s;
    case 0x6205:
        return drive_config->torque.friction.limit_a;
    case 0x6206:
        return drive_config->torque.friction.slew_a_s;
    case 0x6207:
        return drive_config->torque.friction.static_positive_a;
    case 0x6208:
        return drive_config->torque.friction.static_negative_a;
    case 0x6209:
        return drive_config->torque.friction.stribeck_rad_s;
    case 0x620a:
        return drive_config->torque.friction.sigma0_a_rad;
    case 0x620b:
        return drive_config->torque.friction.sigma1_a_s_rad;
    case 0x5101:
    case 0x5102:
        return drive_config->position_offset_rad;
    case 0x6000:
        return drive_config->torque.controller.enabled ? 1 : 0;
    case 0x6001:
        return drive_config->torque.controller.kt;
    case 0x6002:
        return drive_config->torque.controller.ks;
    case 0x6003:
        return drive_config->torque.controller.kv;
    case 0x6004:
        return drive_config->torque.controller.reference_cutoff_hz;
    case 0x6005:
        return drive_config->torque.controller.slew_nm_s;
    case 0x6006:
        return drive_config->torque.controller.measurement_cutoff_hz;
    case 0x6007:
        return drive_config->torque.controller.rate_cutoff_hz;
    case 0x6008:
        return drive_config->torque.controller.limit_nm;
    case 0x6101:
        return drive_config->torque.sensor_gain;
    case 0x6102:
        return drive_config->torque.zero_nm;
    case 0x6103:
        return (float)drive_config->torque.residual.mode;
    case 0x6104:
        return drive_config->torque.residual.model.positive_nm;
    case 0x6105:
        return drive_config->torque.residual.model.stiffness_nm_rad;
    case 0x6107:
        return drive_config->torque.residual.noise_nm;
    default:
        return runtime_parameter_value(drive_config, id);
    }
}

void parameter_config_assign(DriveConfig *drive_config, uint32_t id, float v) {
    if (id >= 0x6504u && id <= 0x650fu) {
        const unsigned slot = id - 0x6504u;
        if (slot & 1u)
            drive_config->torque.harmonic.sine_nm[slot / 2u] = v;
        else
            drive_config->torque.harmonic.cosine_nm[slot / 2u] = v;
        return;
    }
    if (id >= 0x6412u && id <= 0x6419u) {
        drive_config->torque.filter.motor_orders[id - 0x6412u] = v;
        return;
    }
    switch (id) {
    case 0x6701:
        drive_config->torque.dob.gain = v;
        break;
    case 0x6702:
        drive_config->torque.dob.cutoff_hz = v;
        break;
    case 0x6703:
        drive_config->torque.dob.limit_nm = v;
        break;
    case 0x6704:
        drive_config->torque.dob.slew_nm_s = v;
        break;
    case 0x6a01:
        drive_config->torque.vibration_damping.gain = v;
        break;
    case 0x6a02:
        drive_config->torque.vibration_damping.rate_gain = v;
        break;
    case 0x6a03:
        drive_config->torque.vibration_damping.velocity_gain = v;
        break;
    case 0x6a04:
        drive_config->torque.vibration_damping.highpass_hz = v;
        break;
    case 0x6a05:
        drive_config->torque.vibration_damping.lowpass_hz = v;
        break;
    case 0x6a06:
        drive_config->torque.vibration_damping.limit_nm = v;
        break;
    case 0x6802:
        drive_config->flux_observer.pll_bandwidth_hz = v;
        break;
    case 0x6901:
        drive_config->sliding_mode_observer.gain_v = v;
        break;
    case 0x6904:
        drive_config->sliding_mode_observer.pll_bandwidth_hz = v;
        break;
    case 0x6601:
        drive_config->sensorless.startup = (uint32_t)v;
        break;
    case 0x6602:
        drive_config->sensorless.source = (uint32_t)v;
        break;
    case 0x6603:
        drive_config->sensorless.current_a = v;
        break;
    case 0x6604:
        drive_config->sensorless.switch_rad_s = v * 6.283185307179586f;
        break;
    case 0x6605:
        drive_config->sensorless.acceleration_rad_s2 = v * 6.283185307179586f;
        break;
    case 0x6606:
        drive_config->sensorless.blend_s = v * 0.001f;
        break;
    case 0x6607:
        drive_config->sensorless.hfi.frequency_hz = v;
        break;
    case 0x6608:
        drive_config->sensorless.hfi.voltage_v = v;
        break;
    case 0x6609:
        drive_config->sensorless.hfi.polarity_current_a = v;
        break;

    case 0x6501:
        drive_config->torque.harmonic.gain = v;
        break;
    case 0x6502:
        drive_config->torque.harmonic.limit_nm = v;
        break;
    case 0x6503:
        drive_config->torque.harmonic.delay_us = v;
        break;
    case 0x5031:
        drive_config->torque_ripple_identification.current_a = v;
        break;
    case 0x5032:
        drive_config->torque_ripple_identification.speed_rad_s = v;
        break;
    case 0x5033:
        drive_config->torque_ripple_identification.speed_kp = v;
        break;
    case 0x5034:
        drive_config->torque_ripple_identification.speed_ki = v;
        break;
    case 0x5041:
        drive_config->torque.zero.speed_kp = v;
        break;
    case 0x5042:
        drive_config->torque.zero.speed_ki = v;
        break;
    case 0x6301:
        drive_config->motor_temperature_filter_us =
            v > 0 ? (uint32_t)roundf(159154.943091895f / v) : 0;
        break;
    case 0x6302:
        drive_config->inverter_temperature_filter_us =
            v > 0 ? (uint32_t)roundf(159154.943091895f / v) : 0;
        break;
    case 0x6401:
        drive_config->torque.filter.cutoff_hz = v;
        break;
    case 0x6402:
        drive_config->torque.velocity_cutoff_hz = v;
        break;
    case 0x6403:
        drive_config->torque.output_velocity_cutoff_hz = v;
        break;
    case 0x6411:
        drive_config->torque.filter.tracking_q = v;
        break;
    case 0x7002:
        drive_config->torque.dob.inertia_output_kg_m2 =
            v * drive_config->ratio * drive_config->ratio;
        break;
    case 0x7007:
        drive_config->calibration.sweep_s *= drive_config->pole_pairs / v;
        drive_config->pole_pairs = v;
        break;
    case 0x700B: {
        const float scale = v / drive_config->ratio;
        drive_config->torque.dob.inertia_output_kg_m2 *= scale * scale;
        drive_config->torque.zero.max_speed_rad_s /= scale;
        drive_config->calibration.sweep_s /= scale;
        drive_config->torque_ripple_identification.ratio = v;
        drive_config->ratio = v;
        drive_config->open_loop.speed_limit_rad_s /= scale;
        break;
    }
    case 0x700A:
        drive_config->motor_max_speed_rpm = v;
        drive_config->open_loop.speed_limit_rad_s = (v / drive_config->ratio) * 0.10471975512f;
        break;
    case 0x7003:
    case 0x7004:
    case 0x7005:
    case 0x7006: {
        CurrentControllerConfig *motor = &drive_config->current;
        const float omega = motor->kp_d / motor->inductance_d_h;
        runtime_parameter_assign(drive_config, id, v);
        motor->kp_d = omega * motor->inductance_d_h;
        motor->kp_q = omega * motor->inductance_q_h;
        motor->ki = omega * motor->resistance_ohm;
        observer_motor_parameters(
            motor,
            drive_config->flux_observer_enabled ? &drive_config->flux_observer : 0,
            drive_config->sliding_mode_observer_enabled ? &drive_config->sliding_mode_observer : 0);
        break;
    }
    case 0x7001:
        drive_config->actuator_peak_current_a = v;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0x7103:
    case 0x7104:
    case 0x7105: {
        const float old = drive_config->phase_scale_a;
        if (id == 0x7103)
            drive_config->board_shunt_ohm = v;
        if (id == 0x7104)
            drive_config->board_amp_gain = v;
        float next = id == 0x7105
                         ? v
                         : 1.0f / (drive_config->board_shunt_ohm * drive_config->board_amp_gain);
        if (old != next) {
            for (unsigned i = 0; i < 3; ++i)
                drive_config->adc_current_scale_a[i] *= next / old;
            drive_config->phase_scale_a = next;
            drive_config->current.current_limit_a = current_limit(drive_config);
        }
        break;
    }
    case 0x7107: {
        const float count = v * 1000.0f / drive_config->sample_period_us;
        const float rounded = roundf(count);
        drive_config->offset_samples =
            (uint32_t)(rounded >= 1 && fabsf(count - rounded) <= count * 2e-7f ? rounded
                                                                               : ceilf(count));
        break;
    }
    case 0x7109:
        drive_config->offset_on_enable = v != 0;
        break;
    case 0x7101:
        drive_config->board_peak_current_a = v;
        drive_config->current.current_limit_a = current_limit(drive_config);
        break;
    case 0x7201:
        drive_config->overspeed_limit_rad_s = v;
        break;
    case 0x7202:
        drive_config->overspeed_duration_us = (uint32_t)roundf(v * 1000.0f);
        break;
    case 0x7203:
        drive_config->oscillation_amplitude_a = v;
        break;
    case 0x7204:
        drive_config->oscillation_cycles = (uint32_t)roundf(v);
        break;
    case 0x7205:
        drive_config->oscillation_window_us = (uint32_t)roundf(v * 1000.0f);
        break;
    case 0x1001:
        drive_config->current.kp_d =
            6.28318530717958647692f * v * drive_config->current.inductance_d_h;
        drive_config->current.kp_q =
            6.28318530717958647692f * v * drive_config->current.inductance_q_h;
        drive_config->current.ki =
            6.28318530717958647692f * v * drive_config->current.resistance_ohm;
        break;
    case 0x1002:
        drive_config->current.feedforward = v != 0;
        break;
    case 0x1003:
        drive_config->current.angle_delay_cycles = v;
        break;
    case 0x2001:
        drive_config->modulation.duty_max = v;
        break;
#include "composition/parameter_catalog_feedback_write.inc"
    case 0x4201:
        drive_config->position.kp = v;
        break;
    case 0x4301:
    case 0x4311:
        drive_config->pd_kp = v;
        break;
    case 0x4302:
    case 0x4312:
        drive_config->pd_kd = v;
        break;
    case 0x5001:
        drive_config->calibration_current_a = v;
        break;
    case 0x5002:
        drive_config->calibration.sweep_s =
            9.42477796076938f / (drive_config->pole_pairs * drive_config->ratio * v);
        break;
    case 0x5011:
        drive_config->encoder_calibration_current_a = v;
        break;
    case 0x5012:
        drive_config->encoder_calibration_speed_rad_s = v;
        break;
    case 0x5021:
        drive_config->friction_identification.current_a = v;
        break;
    case 0x5022:
        drive_config->friction_identification.speed_rad_s = v;
        break;
    case 0x5023:
        drive_config->friction_identification.speed_kp = v;
        break;
    case 0x5024:
        drive_config->friction_identification.speed_ki = v;
        break;
    case 0x5025:
        drive_config->friction_heat_limit_a = v;
        break;
    case 0x5026:
        drive_config->friction_heat_rate = v;
        break;
    case 0x6201:
        drive_config->torque.friction.gain = v;
        break;
    case 0x6202:
        drive_config->torque.friction.coulomb_a = v;
        break;
    case 0x6203:
        drive_config->torque.friction.viscous_a_s = v;
        break;
    case 0x6204:
        drive_config->torque.friction.transition_rad_s = v;
        break;
    case 0x6205:
        drive_config->torque.friction.limit_a = v;
        break;
    case 0x6206:
        drive_config->torque.friction.slew_a_s = v;
        break;
    case 0x6207:
        drive_config->torque.friction.static_positive_a = v;
        break;
    case 0x6208:
        drive_config->torque.friction.static_negative_a = v;
        break;
    case 0x6209:
        drive_config->torque.friction.stribeck_rad_s = v;
        break;
    case 0x620a:
        drive_config->torque.friction.sigma0_a_rad = v;
        break;
    case 0x620b:
        drive_config->torque.friction.sigma1_a_s_rad = v;
        break;
    case 0x5101:
    case 0x5102:
        drive_config->position_offset_rad = v;
        break;
    case 0x6000:
        drive_config->torque.controller.enabled = v != 0;
        break;
    case 0x6001:
        drive_config->torque.controller.kt = v;
        break;
    case 0x6002:
        drive_config->torque.controller.ks = v;
        break;
    case 0x6003:
        drive_config->torque.controller.kv = v;
        break;
    case 0x6004:
        drive_config->torque.controller.reference_cutoff_hz = v;
        break;
    case 0x6005:
        drive_config->torque.controller.slew_nm_s = v;
        break;
    case 0x6006:
        drive_config->torque.controller.measurement_cutoff_hz = v;
        break;
    case 0x6007:
        drive_config->torque.controller.rate_cutoff_hz = v;
        break;
    case 0x6008:
        drive_config->torque.controller.limit_nm = v;
        break;
    case 0x6101:
        drive_config->torque.sensor_gain = v;
        break;
    case 0x6102:
        drive_config->torque.zero_nm = v;
        break;
    case 0x6103:
        drive_config->torque.residual.mode = (uint32_t)v;
        break;
    case 0x6104:
        drive_config->torque.residual.model.positive_nm = v;
        break;
    case 0x6105:
        drive_config->torque.residual.model.stiffness_nm_rad = v;
        break;
    case 0x6107:
        drive_config->torque.residual.noise_nm = v;
        break;
    default:
        runtime_parameter_assign(drive_config, id, v);
        break;
    }
}

bool parameter_value_valid(const ParameterDefinition *definition, float v) {
    const bool integer = (definition->flags & PARAMETER_INTEGER) != 0;
    return isfinite(v) && (!integer || v == floorf(v)) && v >= definition->minimum &&
           v <= definition->maximum && (definition->type != PARAMETER_BOOLEAN || v == 0 || v == 1);
}

static bool startup_settings_valid(const DriveConfig *config) {
    const uint32_t clock = 100000000u;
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
    if (config->motor_ntc_model && (config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE)) {
        static const float low[] = {0, -50, -40, -30, -40};
        static const float high[] = {0, 300, 125, 230, 200};
        const uint32_t model = config->motor_ntc_model;
        if (model > 4 || config->motor_temperature.recovery_c < low[model] ||
            config->motor_temperature.trip_c > high[model])
            return false;
    }
    return true;
}

static bool runtime_limits_valid(const DriveConfig *config) {
    if (!startup_settings_valid(config))
        return false;
    if (config->board_rated_current_a > config->board_peak_current_a ||
        config->offset_samples > 65536u ||
        (config->phase_scale_a &&
         !(config->phase_scale_a >= .001f && config->phase_scale_a <= 1e6f)))
        return false;
    if (config->actuator_rated_current_a > config->actuator_peak_current_a ||
        config->motor_rated_speed_rpm > config->motor_max_speed_rpm ||
        config->rated_output_torque_nm > config->max_output_torque_nm ||
        !isfinite(config->torque.dob.inertia_output_kg_m2))
        return false;
    if (config->calibration_enabled && config->motor_max_speed_rpm > 0 &&
        (!(config->calibration.sweep_s >= 0.01f && config->calibration.sweep_s <= 30.0f) ||
         parameter_config_value(config, 0x5002) > config->open_loop.speed_limit_rad_s))
        return false;
    const ControlDividers *d = &config->loop_dividers;
    const float period = config->task_period_us[TASK_CONTROL];
    if (!d->torque || !d->speed || !d->position || !d->pd ||
        period * d->torque * d->speed * d->position > 1000000.0f ||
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
        config->profile.velocity_limit > config->open_loop.speed_limit_rad_s)
        return false;
    return true;
}

bool parameter_config_valid(const DriveConfig *drive_config) {
    if (!runtime_limits_valid(drive_config))
        return false;
#include "composition/parameter_catalog_flux_validation.inc"
#include "composition/parameter_catalog_sliding_validation.inc"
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
    if ((drive_config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_IF)) &&
        drive_config->open_loop.current_a > drive_config->current.current_limit_a)
        return false;
    if (drive_config->torque_ripple_identification_enabled &&
        (!torque_ripple_identification_validate(&drive_config->torque_ripple_identification) ||
         drive_config->torque_ripple_identification.current_a >
             drive_config->current.current_limit_a ||
         drive_config->torque_ripple_identification.speed_rad_s >
             drive_config->open_loop.speed_limit_rad_s))
        return false;
    if (drive_config->friction_identification_enabled &&
        (!friction_identification_validate(&drive_config->friction_identification) ||
         drive_config->friction_identification.current_a > drive_config->current.current_limit_a ||
         drive_config->friction_identification.speed_rad_s >
             drive_config->open_loop.speed_limit_rad_s))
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
         !isfinite(drive_config->encoder_calibration_speed_rad_s) ||
         drive_config->encoder_calibration_speed_rad_s <= 0 ||
         drive_config->encoder_calibration_speed_rad_s >
             drive_config->open_loop.speed_limit_rad_s ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX &&
          drive_config->encoder_calibration_speed_rad_s * drive_config->ratio *
                  drive_config->pole_pairs <=
              3.141592653589793f * drive_config->flux_observer.drift_cutoff_hz) ||
         (drive_config->encoder_calibration_observer == ROTOR_OBSERVER_SLIDING_MODE &&
          drive_config->encoder_calibration_speed_rad_s * drive_config->ratio *
                  drive_config->pole_pairs * drive_config->current.flux_wb <=
              2 * drive_config->sliding_mode_observer.signal_floor_v)))
        return false;
    if (!isfinite(drive_config->position.kp) || drive_config->position.kp < 0.0f ||
        !isfinite(drive_config->position.ki) || drive_config->position.ki < 0.0f ||
        !isfinite(drive_config->position.kd) || drive_config->position.kd < 0.0f ||
        !isfinite(drive_config->pd_kp) || drive_config->pd_kp < 0.0f ||
        !isfinite(drive_config->pd_kd) || drive_config->pd_kd < 0.0f)
        return false;
    if (!isfinite(drive_config->position_offset_rad))
        return false;
    if (!torque_control_validate(&drive_config->torque))
        return false;
    if (!current_controller_validate(&drive_config->current))
        return false;
    if (drive_config->overspeed_enabled && (!isfinite(drive_config->overspeed_limit_rad_s) ||
                                            drive_config->overspeed_limit_rad_s < 0.1f ||
                                            drive_config->overspeed_limit_rad_s > 10000.0f ||
                                            drive_config->overspeed_duration_us < 1000u ||
                                            drive_config->overspeed_duration_us > 10000000u))
        return false;
    if (drive_config->oscillation_enabled &&
        (!isfinite(drive_config->oscillation_amplitude_a) ||
         drive_config->oscillation_amplitude_a < 0.1f ||
         drive_config->oscillation_amplitude_a > 500.0f || drive_config->oscillation_cycles < 2u ||
         drive_config->oscillation_cycles > 32u || drive_config->oscillation_window_us < 20000u ||
         drive_config->oscillation_window_us > 10000000u))
        return false;
#include "composition/parameter_catalog_feedback_validation.inc"
    return true;
}

void parameter_config_apply(DriveState *drive, const DriveConfig *drive_config) {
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
    if (memcmp(&drive->config.torque.dob, &drive_config->torque.dob, sizeof(TorqueDobConfig))) {
        torque_dob_reset(&drive->torque.dob);
        drive->torque.compensation_nm = 0;
    }
    if (memcmp(&drive->config.torque.vibration_damping,
               &drive_config->torque.vibration_damping,
               sizeof(VibrationDampingConfig))) {
        vibration_damping_reset(&drive->torque.vibration_damping);
        drive->torque.damping_nm = 0;
    }
    if (drive->config.torque.controller.enabled != drive_config->torque.controller.enabled)
        torque_control_transition_loop(&drive->torque, &drive_config->torque);
    if (drive->config.torque.sensor_gain != drive_config->torque.sensor_gain ||
        drive->config.torque.zero_nm != drive_config->torque.zero_nm) {
        torque_filter_reset(&drive->torque.filter);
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
            drive->torque.filter.tracking[i] = (TorqueNotchState){0};
        torque_dob_reset(&drive->torque.dob);
    }
    if (drive->config.overspeed_limit_rad_s != drive_config->overspeed_limit_rad_s ||
        drive->config.overspeed_duration_us != drive_config->overspeed_duration_us) {
        drive->overspeed_elapsed_us = 0u;
    }
    if (drive->config.oscillation_amplitude_a != drive_config->oscillation_amplitude_a ||
        drive->config.oscillation_cycles != drive_config->oscillation_cycles ||
        drive->config.oscillation_window_us != drive_config->oscillation_window_us) {
        memset(&drive->oscillation_cmd, 0, sizeof(drive->oscillation_cmd));
        memset(&drive->oscillation_meas, 0, sizeof(drive->oscillation_meas));
    }
    if (memcmp(&drive->config.loop_dividers, &drive_config->loop_dividers, sizeof(ControlDividers)))
        drive->control_timing = (ControlTiming){0};
    drive->config = *drive_config;
#include "composition/parameter_catalog_feedback_apply.inc"
}

static void add(Parameters *parameters,
                const DriveConfig *drive_config,
                uint32_t id,
                uint32_t type,
                uint32_t flags,
                const char *group,
                const char *name,
                const char *unit,
                float lo,
                float hi) {
    if (parameters->count >= PARAMETER_MAX)
        return;
    const uint16_t index = runtime_parameter_index(id);
    if (!index)
        return;
    for (unsigned i = 0; i < parameters->count; ++i)
        if (parameters->definitions[i].id == id || parameters->definitions[i].index == index)
            return;
    unsigned at = parameters->count++;
    while (at && parameters->definitions[at - 1].index > index) {
        parameters->definitions[at] = parameters->definitions[at - 1];
        --at;
    }
    parameters->definitions[at] = (ParameterDefinition){(uint16_t)id,
                                                        index,
                                                        type,
                                                        flags,
                                                        name,
                                                        group,
                                                        unit,
                                                        lo,
                                                        hi,
                                                        parameter_config_value(drive_config, id)};
}

void parameter_catalog_init(Parameters *parameters, const DriveConfig *limits) {
    runtime_parameter_init(parameters, limits);
    if (limits->torque.dob.inertia_output_kg_m2 > 0) {
        const float period =
            fmaxf(limits->torque.sensor_period_us,
                  limits->task_period_us[TASK_CONTROL] * limits->loop_dividers.torque);
        add(parameters,
            limits,
            0x6701,
            PARAMETER_FLOAT32,
            0,
            "负载力矩扰动观测器",
            "增益",
            "",
            0,
            1);
        add(parameters,
            limits,
            0x6702,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩扰动观测器",
            "截止频率",
            "Hz",
            .001f,
            99000.0f / fmaxf(1, period));
        add(parameters,
            limits,
            0x6703,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩扰动观测器",
            "限幅",
            "N*m",
            .000001f,
            1e6f);
        add(parameters,
            limits,
            0x6704,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩扰动观测器",
            "补偿变化率",
            "N*m/s",
            0,
            1000);
        add(parameters,
            limits,
            0x7002,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "电机参数",
            "转子转动惯量",
            "kg·m²",
            1e-10f,
            1e6f);
    }
    if (limits->torque.sensor_enabled && limits->torque.vibration_damping.configured) {
        add(parameters,
            limits,
            0x6a01,
            PARAMETER_FLOAT32,
            0,
            "振动抑制",
            "力矩比例增益",
            "",
            0,
            10);
        add(parameters,
            limits,
            0x6a02,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "振动抑制",
            "力矩微分阻尼",
            "s",
            0,
            0.05f);
        add(parameters,
            limits,
            0x6a03,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "振动抑制",
            "电机轴交流速度阻尼",
            "N*m*s/rad",
            0,
            200);
        add(parameters,
            limits,
            0x6a04,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "振动抑制",
            "高通截止频率",
            "Hz",
            0.1f,
            20);
        add(parameters,
            limits,
            0x6a05,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "振动抑制",
            "低通截止频率",
            "Hz",
            5,
            200);
        add(parameters,
            limits,
            0x6a06,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "振动抑制",
            "限幅",
            "N*m",
            0,
            30);
    }
    const float observer_hz = 1000000.0f / (6.283185307179586f * limits->sample_period_us);
    if (limits->flux_observer_enabled) {
        add(parameters,
            limits,
            0x6802,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "磁链锁相环带宽",
            "Hz",
            .001f,
            .25f * observer_hz);
    }
    if (limits->sliding_mode_observer_enabled) {
        add(parameters,
            limits,
            0x6901,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "滑模注入幅值",
            "V",
            nextafterf(limits->sliding_mode_observer.signal_floor_v, INFINITY),
            10000);
        add(parameters,
            limits,
            0x6904,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "滑模锁相环带宽",
            "Hz",
            .001f,
            .25f * observer_hz);
    }
    if (limits->sensorless.source) {
        add(parameters,
            limits,
            0x6601,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_INTEGER,
            "无感控制",
            "零速启动",
            "",
            0,
            1);
        add(parameters,
            limits,
            0x6602,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_INTEGER,
            "无感控制",
            "观测器",
            "",
            limits->flux_observer_enabled ? 1 : 2,
            limits->sliding_mode_observer_enabled ? 2 : 1);
        add(parameters,
            limits,
            0x6603,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "强拖电流",
            "A",
            .001f,
            current_capacity(limits));
        add(parameters,
            limits,
            0x6604,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "切换电频率",
            "Hz",
            2,
            1000);
        add(parameters,
            limits,
            0x6605,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "启动加速度",
            "Hz/s",
            .01f,
            1000);
        add(parameters,
            limits,
            0x6606,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "切换时长",
            "ms",
            100,
            5000);
        add(parameters,
            limits,
            0x6607,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "注入频率",
            "Hz",
            500,
            500000.0f / (limits->sample_period_us * limits->current_divider));
        add(parameters,
            limits,
            0x6608,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "注入电压",
            "V",
            .01f,
            15);
        add(parameters,
            limits,
            0x6609,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "无感控制",
            "极性检测电流",
            "A",
            .01f,
            current_capacity(limits));
    }
    const float temperature_hz = 450000.0f / fmaxf(1, limits->task_period_us[TASK_TEMPERATURE]);
    if (limits->motor_temperature_filter_us)
        add(parameters,
            limits,
            0x6301,
            PARAMETER_FLOAT32,
            0,
            "温度低通滤波器",
            "电机",
            "Hz",
            .001f,
            temperature_hz);
    if (limits->inverter_temperature_filter_us)
        add(parameters,
            limits,
            0x6302,
            PARAMETER_FLOAT32,
            0,
            "温度低通滤波器",
            "驱动板",
            "Hz",
            .001f,
            temperature_hz);
    if (limits->torque.filter.cutoff_hz > 0)
        add(parameters,
            limits,
            0x6401,
            PARAMETER_FLOAT32,
            0,
            "负载力矩低通滤波器",
            "截止频率",
            "Hz",
            .001f,
            450000.0f / fmaxf(1,
                              fmaxf(limits->torque.sensor_period_us,
                                    limits->task_period_us[TASK_CONTROL])));
    if (limits->torque.tracking_filter_configured) {
        add(parameters,
            limits,
            0x6411,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩动态陷波器",
            "Q",
            "",
            .1f,
            1000);
        const char *names[TORQUE_FILTER_NOTCHES] = {
            "倍频 1", "倍频 2", "倍频 3", "倍频 4", "倍频 5", "倍频 6", "倍频 7", "倍频 8"};
        for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
            add(parameters,
                limits,
                0x6412u + i,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED,
                "负载力矩动态陷波器",
                names[i],
                "",
                0,
                1000);
    }
    if (limits->torque.sensor_enabled || limits->friction_configured ||
        limits->friction_identification_enabled || limits->torque.friction.gain > 0) {
        add(parameters,
            limits,
            0x6402,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "电机轴速度低通",
            "Hz",
            1,
            200);
        add(parameters,
            limits,
            0x6403,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "输出轴速度低通",
            "Hz",
            0,
            200);
    }
    if (limits->actuator_peak_current_a > 0 && limits->board_peak_current_a > 0) {
        const float capacity = current_capacity(limits);
        add(parameters,
            limits,
            0x7001,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "电机参数",
            "峰值电流",
            "A",
            .001f,
            fmaxf(limits->actuator_peak_current_a, capacity));
        add(parameters,
            limits,
            0x7101,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "电流采样",
            "峰值电流",
            "A",
            .001f,
            fmaxf(limits->board_peak_current_a, capacity));
        add(parameters,
            limits,
            0x7102,
            PARAMETER_FLOAT32,
            PARAMETER_READ_ONLY,
            "电流采样",
            "有效电流上限",
            "A",
            .001f,
            capacity);
    }
    if (limits->board_shunt_ohm > 0 && limits->board_amp_gain > 0 && limits->phase_scale_a > 0) {
        add(parameters,
            limits,
            0x7103,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_REBOOT,
            "电流采样",
            "采样电阻",
            "Ω",
            1e-7f,
            100);
        if (!limits->board_gain_fixed)
            add(parameters,
                limits,
                0x7104,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED | PARAMETER_REBOOT,
                "电流采样",
                "电流运放增益",
                "倍",
                .001f,
                10000);
        add(parameters,
            limits,
            0x7105,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_REBOOT,
            "电流采样",
            "相电流满量程",
            "A",
            .001f,
            1e6f);
    }
    if (limits->offset_samples && limits->sample_period_us) {
        add(parameters,
            limits,
            0x7107,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_REBOOT,
            "电流采样",
            "零偏采集时长",
            "ms",
            .001f,
            65536.f * limits->sample_period_us / 1000.f);
        add(parameters,
            limits,
            0x7109,
            PARAMETER_BOOLEAN,
            PARAMETER_DISABLED,
            "电流采样",
            "每次使能前采集零偏",
            "",
            0,
            1);
    }
    if (limits->overspeed_enabled) {
        add(parameters,
            limits,
            0x7201,
            PARAMETER_FLOAT32,
            0,
            "超速保护",
            "超速保护阈值",
            "rad/s",
            0.1f,
            10000.0f);
        add(parameters,
            limits,
            0x7202,
            PARAMETER_FLOAT32,
            0,
            "超速保护",
            "超速触发时间",
            "ms",
            1.0f,
            10000.0f);
    }
    if (limits->oscillation_enabled) {
        add(parameters,
            limits,
            0x7203,
            PARAMETER_FLOAT32,
            0,
            "振荡保护",
            "振荡电流阈值",
            "A",
            0.1f,
            fmaxf(0.1f, current_capacity(limits)));
        add(parameters,
            limits,
            0x7204,
            PARAMETER_FLOAT32,
            PARAMETER_INTEGER,
            "振荡保护",
            "振荡触发周数",
            "",
            2.0f,
            32.0f);
        add(parameters,
            limits,
            0x7205,
            PARAMETER_FLOAT32,
            0,
            "振荡保护",
            "振荡检测窗口",
            "ms",
            20.0f,
            10000.0f);
    }
    if (limits->friction_configured) {
        add(parameters, limits, 0x6201, PARAMETER_FLOAT32, 0, "摩擦补偿", "增益", "", 0, 2);
        add(parameters,
            limits,
            0x6202,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "库仑摩擦",
            "A",
            0,
            1e6f);
        add(parameters,
            limits,
            0x6203,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "黏滞系数",
            "A*s/rad",
            0,
            1e6f);
        add(parameters,
            limits,
            0x6204,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "过渡速度",
            "rad/s",
            .000001f,
            1e6f);
        add(parameters,
            limits,
            0x6205,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦补偿",
            "限幅",
            "A",
            .000001f,
            1e6f);
        add(parameters,
            limits,
            0x6206,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "变化率",
            "A/s",
            .000001f,
            1e9f);
        add(parameters,
            limits,
            0x6207,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "正向静摩擦",
            "A",
            0,
            1e6f);
        add(parameters,
            limits,
            0x6208,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "反向静摩擦",
            "A",
            0,
            1e6f);
        add(parameters,
            limits,
            0x6209,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "Stribeck 速度",
            "rad/s",
            0,
            1e6f);
        add(parameters,
            limits,
            0x620a,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "LuGre 刚度",
            "A/rad",
            0,
            1e6f);
        add(parameters,
            limits,
            0x620b,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "摩擦补偿",
            "LuGre 阻尼",
            "A*s/rad",
            0,
            1e6f);
    }
    if (limits->harmonic_configured) {
        add(parameters, limits, 0x6501, PARAMETER_FLOAT32, 0, "负载力矩倍频", "增益", "", 0, 2);
        add(parameters,
            limits,
            0x6502,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩倍频",
            "限幅",
            "N*m",
            .000001f,
            1e6f);
        add(parameters,
            limits,
            0x6503,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "负载力矩倍频",
            "采样延迟",
            "us",
            0,
            1e6f);
        const char *names[TORQUE_HARMONIC_TERMS] = {"电机轴 1 阶 cos",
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
        for (unsigned i = 0; i < TORQUE_HARMONIC_TERMS; ++i)
            add(parameters,
                limits,
                0x6504u + i,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED | PARAMETER_CALIBRATION,
                "负载力矩倍频",
                names[i],
                "N*m",
                -1e6f,
                1e6f);
    }
    if (limits->torque_ripple_identification_enabled) {
        add(parameters,
            limits,
            0x5031,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩倍频辨识",
            "电流上限",
            "A",
            .01f,
            limits->current.current_limit_a);
        add(parameters,
            limits,
            0x5032,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩倍频辨识",
            "扫描速度",
            "rad/s",
            .01f,
            limits->open_loop.speed_limit_rad_s);
        add(parameters,
            limits,
            0x5033,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩倍频辨识",
            "Kp",
            "N*m*s/rad",
            .01f,
            200);
        add(parameters,
            limits,
            0x5034,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "负载力矩倍频辨识",
            "Ki",
            "N*m/rad",
            .01f,
            200);
    }
    if (limits->torque.zero_enabled) {
        add(parameters,
            limits,
            0x5041,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩标零",
            "Kp",
            "N*m*s/rad",
            .01f,
            200);
        add(parameters,
            limits,
            0x5042,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩标零",
            "Ki",
            "N*m/rad",
            0,
            200);
    }
    if (limits->friction_identification_enabled) {
        add(parameters,
            limits,
            0x5021,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "电流上限",
            "A",
            .01f,
            limits->current.current_limit_a);
        add(parameters,
            limits,
            0x5022,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "最高速度",
            "rad/s",
            .02f,
            limits->open_loop.speed_limit_rad_s);
        add(parameters,
            limits,
            0x5023,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "Kp",
            "A*s/rad",
            .01f,
            200);
        add(parameters,
            limits,
            0x5024,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "Ki",
            "A/rad",
            0,
            200);
        add(parameters,
            limits,
            0x5025,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "预热 Id 上限",
            "A",
            0,
            fminf(22, limits->current.current_limit_a));
        add(parameters,
            limits,
            0x5026,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "摩擦辨识",
            "目标温升率",
            "°C/s",
            .04f,
            .45f);
    }
    if (limits->supported_modes &
        (CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_CSP))) {
        add(parameters, limits, 0x4201, PARAMETER_FLOAT32, 0, "位置环", "Kp", "1/s", 0, 1000);
    }
    if (limits->pd_enabled) {
        const bool torque_units = limits->torque_calibration.count != 0u;
        const uint32_t base = torque_units ? 0x4310u : 0x4300u;
        add(parameters,
            limits,
            base + 1u,
            PARAMETER_FLOAT32,
            0,
            "PD环",
            "Kp",
            torque_units ? "N*m/rad" : "A/rad",
            0,
            1000);
        add(parameters,
            limits,
            base + 2u,
            PARAMETER_FLOAT32,
            0,
            "PD环",
            "Kd",
            torque_units ? "N*m/(rad/s)" : "A/(rad/s)",
            0,
            1000);
    }
    if (limits->output_zero_enabled)
        add(parameters,
            limits,
            limits->position_output_axis ? 0x5102 : 0x5101,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "出轴编码器标零",
            "零位",
            "rad",
            -1e9f,
            1e9f);
    if (torque_controller_configured(&limits->torque.controller)) {
        add(parameters, limits, 0x6000, PARAMETER_BOOLEAN, 0, "力矩环", "力矩闭环", "", 0, 1);
        add(parameters,
            limits,
            0x6004,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "指令低通",
            "Hz",
            0,
            200);
        add(parameters,
            limits,
            0x6005,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "指令变化率",
            "N*m/s",
            0,
            1000);
        add(parameters,
            limits,
            0x6006,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "测量低通",
            "Hz",
            0,
            450);
        add(parameters,
            limits,
            0x6007,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩环",
            "微分低通",
            "Hz",
            0,
            450);
        add(parameters, limits, 0x6001, PARAMETER_FLOAT32, 0, "力矩环", "Kt", "", 0, 1000);
        add(parameters, limits, 0x6002, PARAMETER_FLOAT32, 0, "力矩环", "Ks", "s", 0, 100);
        add(parameters,
            limits,
            0x6003,
            PARAMETER_FLOAT32,
            0,
            "力矩环",
            "Kv",
            "N*m/(rad/s)",
            0,
            1000);
    }
    if (torque_controller_configured(&limits->torque.controller) ||
        limits->torque_calibration.count != 0u) {
        add(parameters, limits, 0x6008, PARAMETER_FLOAT32, 0, "力矩环", "限幅", "N*m", 0, 1e6f);
    }
    if (limits->torque.sensor_enabled) {
        add(parameters,
            limits,
            0x6101,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "力矩传感器",
            "增益系数",
            "",
            -1000,
            1000);
        add(parameters,
            limits,
            0x6102,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED | PARAMETER_CALIBRATION,
            "力矩传感器",
            "标零结果",
            "N*m",
            -1e6f,
            1e6f);
        if (limits->torque.zero.output_step_rad > 0) {
            add(parameters,
                limits,
                0x6103,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED | PARAMETER_INTEGER,
                "力矩传感器",
                "上报补偿",
                "",
                0,
                2);
            add(parameters,
                limits,
                0x6104,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED | PARAMETER_CALIBRATION,
                "力矩传感器",
                "正向残余",
                "N*m",
                -1e6f,
                1e6f);
            add(parameters,
                limits,
                0x6105,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED | PARAMETER_CALIBRATION,
                "力矩传感器",
                "辨识刚度",
                "N*m/rad",
                0,
                1e6f);
            add(parameters,
                limits,
                0x6107,
                PARAMETER_FLOAT32,
                PARAMETER_DISABLED,
                "力矩传感器",
                "上报零点噪声带",
                "N*m",
                0,
                .1f);
        }
    }
    const float current_nyquist =
        500000.0f / ((float)limits->sample_period_us * limits->current_divider);
    add(parameters,
        limits,
        0x1001,
        PARAMETER_FLOAT32,
        0,
        "电流环",
        "带宽",
        "Hz",
        0.001f,
        nextafterf(current_nyquist, 0));
    add(parameters,
        limits,
        0x1002,
        PARAMETER_BOOLEAN,
        PARAMETER_DISABLED,
        "电流环",
        "电压前馈",
        "",
        0,
        1);
    add(parameters,
        limits,
        0x1003,
        PARAMETER_FLOAT32,
        PARAMETER_DISABLED,
        "电流环",
        "角度延迟补偿",
        "周期",
        0,
        100);
    add(parameters, limits, 0x2001, PARAMETER_FLOAT32, 0, "调制器", "最大占空比", "", 0, 1.0f);
#include "composition/parameter_catalog_feedback_definitions.inc"
    if (limits->calibration_enabled) {
        add(parameters,
            limits,
            0x5001,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "电角度零位校准",
            "强拖电流",
            "A",
            0.001f,
            limits->current.current_limit_a);
        const float coefficient = 9.42477796076938f / (limits->pole_pairs * limits->ratio);
        add(parameters,
            limits,
            0x5002,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "电角度零位校准",
            "强拖峰值速度",
            "rad/s",
            coefficient / 30.0f,
            fminf(coefficient / 0.01f, limits->open_loop.speed_limit_rad_s));
    }
    if (limits->encoder_calibration_enabled) {
        add(parameters,
            limits,
            0x5011,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "编码器标定",
            limits->encoder_calibration_observer ? "电流上限" : "强拖电流",
            "A",
            0.001f,
            limits->current.current_limit_a);
        add(parameters,
            limits,
            0x5012,
            PARAMETER_FLOAT32,
            PARAMETER_DISABLED,
            "编码器标定",
            "标定速度",
            "rad/s",
            0.001f,
            limits->open_loop.speed_limit_rad_s);
    }
}
