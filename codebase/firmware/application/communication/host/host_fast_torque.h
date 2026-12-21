#ifndef ABD_APPLICATION_COMMUNICATION_HOST_FAST_TORQUE_H
#define ABD_APPLICATION_COMMUNICATION_HOST_FAST_TORQUE_H

#include <stdbool.h>
#include <stdint.h>

#define HOST_FAST_TORQUE_MAGIC 0x31515446u

typedef struct {
    uint32_t session, commit;
    float torque_nm;
    uint32_t checksum;
} HostFastTorqueSlot;

typedef struct {
    uint32_t magic, size, session, selected;
    uint32_t accepted_count, last_accepted_us, max_interval_us, last_seen_commit;
    uint32_t first_accepted_us, reserved[3];
    HostFastTorqueSlot slots[2];
} HostFastTorque;

void host_fast_torque_init(volatile HostFastTorque *mailbox);
uint32_t host_fast_torque_checksum(const HostFastTorqueSlot *slot);
bool host_fast_torque_read(volatile HostFastTorque *mailbox,
                           uint32_t session,
                           uint32_t full_commit,
                           bool enabled,
                           float limit_nm,
                           HostFastTorqueSlot *result);
void host_fast_torque_accepted(volatile HostFastTorque *mailbox, uint32_t now_us);

#endif
