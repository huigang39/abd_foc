#include "host_fast_torque.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static HostFastTorqueSlot packet(uint32_t session, uint32_t commit, float torque_nm) {
    HostFastTorqueSlot slot = {.session = session, .commit = commit, .torque_nm = torque_nm};
    slot.checksum = host_fast_torque_checksum(&slot);
    return slot;
}

int main(void) {
    HostFastTorque mailbox;
    HostFastTorqueSlot result;
    host_fast_torque_init(&mailbox);
    assert(mailbox.magic == HOST_FAST_TORQUE_MAGIC && mailbox.size == 80);
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    mailbox.slots[0] = packet(7, 4, .2f);
    assert(host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    assert(result.torque_nm == .2f);
    host_fast_torque_accepted(&mailbox, 1000);
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    mailbox.slots[1] = packet(7, 6, -.2f);
    mailbox.slots[1].torque_nm = 8;
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    assert(mailbox.slots[mailbox.selected].torque_nm == .2f);
    mailbox.selected = 1;
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    mailbox.slots[1] = packet(7, 6, -.2f);
    assert(host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    host_fast_torque_accepted(&mailbox, 2000);
    assert(mailbox.accepted_count == 2 && mailbox.max_interval_us == 1000);
    assert(mailbox.first_accepted_us == 1000 && mailbox.last_accepted_us == 2000);
    mailbox.slots[1] = packet(8, 8, .5f);
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    mailbox.slots[1] = packet(7, 8, .5f);
    assert(!host_fast_torque_read(&mailbox, 7, 2, false, 10, &result));
    assert(!host_fast_torque_read(&mailbox, 7, 2, true, 10, &result));
    mailbox.slots[1] = packet(7, 10, .5f);
    assert(!host_fast_torque_read(&mailbox, 7, 12, true, 10, &result));
    mailbox.slots[1] = packet(7, 14, NAN);
    assert(!host_fast_torque_read(&mailbox, 7, 12, true, 10, &result));
    mailbox.slots[1] = packet(7, 16, 10.1f);
    assert(!host_fast_torque_read(&mailbox, 7, 12, true, 10, &result));
    mailbox.slots[1] = packet(7, 19, .5f);
    assert(!host_fast_torque_read(&mailbox, 7, 12, true, 10, &result));
    mailbox.slots[1] = packet(7, 20, .5f);
    assert(!host_fast_torque_read(&mailbox, 0, 12, true, 10, &result));
    assert(!host_fast_torque_read(&mailbox, 9, 22, true, 10, &result));
    mailbox.slots[0] = packet(9, 24, .5f);
    mailbox.selected = 0;
    assert(host_fast_torque_read(&mailbox, 9, 22, true, 10, &result));
    mailbox.last_seen_commit = UINT32_MAX-1;
    mailbox.slots[1] = packet(9, 2, .5f);
    mailbox.selected = 1;
    assert(host_fast_torque_read(&mailbox, 9, UINT32_MAX-3, true, 10, &result));
    puts("host_fast_torque tests passed");
    return 0;
}
