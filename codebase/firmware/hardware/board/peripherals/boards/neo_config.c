#include "board_peripherals.h"
#include "ntc.h"
#include <math.h>
#define BOARD_TIMER_HZ 200000000U
#define BOARD_ADC_HZ 25000000U

static bool valid_sample_time(float cycles) {
    return cycles == 1.5f || cycles == 2.5f || cycles == 8.5f || cycles == 16.5f ||
           cycles == 32.5f || cycles == 64.5f || cycles == 387.5f || cycles == 810.5f;
}

bool board_validate_config(const BoardConfig *config) {
    if (!config || config->pwm_hz < 10000U || config->pwm_hz > 100000U ||
        !config->adc_trigger_divider || config->adc_trigger_divider > 10U ||
        config->pwm_hz > 40000U * config->adc_trigger_divider ||
        config->pwm_hz < 10000U * config->adc_trigger_divider ||
        (1000000U * config->adc_trigger_divider) % config->pwm_hz ||
        BOARD_TIMER_HZ % config->pwm_hz || config->adc_clock_hz != BOARD_ADC_HZ ||
        config->deadtime_ns == 0U || config->deadtime_ns > 2555U || config->deadtime_ns % 5U ||
        !isfinite(config->adc_reference_v) || config->adc_reference_v < 1.62f ||
        config->adc_reference_v > 3.6f || !isfinite(config->bus_voltage_scale) ||
        config->bus_voltage_scale <= 0.0f ||
        !isfinite(config->bus_voltage_scale * config->adc_reference_v) ||
        !isfinite(config->duty_min) || !isfinite(config->duty_max) || config->duty_min <= 0.0f ||
        config->duty_max > 1.0f || config->duty_min >= config->duty_max ||
        !valid_sample_time(config->bus_sample_cycles))
        return false;
    for (unsigned i = 0; i < 3; ++i) {
        if (!valid_sample_time(config->phase_sample_cycles[i]) ||
            config->phase_sample_cycles[i] != config->phase_sample_cycles[0])
            return false;
    }
    for (unsigned i = 0; i < 2; ++i)
        if (config->temperature_models[i] > NTC_B3900_100K ||
            (config->temperature_models[i] &&
             (!valid_sample_time(config->temperature_sample_cycles[i]) ||
              !isfinite(config->temperature_divider_ohm[i]) ||
              config->temperature_divider_ohm[i] < 1.0f ||
              config->temperature_divider_ohm[i] > 1000000.0f)))
            return false;
    for (unsigned i = 0; i < 6; ++i) {
        if (i >= 4 && !config->temperature_models[i - 4]) continue;
        if (config->adc_ports[i] < 1u || config->adc_ports[i] > 8u ||
            config->adc_pins[i] > 15u || config->adc_channels[i] >= 20u) return false;
    }
    if (config->adc_bits != 8U && config->adc_bits != 10U && config->adc_bits != 12U &&
        config->adc_bits != 14U && config->adc_bits != 16U)
        return false;
    const float period_ns = 1.0e9f / (float)config->pwm_hz;
    if (period_ns * config->duty_min <= 2.0f * (float)config->deadtime_ns)
        return false;
    const float sequence_ns = (config->phase_sample_cycles[0] + config->bus_sample_cycles +
                               (float)config->adc_bits + 5.0f) *
                              (1.0e9f / (float)BOARD_ADC_HZ);
    if (sequence_ns >= period_ns * 0.5f)
        return false;
    return true;
}
