#ifndef BOOT_HANDOFF_H
#define BOOT_HANDOFF_H

#include <stdbool.h>
#include <stdint.h>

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
