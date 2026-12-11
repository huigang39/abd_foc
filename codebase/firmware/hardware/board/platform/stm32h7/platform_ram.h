#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_RAM_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_RAM_H

#include "core_maintenance.h"

void platform_ram_init(void);
int platform_core_park(void *context,
                       CoreMaintenanceTransport *transport,
                       unsigned core,
                       uint32_t session,
                       uint32_t token);

#endif
