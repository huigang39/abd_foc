#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_RUNTIME_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_RUNTIME_H

#include "current_transport.h"
#include "hardware_transport.h"

typedef struct {
    uint32_t control_budget_us, reference_timeout_us, foc_budget_us;
    uint32_t fault_ignore_mask, fault_brake_mask;
    bool encoder_enabled;
} HardwareRuntimeConfig;

bool hardware_runtime_prepare(void);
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
