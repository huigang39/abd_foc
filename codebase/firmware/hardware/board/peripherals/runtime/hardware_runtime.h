#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_RUNTIME_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_RUNTIME_H

#include "current_transport.h"
#include "hardware_transport.h"

typedef struct {
    uint32_t control_budget_us, reference_timeout_us, foc_budget_us;
    uint32_t fault_ignore_mask, fault_brake_mask;
    uint32_t encoder_baud, torque_baud, torque_model, motor_ntc_model;
    uint32_t board_ntc_model, motor_fresh_timeout_us, output_fresh_timeout_us;
    uint32_t checksum_failure_us, torque_fresh_us, torque_checksum_us;
    float board_bus_scale;
    bool encoder_enabled;
} HardwareRuntimeConfig;

bool hardware_runtime_prepare(void);
uint32_t hardware_runtime_ntc_model(unsigned channel);
float hardware_runtime_bus_scale(void);
bool hardware_runtime_init(CurrentTransport *current,
                           HardwareTransport *hardware,
                           const HardwareRuntimeConfig *config,
                           void (*notify)(void *),
                           void *context);
bool hardware_runtime_start(void);
bool hardware_runtime_set_current_executor(CurrentExecutor execute);
void hardware_runtime_stop(void);
void hardware_runtime_poll(void);
void hardware_runtime_communication_poll(void);
void hardware_runtime_temperature_poll(void);

#endif
