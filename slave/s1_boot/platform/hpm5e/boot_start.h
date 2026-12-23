#ifndef BOOT_START_H
#define BOOT_START_H

#include "bootloader.h"

enum {
    BOOT_HPM_CORE = 3u,
    BOOT_HPM_HEADER_TAG = 0xbfu,
    BOOT_HPM_HEADER_VERSION = 0x10u,
    BOOT_HPM_HEADER_BYTES = 144u,
    BOOT_HPM_APP_ENTRY_OFFSET = 0x100u
};

typedef struct {
    uint32_t core, base, region_bytes, entry, image_bytes;
} BootStartEntry;

bool boot_start_validate_entry(uint32_t core,
                               uint32_t base,
                               uint32_t region_bytes,
                               uint32_t image_bytes,
                               const uint8_t header[BOOT_HPM_HEADER_BYTES],
                               BootStartEntry *entry);
bool boot_start_inspect(Bootloader *loader, BootStartEntry entries[BOOT_MAX_IMAGES]);
bool boot_start_inspect_direct(const BootConfiguration *configuration,
                               bool (*read_fn)(uint32_t, void *, size_t),
                               BootStartEntry entries[BOOT_MAX_IMAGES]);
bool boot_start_io_initialize(void);
bool boot_start_io_enter(const BootStartEntry *entry);

#endif
