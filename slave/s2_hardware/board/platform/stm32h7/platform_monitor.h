#ifndef PLATFORM_MONITOR_H
#define PLATFORM_MONITOR_H

#include "platform.h"
#include <stddef.h>

static inline volatile void *platform_monitor_shared(void) {
    return (volatile void *)0x38000a00u;
}

static inline bool platform_monitor_validate(uint32_t address, uint32_t size) {
    const uint32_t ranges[][2] = {{0x20000000u, 0x20020000u},
                                  {0x24000000u, 0x24080000u},
                                  {0x30000000u, 0x30048000u},
                                  {0x38000000u, 0x38010000u}};
    if (!size || address > UINT32_MAX - size)
        return false;
    if (address >= 0x20000000u && address < 0x20020000u && ((SCB->CPUID >> 4) & 0xfffu) != 0xc27u)
        return false;
    for (unsigned i = 0; i < sizeof(ranges) / sizeof(*ranges); ++i) {
        if (address >= ranges[i][0] && address + size <= ranges[i][1])
            return true;
    }
    return false;
}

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

static inline bool platform_monitor_read(uint32_t address, uint32_t size, uint8_t *output) {
    if (!platform_monitor_validate(address, size))
        return false;
    if (output)
        platform_monitor_copy_unchecked(address, size, output);
    return true;
}

#endif
