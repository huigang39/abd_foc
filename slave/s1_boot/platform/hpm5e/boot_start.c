#include "boot_start.h"
#include "boot_flash.h"
#include "boot_flash_io.h"
#include <string.h>

static uint16_t read_u16(const uint8_t *data) {
    return (uint16_t)((uint16_t)data[0] | (uint16_t)((uint16_t)data[1] << 8));
}

bool boot_start_validate_entry(uint32_t core,
                               uint32_t base,
                               uint32_t region_bytes,
                               uint32_t image_bytes,
                               const uint8_t header[BOOT_HPM_HEADER_BYTES],
                               BootStartEntry *entry) {
    uint32_t rel = 0u;
    if (!entry || !header || core != BOOT_HPM_CORE || base % BOOT_FLASH_SECTOR_BYTES != 0u ||
        region_bytes < BOOT_FLASH_SECTOR_BYTES || image_bytes < BOOT_HPM_APP_ENTRY_OFFSET ||
        image_bytes > region_bytes ||
        !boot_flash_resolve(BOOT_FLASH_BYTES, base, region_bytes, &rel))
        return false;
    if (header[0] != BOOT_HPM_HEADER_TAG || header[1] != BOOT_HPM_HEADER_VERSION ||
        read_u16(header + 2) != BOOT_HPM_HEADER_BYTES || header[11] != 1u)
        return false;
    const uint32_t offset = boot_read_u32(header + 16);
    const uint32_t fw_size = boot_read_u32(header + 20);
    const uint32_t load_addr = boot_read_u32(header + 32);
    const uint32_t entry_point = boot_read_u32(header + 40);
    const uint32_t expected_entry = base + BOOT_HPM_APP_ENTRY_OFFSET;
    if (offset != BOOT_HPM_APP_ENTRY_OFFSET || !fw_size ||
        fw_size > image_bytes - BOOT_HPM_APP_ENTRY_OFFSET || load_addr != expected_entry ||
        entry_point != expected_entry)
        return false;
    *entry = (BootStartEntry){.core = core,
                              .base = base,
                              .region_bytes = region_bytes,
                              .entry = entry_point,
                              .image_bytes = image_bytes};
    return true;
}

bool boot_start_inspect(Bootloader *loader, BootStartEntry entries[BOOT_MAX_IMAGES]) {
    if (!loader || !entries || !loader->storage.read || !loader->ready || loader->receiving ||
        loader->result != BOOT_OK || loader->manifest.image_count != 1u ||
        loader->configuration.image_count != 1u)
        return false;
    const BootImage *image = &loader->manifest.images[0];
    const BootApplication *application = &loader->configuration.applications[0];
    uint8_t header[BOOT_HPM_HEADER_BYTES];
    BootStartEntry candidate = {0};
    if (image->core != application->core || image->address != application->region.address ||
        image->bytes > application->region.bytes ||
        !loader->storage.read(loader->storage.context, image->address, header, sizeof(header)) ||
        !boot_start_validate_entry(image->core,
                                   image->address,
                                   application->region.bytes,
                                   image->bytes,
                                   header,
                                   &candidate))
        return false;
    entries[0] = candidate;
    return true;
}

bool boot_start_inspect_direct(const BootConfiguration *configuration,
                               bool (*read_fn)(uint32_t, void *, size_t),
                               BootStartEntry entries[BOOT_MAX_IMAGES]) {
    if (!configuration || !read_fn || !entries || configuration->image_count != 1u)
        return false;
    const BootApplication *application = &configuration->applications[0];
    uint8_t header[BOOT_HPM_HEADER_BYTES];
    BootStartEntry candidate = {0};
    if (!read_fn(application->region.address, header, sizeof(header)) ||
        !boot_start_validate_entry(application->core,
                                   application->region.address,
                                   application->region.bytes,
                                   application->region.bytes,
                                   header,
                                   &candidate))
        return false;
    entries[0] = candidate;
    return true;
}
