#ifndef SHARED_MEMORY_TRANSPORT_H
#define SHARED_MEMORY_TRANSPORT_H

#include "host.h"
#include "shared_memory_port.h"

#define SHARED_MEMORY_PROTOCOL 0x41424432u
#define SHARED_MEMORY_BYTES 0x7000u

typedef struct {
    HostState host;
    HostMailbox mailbox;
    volatile uint8_t *memory;
    uint32_t sequence, checksum, fsaneo_sequence;
    uint16_t tuning_pd_raw[2], config_pd_raw[2];
    uint32_t tuning_loop_raw[6], config_loop_raw[6];
    uint8_t special, combined_stage, protocol_mode, fsaneo_special_acked;
    bool combined_started, tuning_seeded, tuning_preop_dirty, tuning_writeback_pending;
    bool fsaneo_active;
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
