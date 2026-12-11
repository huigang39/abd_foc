#ifndef ABD_HARDWARE_BOARD_DRIVERS_GATE_DRIVER_DRV8353_H
#define ABD_HARDWARE_BOARD_DRIVERS_GATE_DRIVER_DRV8353_H

#include "spi.h"

typedef struct {
    SpiConfig spi;
    uint16_t control, high_side, low_side, overcurrent, amplifier;
} Drv8353Config;

extern const Drv8353Config drv8353_config;

#endif
