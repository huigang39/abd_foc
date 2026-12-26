#ifndef PLATFORM_STARTUP_H
#define PLATFORM_STARTUP_H

#include <stdbool.h>
#include <stdint.h>
#include "composition/timebase.inc"

bool platform_startup(bool initialize_clocks);
uint32_t platform_time_us(void);

#endif
