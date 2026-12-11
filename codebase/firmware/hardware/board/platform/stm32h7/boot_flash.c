#include "boot_flash.h"
#include "boot_flash_io.h"

bool boot_flash_resolve(uint16_t flash_kib,
                        bool swapped,
                        uint32_t address,
                        size_t bytes,
                        BootFlashAddress *location) {
    if (!location || !bytes || (flash_kib != 1024 && flash_kib != 2048) ||
        address < 0x08000000u || address >= 0x08200000u)
        return false;
    const uint32_t base = address < 0x08100000u ? 0x08000000u : 0x08100000u;
    const uint32_t capacity = (uint32_t)flash_kib * 512u;
    const uint32_t offset = address - base;
    if (offset >= capacity || bytes > capacity - offset)
        return false;
    *location = (BootFlashAddress){.register_bank = base == 0x08100000u ? 2u : 1u,
                                  .physical_bank = ((base == 0x08100000u) != swapped) ? 2u : 1u,
                                  .sector = offset / BOOT_FLASH_SECTOR_BYTES};
    return true;
}

static bool contains(BootRegion region, uint32_t address, size_t bytes) {
    return bytes && address >= region.address && address - region.address < region.bytes &&
           bytes <= region.bytes - (address - region.address);
}

static bool allowed(const BootFlash *flash, uint32_t address, size_t bytes, bool writing) {
    if (!flash || !flash->initialized)
        return false;
    const BootConfiguration *configuration = &flash->configuration;
    for (unsigned i = 0; i < 2; ++i)
        if (contains(configuration->journal[i], address, bytes) ||
            contains(configuration->package[i], address, bytes))
            return true;
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (contains(configuration->applications[i].region, address, bytes))
            return true;
    if (!writing) {
        if (contains(configuration->loader, address, bytes))
            return true;
        for (unsigned i = 0; i < BOOT_DATA_KINDS; ++i)
            if (contains(configuration->data[i], address, bytes))
                return true;
    }
    return false;
}

static bool valid_region(BootRegion region) {
    return region.erase_bytes == BOOT_FLASH_SECTOR_BYTES &&
           region.program_bytes == BOOT_FLASH_WORD_BYTES &&
           boot_flash_io_contains(region.address, region.bytes);
}

static bool quiesce(void *context) {
    BootFlash *flash = context;
    return flash && flash->initialized && flash->quiesce(flash->context);
}

static bool read_flash(void *context, uint32_t address, void *data, size_t bytes) {
    return data && allowed(context, address, bytes, false) &&
           boot_flash_io_read(address, data, bytes);
}

static bool read_corrupt(void *context, uint32_t address, size_t bytes) {
    return allowed(context, address, bytes, false) && boot_flash_io_read_corrupt(address, bytes);
}

static bool erase(void *context, uint32_t address, uint32_t bytes) {
    BootFlash *flash = context;
    return bytes == BOOT_FLASH_SECTOR_BYTES && address % BOOT_FLASH_SECTOR_BYTES == 0 &&
           allowed(flash, address, bytes, true) && quiesce(flash) &&
           boot_flash_io_erase(address, flash->supply_mv);
}

static bool program(void *context, uint32_t address, const void *data, size_t bytes) {
    BootFlash *flash = context;
    return data && bytes == BOOT_FLASH_WORD_BYTES && address % BOOT_FLASH_WORD_BYTES == 0 &&
           allowed(flash, address, bytes, true) && quiesce(flash) &&
           boot_flash_io_program(address, data, flash->supply_mv);
}

static void service(void *context) {
    BootFlash *flash = context;
    if (flash && flash->initialized && flash->service)
        flash->service(flash->context);
}

BootStorage boot_flash_open(BootFlash *flash,
                            const BootConfiguration *configuration,
                            void *context,
                            bool (*quiet)(void *),
                            void (*poll)(void *),
                            uint32_t supply_mv) {
    if (!flash)
        return (BootStorage){0};
    *flash = (BootFlash){0};
    if (!boot_configuration_valid(configuration) || !quiet || supply_mv < 1800 ||
        supply_mv > 3600 || configuration->core != boot_flash_io_core() ||
        !boot_flash_io_initialize() || !valid_region(configuration->loader))
        return (BootStorage){0};
    for (unsigned i = 0; i < 2; ++i)
        if (!valid_region(configuration->journal[i]) || !valid_region(configuration->package[i]))
            return (BootStorage){0};
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (!valid_region(configuration->applications[i].region))
            return (BootStorage){0};
    for (unsigned i = 0; i < BOOT_DATA_KINDS; ++i)
        if (configuration->data[i].bytes && !valid_region(configuration->data[i]))
            return (BootStorage){0};
    *flash = (BootFlash){.configuration = *configuration,
                        .context = context,
                        .quiesce = quiet,
                        .service = poll,
                        .supply_mv = supply_mv,
                        .initialized = true};
    return (BootStorage){.context = flash,
                         .quiesce = quiesce,
                         .read = read_flash,
                         .erase = erase,
                         .program = program,
                         .service = service,
                         .read_corrupt = read_corrupt};
}
