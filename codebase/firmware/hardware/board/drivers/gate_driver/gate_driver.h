#ifndef ABD_HARDWARE_BOARD_DRIVERS_GATE_DRIVER_GATE_DRIVER_H
#define ABD_HARDWARE_BOARD_DRIVERS_GATE_DRIVER_GATE_DRIVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint8_t port, pin;
    bool enable_high;
} GateDriverConfig;

extern const GateDriverConfig gate_driver_config;

bool gate_driver_start(const GateDriverConfig *config);

bool gate_driver_set_enabled(bool enabled);
bool gate_driver_ready(void);
bool gate_driver_fault(void);
void gate_driver_service(uint32_t now_us);

#endif
