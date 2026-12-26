#ifndef BOARD_PERIPHERALS_H
#define BOARD_PERIPHERALS_H

#include <math.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint32_t pwm_hz, deadtime_ns, adc_clock_hz, adc_bits;
    uint32_t adc_trigger_divider;
    float phase_sample_cycles[3], bus_sample_cycles;
    float adc_reference_v, bus_voltage_scale, duty_min, duty_max;
    uint32_t adc_channels[6], adc_ports[6], adc_pins[6];
    uint32_t temperature_models[2];
    float temperature_sample_cycles[2], temperature_divider_ohm[2];
    float terminal_voltage_scale, terminal_sample_cycles;
    uint32_t terminal_adc_channels[3], terminal_adc_ports[3], terminal_adc_pins[3];
    uint32_t pwm_timer, pwm_ports[6], pwm_pins[6];
} BoardConfig;

typedef struct {
    float phase_adc[3], bus_v, terminal_v[3];
    bool terminal_v_valid;
    float inverter_temperature_c, motor_temperature_c;
    bool inverter_temperature_valid, motor_temperature_valid;
    uint32_t now_us, sequence, source_faults;
    bool hardware_fault;
} BoardFrame;

static inline bool board_deadtime_fits(const BoardConfig *config) {
    if (!config || !config->pwm_hz)
        return false;
    const float period_ns = 1.0e9f / (float)config->pwm_hz;
    return period_ns * config->duty_min > 2.0f * (float)config->deadtime_ns;
}

#if defined(__GNUC__) || defined(__clang__)
#define BOARD_ALWAYS_INLINE static inline __attribute__((always_inline))
#else
#define BOARD_ALWAYS_INLINE static inline
#endif

BOARD_ALWAYS_INLINE
uint32_t board_pwm_compare(float duty, float scale, uint32_t min_ticks, uint32_t max_ticks) {
    uint32_t ticks = (uint32_t)(duty * scale + 0.5f);
    if (ticks < min_ticks)
        ticks = min_ticks;
    if (ticks > max_ticks)
        ticks = max_ticks;
    return ticks;
}

static inline bool board_duty_limits_valid(const BoardConfig *config) {
    return config && isfinite(config->duty_min) && isfinite(config->duty_max) &&
           config->duty_min > 0.0f && config->duty_max <= 1.0f &&
           config->duty_min < config->duty_max;
}

BOARD_ALWAYS_INLINE bool board_duty_valid(const BoardConfig *config, const float duty[3]) {
    if (!config || !duty)
        return false;
    for (unsigned i = 0; i < 3; ++i)
        if (!isfinite(duty[i]) || !(duty[i] >= config->duty_min && duty[i] <= config->duty_max))
            return false;
    return true;
}

static inline uint32_t board_record_frame(volatile uint32_t *count) {
    const uint32_t current = *count;
    if (current == UINT32_MAX)
        return current;
    *count = current + 1u;
    return current + 1u;
}

extern const BoardConfig board_config;
bool board_validate_config(const BoardConfig *config);
bool board_init(const BoardConfig *config);

bool board_start(void);

void board_control_frame(const BoardFrame *frame);
void board_control_timing(uint32_t started_ticks);
void board_apply(const float duty[3], bool gate_enable, bool short_circuit);
void board_gate_off(void);

void board_poll(void);
void board_temperature_poll(void);
uint32_t board_now_us(void);
uint32_t board_uart_clock_hz(void);

static inline bool board_frame_overdue(const volatile uint32_t *last_frame_us, uint32_t limit_us) {
    const uint32_t previous = *last_frame_us;
    return (uint32_t)(board_now_us() - previous) > limit_us && *last_frame_us == previous;
}

typedef enum {
    BOARD_ADC_SAMPLE = 0,
    BOARD_ADC_RESYNC_RESET = 1,
    BOARD_ADC_RESYNC_WAIT = 2,
    BOARD_ADC_RESYNC_FAULT = 3
} BoardAdcResync;

static inline BoardAdcResync board_adc_resync_step(bool gate_on,
                                                   bool overdue,
                                                   uint32_t elapsed_us,
                                                   uint32_t min_interval_us,
                                                   volatile uint8_t *resync_frames,
                                                   uint8_t reset_frames) {
    if (!gate_on && overdue) {
        *resync_frames = reset_frames;
        return BOARD_ADC_RESYNC_RESET;
    }
    if (*resync_frames) {
        if (gate_on) {
            *resync_frames = 0u;
            return BOARD_ADC_RESYNC_FAULT;
        }
        if (elapsed_us < min_interval_us)
            return BOARD_ADC_RESYNC_RESET;
        return BOARD_ADC_RESYNC_WAIT;
    }
    return BOARD_ADC_SAMPLE;
}

#endif
