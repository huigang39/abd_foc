#ifndef ETHERCAT_BRIDGE_H
#define ETHERCAT_BRIDGE_H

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
        atomic_thread_fence(memory_order_acquire);
        const volatile uint32_t *src =
            (const volatile uint32_t *)((const volatile uint8_t *)mailbox +
                                        offsetof(HostMailbox, feedback));
        uint32_t words[offsetof(EthercatFeedback, diagnostics) / sizeof(uint32_t)];
        for (unsigned i = 0u; i < sizeof(words) / sizeof(words[0]); ++i)
            words[i] = src[i];
        memcpy(&sample, words, sizeof(words));
        atomic_thread_fence(memory_order_acquire);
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
    HostMailbox staged = {0};
    staged.session = session;
    staged.lease_us = HOST_DEFAULT_LEASE_US;
    staged.request = request;
    staged.controlword = command ? command->controlword : 0;
    staged.mode = command ? command->mode : 10;
    staged.flags = command ? command->flags : 0;
    staged.sequence = command ? command->sequence : 0;
    if (command)
        memcpy(staged.values, &command->position, sizeof(staged.values));
    host_mailbox_publish_command(mailbox, &staged);
}

#endif
