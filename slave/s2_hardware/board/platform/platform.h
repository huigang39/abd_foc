#ifndef PLATFORM_H
#define PLATFORM_H

#include <stdbool.h>
#include <stdint.h>

#if defined(__ARMCC_VERSION)
#define PLATFORM_NOINIT(name, alignment)                                                           \
    __attribute__((section(".bss" name), used, aligned(alignment)))
#else
#define PLATFORM_NOINIT(name, alignment) __attribute__((section(name), used, aligned(alignment)))
#endif

uint32_t platform_clock_hz(void);

#include "platform_port.h"
#ifndef PLATFORM_RAMFUNC
#define PLATFORM_RAMFUNC
#endif
uint32_t platform_entry(void);
uint32_t platform_uid(uint8_t output[16]);
const void *platform_boot_handoff(void);
bool platform_watchdog_start(void);
void platform_watchdog_feed(void);

#endif
