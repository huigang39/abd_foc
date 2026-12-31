#ifndef PLATFORM_MONITOR_H
#define PLATFORM_MONITOR_H

#include "platform.h"
#include <stddef.h>

static inline volatile void *platform_monitor_shared(void) {
    return (volatile void *)0xF0200A00u;
}

static inline bool platform_monitor_validate(uint32_t address, uint32_t size) {
    const uint32_t ranges[][2] = {
        {0x00200000u, 0x00220000u}, {0x01200000u, 0x01240000u}, {0xF0200000u, 0xF0208000u}};
    if (!size || address > UINT32_MAX - size)
        return false;
    for (unsigned i = 0; i < sizeof(ranges) / sizeof(*ranges); ++i) {
        if (address >= ranges[i][0] && address + size <= ranges[i][1])
            return true;
    }
    return false;
}

#endif
