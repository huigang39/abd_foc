#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_MONITOR_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_MONITOR_H

#include "platform.h"
#include <stddef.h>

static inline volatile void *platform_monitor_shared(void) {
    return (volatile void *)0x38000a00u;
}

static inline bool platform_monitor_read(uint32_t address, uint32_t size, uint8_t *output) {
    const uint32_t ranges[][2] = {{0x08000000u, 0x08200000u},
                                  {0x20000000u, 0x20020000u},
                                  {0x24000000u, 0x24080000u},
                                  {0x30000000u, 0x30048000u},
                                  {0x38000000u, 0x38010000u}};
    if (!size || address > UINT32_MAX - size)
        return false;
    if (address >= 0x20000000u && address < 0x20020000u && ((SCB->CPUID >> 4) & 0xfffu) != 0xc27u)
        return false;
    for (unsigned i = 0; i < sizeof(ranges) / sizeof(*ranges); ++i) {
        if (address >= ranges[i][0] && address + size <= ranges[i][1]) {
            const volatile uint8_t *source = (const volatile uint8_t *)(uintptr_t)address;
            for (unsigned j = 0; j < size; ++j)
                output[j] = source[j];
            return true;
        }
    }
    return false;
}

#endif
