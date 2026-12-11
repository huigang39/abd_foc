#ifndef ABD_APPLICATION_COMMUNICATION_NEO_SHARED_MEMORY_H
#define ABD_APPLICATION_COMMUNICATION_NEO_SHARED_MEMORY_H

#include "host.h"

#define NEO_SHARED_PROTOCOL 0x41424432u
#define NEO_SHARED_BYTES 0x7000u

typedef struct {
    HostState host;
    HostMailbox mailbox;
    volatile uint8_t *memory;
    uint32_t sequence, checksum;
    uint8_t special, combined_stage;
    bool combined_started;
} NeoSharedMemory;

void neo_shared_memory_init(NeoSharedMemory *state, volatile void *memory);
void neo_shared_memory_receive(NeoSharedMemory *state, const DriveConfig *config, uint32_t now_us);
void neo_shared_memory_feedback(NeoSharedMemory *state,
                                const DriveFrame *frame,
                                const DriveConfig *config,
                                const DriveOutput *output);
void neo_shared_memory_start(void);

#endif
