#ifndef BOOT_HANDOFF_H
#define BOOT_HANDOFF_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

static inline uint32_t boot_u32_read_le(const uint8_t *data) {
    return (uint32_t)data[0] | ((uint32_t)data[1] << 8) | ((uint32_t)data[2] << 16) |
           ((uint32_t)data[3] << 24);
}

static inline void boot_u32_write_le(uint8_t *data, uint32_t value) {
    data[0] = (uint8_t)value;
    data[1] = (uint8_t)(value >> 8);
    data[2] = (uint8_t)(value >> 16);
    data[3] = (uint8_t)(value >> 24);
}

static inline uint32_t boot_fast_crc32(const void *data, size_t bytes) {
    static const uint32_t table[16] = {
        0x00000000u,
        0x1db71064u,
        0x3b6e20c8u,
        0x26d930acu,
        0x76dc4190u,
        0x6b6b51f4u,
        0x4db26158u,
        0x5005713cu,
        0xedb88320u,
        0xf00f9344u,
        0xd6d6a3e8u,
        0xcb61b38cu,
        0x9b64c2b0u,
        0x86d3d2d4u,
        0xa00ae278u,
        0xbdbdf21cu,
    };
    const uint8_t *input = (const uint8_t *)data;
    uint32_t crc = UINT32_MAX;
    for (size_t i = 0u; i < bytes; ++i) {
        crc ^= input[i];
        crc = (crc >> 4) ^ table[crc & 0x0fu];
        crc = (crc >> 4) ^ table[crc & 0x0fu];
    }
    return ~crc;
}

enum {
    BOOT_HANDOFF_MAGIC = 0x41424448u,
    BOOT_HANDOFF_VERSION = 1u
};

typedef enum {
    BOOT_REASON_COLD = 0,
    BOOT_REASON_CONFIRMED = 1,
    BOOT_REASON_TRIAL = 2,
    BOOT_REASON_ROLLBACK = 3,
    BOOT_REASON_RECOVERY = 4,
    BOOT_REASON_DIRECT = 5
} BootReason;

typedef struct {
    uint32_t magic;
    uint32_t version;
    uint32_t reason;
    uint32_t image_version;
    uint32_t slot;
    uint32_t attempts;
    uint32_t entry_address;
    uint32_t crc32;
} BootHandoff;

_Static_assert(sizeof(BootHandoff) == 32, "BootHandoff wire size");

void boot_handoff_write(BootHandoff *handoff,
                        BootReason reason,
                        uint32_t image_version,
                        uint32_t slot,
                        uint32_t attempts,
                        uint32_t entry_address);
bool boot_handoff_valid(const BootHandoff *handoff);
bool boot_handoff_read(const BootHandoff *handoff, BootReason *reason, uint32_t *image_version);
bool boot_jump(BootHandoff *handoff,
               BootReason reason,
               uint32_t image_version,
               uint32_t slot,
               uint32_t attempts,
               uint32_t entry_address,
               bool (*enter)(uint32_t));

#endif
