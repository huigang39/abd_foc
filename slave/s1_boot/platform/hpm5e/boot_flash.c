#include "boot_flash.h"
#include "boot_flash_io.h"

bool boot_flash_resolve(uint32_t flash_bytes, uint32_t address, size_t bytes, uint32_t *offset) {
    if (!offset || !bytes || !flash_bytes || flash_bytes % BOOT_FLASH_SECTOR_BYTES != 0u ||
        address < BOOT_FLASH_BASE)
        return false;
    const uint32_t rel = address - BOOT_FLASH_BASE;
    if (rel >= flash_bytes || bytes > flash_bytes - rel)
        return false;
    *offset = rel;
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
    for (unsigned i = 0; i < 2u; ++i)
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
           region.program_bytes == BOOT_FLASH_PAGE_BYTES &&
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
    return bytes == BOOT_FLASH_SECTOR_BYTES && address % BOOT_FLASH_SECTOR_BYTES == 0u &&
           allowed(flash, address, bytes, true) && quiesce(flash) && boot_flash_io_erase(address);
}

static bool program(void *context, uint32_t address, const void *data, size_t bytes) {
    BootFlash *flash = context;
    return data && bytes == BOOT_FLASH_PAGE_BYTES && address % BOOT_FLASH_PAGE_BYTES == 0u &&
           allowed(flash, address, bytes, true) && quiesce(flash) &&
           boot_flash_io_program(address, data);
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
                            void (*poll)(void *)) {
    if (!flash)
        return (BootStorage){0};
    *flash = (BootFlash){0};
    if (!boot_configuration_valid(configuration) || !quiet ||
        configuration->core != boot_flash_io_core() || !boot_flash_io_initialize() ||
        !valid_region(configuration->loader))
        return (BootStorage){0};
    for (unsigned i = 0; i < 2u; ++i)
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
                         .initialized = true};
    return (BootStorage){.context = flash,
                         .quiesce = quiesce,
                         .read = read_flash,
                         .erase = erase,
                         .program = program,
                         .service = service,
                         .read_corrupt = read_corrupt};
}
