#include "host.h"
#include <stddef.h>

_Static_assert(sizeof(HostMailbox) == 256, "host mailbox size");
_Static_assert(offsetof(HostMailbox, command_echo) == 224, "host command echo offset");
_Static_assert(offsetof(HostMailbox, publication) == 100, "host publication offset");
_Static_assert(offsetof(HostMailbox, feedback) == 124, "host feedback offset");

static uint32_t checksum_bytes(uint32_t crc, const volatile uint8_t *data, size_t size) {
    for (size_t i = 0; i < size; ++i) {
        crc ^= data[i];
        for (unsigned bit = 0; bit < 8; ++bit)
            crc = (crc >> 1) ^ ((0u - (crc & 1u)) & 0xedb88320u);
    }
    return crc;
}

uint32_t host_request_checksum(const volatile HostMailbox *mailbox) {
    const volatile uint8_t *bytes = (const volatile uint8_t *)mailbox;
    uint32_t crc = checksum_bytes(UINT32_MAX, bytes + 12, 16);
    return ~checksum_bytes(crc, bytes + 32, 68);
}

uint32_t host_feedback_checksum(const volatile HostMailbox *mailbox) {
    const volatile uint8_t *bytes = (const volatile uint8_t *)mailbox;
    uint32_t crc = checksum_bytes(UINT32_MAX, bytes + 104, 16);
    return ~checksum_bytes(crc, bytes + 124, 132);
}
