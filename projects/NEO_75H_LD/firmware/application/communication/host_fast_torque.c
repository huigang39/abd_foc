#include "host_fast_torque.h"
#include <math.h>
#include <stddef.h>
#include <stdatomic.h>

_Static_assert(sizeof(HostFastTorque) == 80, "fast torque mailbox size");
_Static_assert(offsetof(HostFastTorque, slots) == 48, "fast torque slot offset");

static bool newer(uint32_t next, uint32_t previous) {
    const uint32_t delta = next - previous;
    return next && !(next & 1u) && delta && delta < 0x80000000u;
}

void host_fast_torque_init(volatile HostFastTorque *mailbox) {
    *mailbox = (HostFastTorque){.magic = HOST_FAST_TORQUE_MAGIC, .size = sizeof(*mailbox)};
}

uint32_t host_fast_torque_checksum(const HostFastTorqueSlot *slot) {
    const uint8_t *bytes = (const uint8_t *)slot;
    uint32_t crc = UINT32_MAX;
    for (unsigned i = 0; i < 12; ++i) {
        crc ^= bytes[i];
        for (unsigned bit = 0; bit < 8; ++bit)
            crc = (crc >> 1) ^ ((0u - (crc & 1u)) & 0xedb88320u);
    }
    return ~crc;
}

bool host_fast_torque_read(volatile HostFastTorque *mailbox, uint32_t session,
                          uint32_t full_commit, bool enabled, float limit_nm,
                          HostFastTorqueSlot *result) {
    if (mailbox->session != session) {
        mailbox->session = session;
        mailbox->accepted_count = 0;
        mailbox->last_accepted_us = 0;
        mailbox->first_accepted_us = 0;
        mailbox->max_interval_us = 0;
        mailbox->last_seen_commit = full_commit;
    }
    const uint32_t selected = mailbox->selected;
    if (!session || selected > 1u || !isfinite(limit_nm) || limit_nm <= 0)
        return false;
    const volatile HostFastTorqueSlot *source = &mailbox->slots[selected];
    const HostFastTorqueSlot slot = {.session = source->session, .commit = source->commit,
                                    .torque_nm = source->torque_nm, .checksum = source->checksum};
    atomic_thread_fence(memory_order_seq_cst);
    if (selected != mailbox->selected || slot.commit != source->commit ||
        slot.session != session || slot.checksum != host_fast_torque_checksum(&slot) ||
        !newer(slot.commit, mailbox->last_seen_commit) || !newer(slot.commit, full_commit))
        return false;
    mailbox->last_seen_commit = slot.commit;
    if (!enabled || !isfinite(slot.torque_nm) || fabsf(slot.torque_nm) > limit_nm)
        return false;
    *result = slot;
    return true;
}

void host_fast_torque_accepted(volatile HostFastTorque *mailbox, uint32_t now_us) {
    if (mailbox->accepted_count) {
        const uint32_t interval = now_us - mailbox->last_accepted_us;
        if (interval > mailbox->max_interval_us)
            mailbox->max_interval_us = interval;
    } else {
        mailbox->first_accepted_us = now_us;
    }
    ++mailbox->accepted_count;
    mailbox->last_accepted_us = now_us;
}
