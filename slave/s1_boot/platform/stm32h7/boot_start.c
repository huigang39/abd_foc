#include "boot_start.h"
#include "boot_flash.h"
#include <string.h>

static bool stack_valid(uint32_t core, uint32_t stack) {
    if (stack & 7u)
        return false;
    if (core == 1 && stack > 0x20000000u && stack <= 0x20020000u)
        return true;
    return (stack > 0x24000000u && stack <= 0x24080000u) ||
           (stack > 0x30000000u && stack <= 0x30048000u) ||
           (stack > 0x38000000u && stack <= 0x38010000u);
}

bool boot_start_plan(const BootConfiguration *configuration, BootStartPlan *plan) {
    BootFlashAddress location;
    if (!plan || !boot_configuration_valid(configuration) ||
        (configuration->core != 1 && configuration->core != 2) ||
        configuration->loader.bytes < 131072 || configuration->loader.address % 65536 ||
        configuration->loader.bytes % 65536 ||
        !boot_flash_resolve(
            2048, false, configuration->loader.address, configuration->loader.bytes, &location))
        return false;
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (configuration->applications[i].core != 1 && configuration->applications[i].core != 2)
            return false;
    *plan =
        (BootStartPlan){.coordinator = configuration->core,
                        .peer = configuration->core == 1 ? 2u : 1u,
                        .main = {configuration->loader.address, configuration->loader.bytes},
                        .parking = {configuration->loader.address, configuration->loader.bytes}};
    plan->main.bytes -= 65536;
    plan->parking.address += plan->main.bytes;
    plan->parking.bytes = 65536;
    return true;
}

bool boot_start_validate_entry(uint32_t core,
                               uint32_t vector,
                               uint32_t image_bytes,
                               const uint32_t words[2],
                               BootStartEntry *entry) {
    BootFlashAddress location;
    if (!entry || !words || (core != 1 && core != 2) || image_bytes < 8 || vector % 1024 ||
        !boot_flash_resolve(2048, false, vector, image_bytes, &location) ||
        !stack_valid(core, words[0]) || !(words[1] & 1u))
        return false;
    const uint32_t address = words[1] & ~1u;
    if (address < vector + 8u || address - vector >= image_bytes)
        return false;
    *entry = (BootStartEntry){core, vector, words[0], words[1], image_bytes};
    return true;
}

bool boot_start_inspect(Bootloader *loader, BootStartEntry entries[BOOT_MAX_IMAGES]) {
    if (!loader || !entries || !loader->storage.read || !loader->ready || loader->receiving ||
        loader->result != BOOT_OK || !loader->manifest.image_count ||
        loader->manifest.image_count > BOOT_MAX_IMAGES ||
        loader->manifest.image_count != loader->configuration.image_count)
        return false;
    BootStartEntry pending[BOOT_MAX_IMAGES] = {0};
    for (unsigned i = 0; i < loader->manifest.image_count; ++i) {
        const BootImage *image = &loader->manifest.images[i];
        const BootApplication *application = &loader->configuration.applications[i];
        uint32_t words[2];
        if (image->core != application->core || image->address != application->region.address ||
            image->bytes > application->region.bytes ||
            !loader->storage.read(loader->storage.context, image->address, words, sizeof(words)) ||
            !boot_start_validate_entry(
                image->core, image->address, image->bytes, words, &pending[i]))
            return false;
    }
    memcpy(entries, pending, sizeof(pending));
    return true;
}
