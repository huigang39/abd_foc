#include "host_mailbox.h"
#include "checksum.h"
#include <stddef.h>

_Static_assert(sizeof(HostMailbox) == 256, "host mailbox size");
_Static_assert(offsetof(HostMailbox, command_echo) == 224, "host command echo offset");
_Static_assert(offsetof(HostMailbox, publication) == 100, "host publication offset");
_Static_assert(offsetof(HostMailbox, feedback) == 124, "host feedback offset");

uint32_t host_request_checksum(const volatile HostMailbox *mailbox) {
    const volatile uint8_t *bytes = (const volatile uint8_t *)mailbox;
    uint32_t crc = checksum_crc32_update(UINT32_MAX, bytes + 12, 16);
    return ~checksum_crc32_update(crc, bytes + 32, 68);
}

uint32_t host_feedback_checksum(const volatile HostMailbox *mailbox) {
    const volatile uint8_t *bytes = (const volatile uint8_t *)mailbox;
    uint32_t crc = checksum_crc32_update(UINT32_MAX, bytes + 104, 16);
    return ~checksum_crc32_update(crc, bytes + 124, 132);
}
