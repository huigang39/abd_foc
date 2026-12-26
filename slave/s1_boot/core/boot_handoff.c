#include "boot_handoff.h"
#include <stddef.h>

static uint32_t handoff_checksum(const BootHandoff *handoff) {
    return boot_fast_crc32(handoff, offsetof(BootHandoff, crc32));
}

void boot_handoff_write(BootHandoff *handoff,
                        BootReason reason,
                        uint32_t image_version,
                        uint32_t slot,
                        uint32_t attempts,
                        uint32_t entry_address) {
    if (!handoff)
        return;
    *handoff = (BootHandoff){.magic = BOOT_HANDOFF_MAGIC,
                             .version = BOOT_HANDOFF_VERSION,
                             .reason = (uint32_t)reason,
                             .image_version = image_version,
                             .slot = slot,
                             .attempts = attempts,
                             .entry_address = entry_address,
                             .crc32 = 0u};
    handoff->crc32 = handoff_checksum(handoff);
}

bool boot_handoff_valid(const BootHandoff *handoff) {
    if (!handoff)
        return false;
    return handoff->magic == BOOT_HANDOFF_MAGIC && handoff->version == BOOT_HANDOFF_VERSION &&
           handoff->reason <= (uint32_t)BOOT_REASON_DIRECT &&
           handoff->crc32 == handoff_checksum(handoff);
}

bool boot_handoff_read(const BootHandoff *handoff, BootReason *reason, uint32_t *image_version) {
    if (!boot_handoff_valid(handoff))
        return false;
    if (reason)
        *reason = (BootReason)handoff->reason;
    if (image_version)
        *image_version = handoff->image_version;
    return true;
}

bool boot_jump(BootHandoff *handoff,
               BootReason reason,
               uint32_t image_version,
               uint32_t slot,
               uint32_t attempts,
               uint32_t entry_address,
               bool (*enter)(uint32_t)) {
    if (!handoff || !enter || !entry_address || reason > BOOT_REASON_DIRECT)
        return false;
    boot_handoff_write(handoff, reason, image_version, slot, attempts, entry_address);
    return enter(entry_address);
}
