#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_SHARED_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_SHARED_H

#include "host.h"
#include "platform_memory.h"
#include <stdatomic.h>

#define ETHERCAT_MAILBOX ((volatile HostMailbox *)platform_shared_region(PLATFORM_ETHERCAT_MAILBOX))

typedef struct {
    uint32_t operational, transport_fault, ready;
} EthercatStatus;

_Static_assert(sizeof(EthercatStatus) <= 0x10u, "EtherCAT status must not overlap flash parking");

typedef struct {
    uint32_t diagnostics_sequence, diagnostics[37];
} EthercatDiagnostics;

_Static_assert(sizeof(EthercatDiagnostics) <= 0x100u,
               "EtherCAT diagnostics must fit its shared region");

#define ETHERCAT_SHARED_STATUS                                                                     \
    ((volatile EthercatStatus *)platform_shared_region(PLATFORM_ETHERCAT_STATUS))
#define ETHERCAT_SHARED_DIAGNOSTICS                                                                \
    ((volatile EthercatDiagnostics *)platform_shared_region(PLATFORM_ETHERCAT_DIAGNOSTICS))

static inline void ethercat_publish_diagnostics(volatile EthercatDiagnostics *shared,
                                                const uint32_t *words) {
    const uint32_t next = (shared->diagnostics_sequence + 2u) & ~1u;
    shared->diagnostics_sequence = next | 1u;
    atomic_thread_fence(memory_order_release);
    for (unsigned i = 0; i < 37; ++i)
        shared->diagnostics[i] = words[i];
    atomic_thread_fence(memory_order_release);
    shared->diagnostics_sequence = next;
}

static inline bool ethercat_read_diagnostics(const volatile EthercatDiagnostics *shared,
                                             uint32_t *words) {
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t first = shared->diagnostics_sequence;
        if (first & 1u)
            continue;
        atomic_thread_fence(memory_order_acquire);
        uint32_t copy[37];
        for (unsigned i = 0; i < 37; ++i)
            copy[i] = shared->diagnostics[i];
        atomic_thread_fence(memory_order_acquire);
        if (first != shared->diagnostics_sequence || copy[0] != 0x31474444u)
            continue;
        for (unsigned i = 0; i < 37; ++i)
            words[i] = copy[i];
        return true;
    }
    return false;
}

#endif
