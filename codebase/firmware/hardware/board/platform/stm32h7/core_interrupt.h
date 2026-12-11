#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_CORE_INTERRUPT_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_CORE_INTERRUPT_H

#include <stdbool.h>
#include <stdint.h>

bool core_interrupt_start(unsigned channel, void (*handler)(void *), void *context);
void core_interrupt_stop(void);
bool core_interrupt_notify(unsigned channel);

#endif
