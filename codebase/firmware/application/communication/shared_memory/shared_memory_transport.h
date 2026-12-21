#ifndef ABD_APPLICATION_COMMUNICATION_SHARED_MEMORY_TRANSPORT_H
#define ABD_APPLICATION_COMMUNICATION_SHARED_MEMORY_TRANSPORT_H

#include "host.h"
#include "shared_memory_port.h"

#define SHARED_MEMORY_PROTOCOL 0x41424432u
#define SHARED_MEMORY_BYTES 0x7000u

typedef struct {
    HostState host;
    HostMailbox mailbox;
    volatile uint8_t *memory;
    uint32_t sequence, checksum;
    uint8_t special, combined_stage;
    bool combined_started;
} SharedMemoryTransport;

void shared_memory_transport_init(SharedMemoryTransport *state, SharedMemoryPort port);
void shared_memory_transport_receive(SharedMemoryTransport *state,
                                     const DriveConfig *config,
                                     uint32_t now_us);
void shared_memory_transport_feedback(SharedMemoryTransport *state,
                                      const DriveFrame *frame,
                                      const DriveConfig *config,
                                      const DriveOutput *output);

#endif
