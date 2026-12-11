#ifndef ABD_BOOTLOADER_BOOT_FOE_H
#define ABD_BOOTLOADER_BOOT_FOE_H

#include "bootloader.h"

typedef struct {
    Bootloader *loader;
    uint32_t sequence, received, updated_us, timeout_us, password;
    size_t block_bytes, previous_bytes;
    uint8_t previous_digest[32];
    bool active, complete;
} BootFoe;

bool boot_foe_init(
    BootFoe *foe, Bootloader *loader, size_t block_bytes, uint32_t timeout_us, uint32_t password);
size_t boot_foe_receive(BootFoe *foe,
                        bool bootstrap,
                        uint32_t now_us,
                        const void *packet,
                        size_t bytes,
                        uint8_t response[6]);
void boot_foe_poll(BootFoe *foe, uint32_t now_us);

#endif
