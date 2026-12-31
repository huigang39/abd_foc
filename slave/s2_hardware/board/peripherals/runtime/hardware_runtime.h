#ifndef HARDWARE_RUNTIME_H
#define HARDWARE_RUNTIME_H

#include "current_transport.h"
#include "gate_driver.h"
#include "hardware_transport.h"

typedef struct {
    uint32_t control_budget_us, reference_timeout_us, foc_budget_us, foc_max_overruns;
    uint32_t fault_warning_mask, fault_brake_mask;
    uint32_t encoder_model, encoder_baud, torque_baud, torque_model, motor_ntc_model;
    uint32_t encoder_motor_bits, encoder_output_bits;
    uint32_t board_ntc_model, motor_fresh_timeout_us, output_fresh_timeout_us;
    float motor_ntc_divider_ohm;
    uint32_t checksum_failure_us, torque_fresh_us, torque_checksum_us;
    uint32_t board_hardware_profile;
    uint32_t pwm_hz, deadtime_ns, adc_bits, adc_trigger_divider;
    uint32_t pwm_timer, board_pwm_pins[6];
    uint32_t encoder_query_us, encoder_tx_us, encoder_single_us, encoder_both_us;
    float board_bus_scale, board_terminal_scale, duty_min, duty_max;
    float board_amp_gain;
    uint32_t board_adc_pins[6], board_terminal_adc_pins[3];
    bool gate_driver_override;
    uint32_t gate_driver_model, gate_driver_enable_pin, gate_driver_enable_level;
    uint32_t gate_driver_spi_instance;
    uint32_t gate_driver_spi_sck, gate_driver_spi_nss, gate_driver_spi_mosi, gate_driver_spi_miso;
    uint32_t gate_driver_source_high_ma, gate_driver_sink_high_ma;
    uint32_t gate_driver_source_low_ma, gate_driver_sink_low_ma;
    uint32_t gate_driver_deadtime_ns, gate_driver_vds_mv, gate_driver_deglitch_us;
    uint32_t encoder_uart_instance, encoder_uart_tx, encoder_uart_rx, encoder_uart_de;
    uint32_t torque_uart_instance, torque_uart_tx, torque_uart_rx, torque_uart_de;
    bool encoder_enabled;
} HardwareRuntimeConfig;

bool hardware_runtime_prepare(void);
bool hardware_runtime_preparing(void);
const GateDriverConfig *hardware_runtime_gate_driver(void);
uint32_t hardware_runtime_ntc_model(unsigned channel);
float hardware_runtime_bus_scale(void);
bool hardware_runtime_init(CurrentTransport *current,
                           HardwareTransport *hardware,
                           const HardwareRuntimeConfig *config,
                           void (*notify)(void *),
                           void *context);
bool hardware_runtime_start(void);
bool hardware_runtime_set_current_executor(CurrentExecutor execute);
bool hardware_runtime_set_current_direct(CurrentDirectStep step, const DriveSample *sample);
bool hardware_runtime_enable_direct_feedback(void);
bool hardware_runtime_read_feedback(CurrentFeedback *feedback, uint32_t *sequence);
void hardware_runtime_stop(void);
void hardware_runtime_poll(void);
void hardware_runtime_communication_poll(void);
void hardware_runtime_temperature_poll(void);

#endif
