#ifndef PLATFORM_RAM_H
#define PLATFORM_RAM_H

#include "core_maintenance.h"

void platform_ram_init(void);
int platform_core_park(void *context,
                       CoreMaintenanceTransport *transport,
                       unsigned core,
                       uint32_t session,
                       uint32_t token);

#endif
