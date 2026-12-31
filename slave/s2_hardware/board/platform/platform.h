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

static inline void
platform_monitor_copy_unchecked(uint32_t address, uint32_t size, uint8_t *output) {
    if (size == 4u && (address & 3u) == 0u) {
        const uint32_t v = *(const volatile uint32_t *)(uintptr_t)address;
        output[0] = (uint8_t)v;
        output[1] = (uint8_t)(v >> 8);
        output[2] = (uint8_t)(v >> 16);
        output[3] = (uint8_t)(v >> 24);
        return;
    }
    if (size == 2u && (address & 1u) == 0u) {
        const uint16_t v = *(const volatile uint16_t *)(uintptr_t)address;
        output[0] = (uint8_t)v;
        output[1] = (uint8_t)(v >> 8);
        return;
    }
    if (size == 8u && (address & 3u) == 0u) {
        const volatile uint32_t *w = (const volatile uint32_t *)(uintptr_t)address;
        const uint32_t w0 = w[0];
        const uint32_t w1 = w[1];
        output[0] = (uint8_t)w0;
        output[1] = (uint8_t)(w0 >> 8);
        output[2] = (uint8_t)(w0 >> 16);
        output[3] = (uint8_t)(w0 >> 24);
        output[4] = (uint8_t)w1;
        output[5] = (uint8_t)(w1 >> 8);
        output[6] = (uint8_t)(w1 >> 16);
        output[7] = (uint8_t)(w1 >> 24);
        return;
    }
    const volatile uint8_t *source = (const volatile uint8_t *)(uintptr_t)address;
    for (unsigned j = 0; j < size; ++j)
        output[j] = source[j];
}

#endif
