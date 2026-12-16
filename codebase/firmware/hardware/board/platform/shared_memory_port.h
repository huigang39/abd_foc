#ifndef ABD_HARDWARE_BOARD_PLATFORM_SHARED_MEMORY_PORT_H
#define ABD_HARDWARE_BOARD_PLATFORM_SHARED_MEMORY_PORT_H

#include <stdint.h>

typedef struct {
    volatile uint8_t *memory;
    uint32_t uid[3], version;
    const char description[48];
} SharedMemoryPort;

SharedMemoryPort shared_memory_port_open(void);
void shared_memory_port_start(void);

#endif
