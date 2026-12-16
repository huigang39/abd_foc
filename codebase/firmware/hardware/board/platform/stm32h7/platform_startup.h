#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_STARTUP_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_STARTUP_H

#include <stdbool.h>
#include <stdint.h>
#include "composition/timebase.inc"

bool platform_startup(bool initialize_clocks);
uint32_t platform_time_us(void);

#endif
