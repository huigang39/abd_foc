#include "boot_hash.h"
#include "boot_service.h"
#include "../../slave/s2_hardware/board/platform/hpm5e/boot_flash_io.h"
#include "../../slave/s1_boot/platform/hpm5e/boot_flash.h"
#include "../../slave/s1_boot/platform/hpm5e/boot_start.h"
#include <assert.h>
#include <string.h>

static uint8_t mock_flash[BOOT_FLASH_BYTES];

bool boot_flash_io_initialize(void) {
    return true;
}

unsigned boot_flash_io_core(void) {
    return BOOT_HPM_CORE;
}

bool boot_flash_io_contains(uint32_t address, size_t bytes) {
    if (!bytes || address < BOOT_FLASH_BASE)
        return false;
    const uint32_t offset = address - BOOT_FLASH_BASE;
    return offset < BOOT_FLASH_BYTES && bytes <= BOOT_FLASH_BYTES - offset;
}

bool boot_flash_io_read(uint32_t address, void *destination, size_t bytes) {
    if (!destination || !boot_flash_io_contains(address, bytes))
        return false;
    memcpy(destination, mock_flash + (address - BOOT_FLASH_BASE), bytes);
    return true;
}

bool boot_flash_io_read_corrupt(uint32_t address, size_t bytes) {
    (void)address;
    (void)bytes;
    return false;
}

bool boot_flash_io_erase(uint32_t address) {
    if (address % BOOT_FLASH_SECTOR_BYTES != 0u ||
        !boot_flash_io_contains(address, BOOT_FLASH_SECTOR_BYTES))
        return false;
    memset(mock_flash + (address - BOOT_FLASH_BASE), 0xff, BOOT_FLASH_SECTOR_BYTES);
    return true;
}

bool boot_flash_io_program(uint32_t address, const void *page) {
    if (!page || address % BOOT_FLASH_PAGE_BYTES != 0u ||
        !boot_flash_io_contains(address, BOOT_FLASH_PAGE_BYTES))
        return false;
    const uint8_t *src = page;
    uint8_t *dst = mock_flash + (address - BOOT_FLASH_BASE);
    for (unsigned i = 0; i < BOOT_FLASH_PAGE_BYTES; ++i)
        dst[i] &= src[i];
    return true;
}

#include "../../slave/s1_boot/platform/hpm5e/boot_flash.c"
#include "../../slave/s1_boot/platform/hpm5e/boot_start.c"

static bool mock_quiesce(void *context) {
    (void)context;
    return true;
}

static BootRegion area(uint32_t offset) {
    return (BootRegion){
        .address = offset * 4096u, .bytes = 4096, .erase_bytes = 512, .program_bytes = 32};
}

static BootRegion hpm_region(uint32_t sector, uint32_t count) {
    return (BootRegion){.address = BOOT_FLASH_BASE + sector * BOOT_FLASH_SECTOR_BYTES,
                        .bytes = count * BOOT_FLASH_SECTOR_BYTES,
                        .erase_bytes = BOOT_FLASH_SECTOR_BYTES,
                        .program_bytes = BOOT_FLASH_PAGE_BYTES};
}

static void build_hpm_image(uint8_t *buf, uint32_t base, uint32_t total_bytes, uint8_t fill) {
    memset(buf, 0, total_bytes);
    buf[0] = BOOT_HPM_HEADER_TAG;
    buf[1] = BOOT_HPM_HEADER_VERSION;
    buf[2] = (uint8_t)(BOOT_HPM_HEADER_BYTES & 0xffu);
    buf[3] = (uint8_t)(BOOT_HPM_HEADER_BYTES >> 8);
    buf[11] = 1u;
    boot_write_u32(buf + 16, BOOT_HPM_APP_ENTRY_OFFSET);
    boot_write_u32(buf + 20, total_bytes - BOOT_HPM_APP_ENTRY_OFFSET);
    boot_write_u32(buf + 32, base + BOOT_HPM_APP_ENTRY_OFFSET);
    boot_write_u32(buf + 40, base + BOOT_HPM_APP_ENTRY_OFFSET);
    memset(buf + BOOT_HPM_APP_ENTRY_OFFSET, fill, total_bytes - BOOT_HPM_APP_ENTRY_OFFSET);
}

static void test_hpm5e_bootloader(void) {
    memset(mock_flash, 0xff, sizeof(mock_flash));
    uint32_t rel = 0u;
    assert(boot_flash_resolve(BOOT_FLASH_BYTES, BOOT_FLASH_BASE, 4096u, &rel) && rel == 0u);
    assert(!boot_flash_resolve(BOOT_FLASH_BYTES, BOOT_FLASH_BASE - 4u, 4096u, &rel));
    assert(!boot_flash_resolve(BOOT_FLASH_BYTES, BOOT_FLASH_BASE + BOOT_FLASH_BYTES, 4u, &rel));

    const BootConfiguration cfg = {
        .target = {7},
        .layout = {9},
        .core = BOOT_HPM_CORE,
        .image_count = 1u,
        .loader = hpm_region(0u, 8u),
        .journal = {hpm_region(8u, 1u), hpm_region(9u, 1u)},
        .data = {hpm_region(10u, 1u), hpm_region(11u, 1u), hpm_region(12u, 1u)},
        .applications = {{.core = BOOT_HPM_CORE, .region = hpm_region(13u, 4u)}},
        .package = {hpm_region(17u, 4u), hpm_region(21u, 4u)},
    };
    assert(boot_configuration_valid(&cfg));

    BootFlash flash = {0};
    BootStorage storage = boot_flash_open(&flash, &cfg, NULL, mock_quiesce, NULL);
    assert(storage.read && storage.erase && storage.program);

    uint8_t page[BOOT_FLASH_PAGE_BYTES] = {0};
    assert(!storage.erase(storage.context, cfg.loader.address, BOOT_FLASH_SECTOR_BYTES));
    assert(!storage.program(storage.context, cfg.loader.address, page, sizeof(page)));
    assert(!storage.erase(storage.context, cfg.data[0].address, BOOT_FLASH_SECTOR_BYTES));
    assert(!storage.program(storage.context, cfg.data[0].address, page, sizeof(page)));

    uint8_t direct_img[1024];
    build_hpm_image(direct_img, cfg.applications[0].region.address, sizeof(direct_img), 0x5au);
    memcpy(mock_flash + (cfg.applications[0].region.address - BOOT_FLASH_BASE),
           direct_img,
           sizeof(direct_img));

    BootStartEntry entries[BOOT_MAX_IMAGES] = {0};
    assert(boot_start_inspect_direct(&cfg, boot_flash_io_read, entries));
    assert(entries[0].core == BOOT_HPM_CORE);
    assert(entries[0].base == cfg.applications[0].region.address);
    assert(entries[0].entry == cfg.applications[0].region.address + BOOT_HPM_APP_ENTRY_OFFSET);

    uint8_t bad_header[BOOT_HPM_HEADER_BYTES];
    memcpy(bad_header, direct_img, sizeof(bad_header));
    bad_header[0] = 0x00u;
    BootStartEntry bad_entry = {0};
    assert(!boot_start_validate_entry(BOOT_HPM_CORE,
                                      cfg.applications[0].region.address,
                                      cfg.applications[0].region.bytes,
                                      sizeof(direct_img),
                                      bad_header,
                                      &bad_entry));

    Bootloader loader = {0};
    assert(boot_initialize(&loader, &cfg, storage) == BOOT_RECOVERY);

    uint8_t ota_img[1024];
    build_hpm_image(ota_img, cfg.applications[0].region.address, sizeof(ota_img), 0xa5u);
    uint8_t pkg[BOOT_HEADER_BYTES + sizeof(ota_img)] = {0};
    memcpy(pkg, "ABDFOTA1", 8);
    boot_write_u32(pkg + 8, 1u);
    boot_write_u32(pkg + 12, BOOT_HEADER_BYTES);
    boot_write_u32(pkg + 16, sizeof(pkg));
    boot_write_u32(pkg + 20, 2u);
    boot_write_u32(pkg + 24, BOOT_VERSION);
    boot_write_u32(pkg + 28, 1u);
    memcpy(pkg + 32, cfg.target, 32);
    memcpy(pkg + 64, cfg.layout, 32);
    boot_write_u32(pkg + 160, BOOT_HPM_CORE);
    boot_write_u32(pkg + 164, cfg.applications[0].region.address);
    boot_write_u32(pkg + 168, sizeof(ota_img));
    boot_write_u32(pkg + 172, BOOT_HEADER_BYTES);
    boot_hash(ota_img, sizeof(ota_img), pkg + 176);
    boot_write_u32(pkg + 508, boot_crc32(pkg, 508));
    memcpy(pkg + BOOT_HEADER_BYTES, ota_img, sizeof(ota_img));

    assert(boot_receive_begin(&loader) == BOOT_OK);
    assert(boot_receive_data(&loader, 0u, pkg, sizeof(pkg)) == BOOT_OK);
    assert(boot_receive_finish(&loader) == BOOT_OK);

    assert(boot_initialize(&loader, &cfg, storage) == BOOT_OK);
    assert(boot_resume(&loader) == BOOT_OK);
    assert(boot_start_inspect(&loader, entries));
    assert(entries[0].entry == cfg.applications[0].region.address + BOOT_HPM_APP_ENTRY_OFFSET);

    BootManifest manifest = {0};
    assert(boot_prepare_start(&loader, &manifest) == BOOT_OK);
    assert(manifest.release == 2u);
    assert(loader.record.phase == BOOT_TRIAL && loader.record.attempts == 1u);

    BootTrialShared trial = {0};
    assert(boot_trial_prepare(&trial, &loader));
    assert(
        boot_trial_ready(&trial, &cfg, BOOT_HPM_CORE, cfg.applications[0].region.address, true) ==
        BOOT_TRIAL_RESET_REQUIRED);

    assert(boot_initialize(&loader, &cfg, storage) == BOOT_OK);
    assert(boot_trial_confirm(&loader, &trial) == BOOT_OK);
    assert(loader.record.phase == BOOT_CONFIRMED && loader.record.confirmed == 0u);
    assert(boot_resume(&loader) == BOOT_OK);
    assert(boot_start_inspect(&loader, entries));
}

int main(void) {
    BootConfiguration config = {.target = {4},
                                .layout = {2},
                                .core = 1,
                                .image_count = 1,
                                .loader = area(0),
                                .journal = {area(1), area(2)},
                                .package = {area(3), area(4)},
                                .applications = {{.core = 1, .region = area(5)}}};
    assert(boot_configuration_valid(&config));
    config.package[1] = config.applications[0].region;
    assert(!boot_configuration_valid(&config));
    config.package[1] = area(4);
    uint8_t header[BOOT_HEADER_BYTES] = {0};
    memcpy(header, "ABDFOTA1", 8);
    boot_write_u32(header + 8, 1);
    boot_write_u32(header + 12, BOOT_HEADER_BYTES);
    boot_write_u32(header + 16, 2 * BOOT_HEADER_BYTES);
    boot_write_u32(header + 20, 13);
    boot_write_u32(header + 24, BOOT_VERSION);
    boot_write_u32(header + 28, 1);
    memcpy(header + 32, config.target, 32);
    memcpy(header + 64, config.layout, 32);
    boot_write_u32(header + 160, 1);
    boot_write_u32(header + 164, config.applications[0].region.address);
    boot_write_u32(header + 168, 3);
    boot_write_u32(header + 172, BOOT_HEADER_BYTES);
    boot_hash("abc", 3, header + 176);
    assert(header[176] == 0xba && header[177] == 0x78 && header[207] == 0xad);
    assert(boot_crc32("123456789", 9) == 0xcbf43926u);
    boot_write_u32(header + 508, boot_crc32(header, 508));
    BootManifest manifest;
    assert(boot_manifest_read(&config, header, &manifest) == BOOT_OK);
    assert(manifest.release == 13 && manifest.images[0].bytes == 3);
    header[32] ^= 1u;
    assert(boot_manifest_read(&config, header, &manifest) == BOOT_INVALID_IMAGE);
    boot_write_u32(header + 508, boot_crc32(header, 508));
    assert(boot_manifest_read(&config, header, &manifest) == BOOT_WRONG_TARGET);
    test_hpm5e_bootloader();
    return 0;
}
