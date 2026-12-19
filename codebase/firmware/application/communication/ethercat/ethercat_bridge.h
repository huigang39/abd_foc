#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_BRIDGE_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_BRIDGE_H

#include "ethercat_protocol.h"
#include <stddef.h>
#include <stdatomic.h>
#include <string.h>

_Static_assert(offsetof(HostMailbox, command_echo) - offsetof(HostMailbox, feedback) ==
                   offsetof(EthercatFeedback, command_echo),
               "EtherCAT feedback layout");
_Static_assert(offsetof(HostMailbox, feedback) + offsetof(EthercatFeedback, diagnostics) ==
                   sizeof(HostMailbox),
               "EtherCAT feedback size");

static inline bool ethercat_read_feedback(volatile HostMailbox *mailbox, EthercatFeedback *out) {
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t before = mailbox->publication;
        if (before & 1u)
            continue;
        EthercatFeedback sample = {0};
        atomic_thread_fence(memory_order_seq_cst);
        const volatile uint8_t *src =
            (const volatile uint8_t *)mailbox + offsetof(HostMailbox, feedback);
        for (unsigned i = 0; i < offsetof(EthercatFeedback, diagnostics); ++i)
            ((uint8_t *)&sample)[i] = src[i];
        atomic_thread_fence(memory_order_seq_cst);
        if (before == mailbox->publication) {
            *out = sample;
            return true;
        }
    }
    return false;
}

static inline void ethercat_publish_command(volatile HostMailbox *mailbox,
                                            uint32_t session,
                                            const EthercatCommand *command,
                                            uint32_t request) {
    uint32_t commit = mailbox->commit + 2u;
    if (!commit)
        commit = 2u;
    mailbox->commit = commit - 1u;
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->session = session;
    mailbox->lease_us = HOST_LEGACY_LEASE_US;
    mailbox->request = request;
    mailbox->controlword = command ? command->controlword : 0;
    mailbox->mode = command ? command->mode : 10;
    mailbox->flags = command ? command->flags : 0;
    mailbox->sequence = command ? command->sequence : 0;
    uint32_t raw_values[15] = {0};
    if (command)
        memcpy(raw_values, &command->position, sizeof(raw_values));
    volatile uint32_t *dst_values = (volatile uint32_t *)mailbox->values;
    for (unsigned i = 0; i < 15; i++)
        dst_values[i] = raw_values[i];
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->commit = commit;
    atomic_thread_fence(memory_order_seq_cst);
}

#endif
