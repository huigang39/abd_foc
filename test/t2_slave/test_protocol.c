#include "byte_order.h"
#include "checksum.h"
#include "host_mailbox.h"
#include "host_fast_torque.h"
#include <assert.h>

static void test_crc_tables(void) {
    uint8_t bytes[257];
    for (unsigned i = 0; i < sizeof(bytes); ++i)
        bytes[i] = (uint8_t)(i * 127u + 51u);
    assert(checksum_crc16_modbus(NULL, 0) == UINT16_MAX);
    for (unsigned offset = 0; offset < 4; ++offset) {
        const uint8_t *start = bytes + offset;
        uint32_t crc32 = UINT32_MAX;
        uint16_t crc16 = UINT16_MAX;
        for (unsigned length = 1; length <= sizeof(bytes) - offset; ++length) {
            crc32 ^= start[length - 1];
            crc16 ^= start[length - 1];
            for (unsigned bit = 0; bit < 8; ++bit) {
                crc32 = (crc32 >> 1) ^ ((crc32 & 1u) ? 0xedb88320u : 0);
                crc16 = (uint16_t)((crc16 >> 1) ^ ((crc16 & 1u) ? 0xa001u : 0));
            }
            assert(checksum_crc16_modbus(start, length) == crc16);
            assert(checksum_crc32(start, length) == ~crc32);
            const unsigned split = length / 2;
            const uint32_t partial = checksum_crc32_update(UINT32_MAX, start, split);
            assert(checksum_crc32_update(partial, start + split, length - split) == crc32);
        }
    }
}

int main(void) {
    test_crc_tables();
    const uint8_t *vector = (const uint8_t *)"123456789";
    const uint32_t crc = checksum_crc32_update(UINT32_MAX, vector, 3);
    assert(~checksum_crc32_update(crc, vector + 3, 6) == 0xcbf43926u);
    assert(checksum_crc32(vector, 9) == 0xcbf43926u);
    assert(checksum_crc32(NULL, 0) == 0);
    assert(checksum_crc16_modbus(vector, 9) == 0x4b37u);
    uint8_t bytes[9];
    byte_order_write_u16_le(bytes + 1, 0x1234);
    assert(bytes[1] == 0x34 && bytes[2] == 0x12 && byte_order_read_u16_le(bytes + 1) == 0x1234);
    byte_order_write_u64_le(bytes + 1, UINT64_C(0x0102030405060708));
    assert(bytes[1] == 8 && bytes[8] == 1);
    assert(byte_order_read_u64_le(bytes + 1) == UINT64_C(0x0102030405060708));
    assert(host_commit_newer(2, UINT32_MAX - 1));
    assert(!host_commit_newer(0, UINT32_MAX - 1));
    assert(!host_commit_newer(3, 2));
    assert(!host_commit_newer(2, 4));
    HostMailbox mailbox = {.commit = 4, .session = 123, .request = 1, .mode = 9};
    mailbox.reserved = host_request_checksum(&mailbox);
    mailbox.reserved_out = host_feedback_checksum(&mailbox);
    assert(mailbox.reserved == host_request_checksum(&mailbox));
    assert(mailbox.reserved_out == host_feedback_checksum(&mailbox));
    mailbox.values[14] = 2;
    assert(mailbox.reserved != host_request_checksum(&mailbox));
    assert(mailbox.reserved_out == host_feedback_checksum(&mailbox));
    mailbox.command_echo.flags = 17;
    assert(mailbox.reserved_out != host_feedback_checksum(&mailbox));
    HostFastTorqueSlot slot = {.session = 7, .commit = 2, .torque_nm = 1.0f};
    assert(host_fast_torque_checksum(&slot) == checksum_crc32(&slot, 12));
    return 0;
}
