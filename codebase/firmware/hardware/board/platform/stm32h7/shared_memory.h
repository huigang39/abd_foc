#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_SHARED_MEMORY_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_SHARED_MEMORY_H

#include "platform_memory.h"
#include <stdint.h>

static inline volatile void *stm32_shared_region(PlatformSharedRegion region) {
    static const uintptr_t addresses[] = {0x38000400u, 0x38000600u, 0x38000620u, 0x38000700u};
    return (unsigned)region < sizeof(addresses) / sizeof(addresses[0])
               ? (volatile void *)addresses[region]
               : (volatile void *)0;
}

#endif
