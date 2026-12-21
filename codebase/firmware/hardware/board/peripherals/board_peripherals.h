#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_BOARD_PERIPHERALS_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_BOARD_PERIPHERALS_H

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
} BoardConfig;

typedef struct {
    float phase_adc[3], bus_v, terminal_v[3];
    bool terminal_v_valid;
    float inverter_temperature_c, motor_temperature_c;
    bool inverter_temperature_valid, motor_temperature_valid;
    uint32_t now_us, sequence, source_faults;
    bool hardware_fault;
} BoardFrame;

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

#endif
