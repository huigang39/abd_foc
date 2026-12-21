#include "boot_hash.h"
#include "boot_service.h"
#include <assert.h>
#include <string.h>

static BootRegion area(uint32_t offset) {
    return (BootRegion){
        .address = offset * 4096u, .bytes = 4096, .erase_bytes = 512, .program_bytes = 32};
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
    return 0;
}
