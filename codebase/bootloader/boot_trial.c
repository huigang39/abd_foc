#include "boot_trial.h"
#include <string.h>

static bool shared_valid(const BootTrialShared *shared) {
    return shared && (uintptr_t)shared % _Alignof(BootTrialShared) == 0;
}

void boot_trial_clear(BootTrialShared *shared) {
    if (shared_valid(shared)) {
        atomic_store_explicit(&shared->tag, 0, memory_order_release);
        for (unsigned i = 0; i < BOOT_MAX_IMAGES; ++i)
            atomic_store_explicit(&shared->ready[i], 0, memory_order_release);
    }
}

static uint64_t generation(const uint8_t *ticket) {
    return boot_read_u32(ticket + 4) | (uint64_t)boot_read_u32(ticket + 8) << 32;
}

static bool ticket_valid(const BootTrialShared *shared, const BootConfiguration *configuration) {
    if (!shared_valid(shared) || !boot_configuration_valid(configuration) ||
        atomic_load_explicit(&shared->tag, memory_order_acquire) != BOOT_TRIAL_TAG)
        return false;
    const uint8_t *ticket = shared->ticket;
    if (boot_read_u32(ticket) != 1 || !generation(ticket) || !boot_read_u32(ticket + 12) ||
        boot_read_u32(ticket + 16) != configuration->image_count ||
        memcmp(ticket + 20, configuration->target, 32) ||
        memcmp(ticket + 52, configuration->layout, 32) ||
        boot_read_u32(ticket + 216) != boot_crc32(ticket, 216))
        return false;
    for (unsigned i = 0; i < configuration->image_count; ++i) {
        const BootApplication *application = &configuration->applications[i];
        const uint8_t *image = ticket + 116 + i * 44;
        if (boot_read_u32(image) != application->core ||
            boot_read_u32(image + 4) != application->region.address || !boot_read_u32(image + 8) ||
            boot_read_u32(image + 8) > application->region.bytes)
            return false;
    }
    for (unsigned i = 116 + configuration->image_count * 44; i < 216; ++i)
        if (ticket[i])
            return false;
    return true;
}

static uint32_t response_token(const BootTrialShared *shared) {
    return (boot_read_u32(shared->ticket + 216) & 0x7fffffffu) + 1u;
}

bool boot_trial_prepare(BootTrialShared *shared, const Bootloader *loader) {
    if (!shared_valid(shared) || !loader || loader->receiving || loader->ready ||
        loader->result != BOOT_OK || !boot_configuration_valid(&loader->configuration))
        return false;
    if (loader->record.phase == BOOT_CONFIRMED) {
        boot_trial_clear(shared);
        return true;
    }
    if (loader->record.phase != BOOT_TRIAL || loader->record.attempts != 1 ||
        !loader->record.generation || !loader->manifest.release ||
        loader->manifest.image_count != loader->configuration.image_count)
        return false;
    uint8_t ticket[BOOT_TRIAL_TICKET_BYTES] = {0};
    boot_write_u32(ticket, 1);
    boot_write_u32(ticket + 4, (uint32_t)loader->record.generation);
    boot_write_u32(ticket + 8, (uint32_t)(loader->record.generation >> 32));
    boot_write_u32(ticket + 12, loader->manifest.release);
    boot_write_u32(ticket + 16, loader->manifest.image_count);
    memcpy(ticket + 20, loader->configuration.target, 32);
    memcpy(ticket + 52, loader->configuration.layout, 32);
    memcpy(ticket + 84, loader->record.pending_digest, 32);
    for (unsigned i = 0; i < loader->manifest.image_count; ++i) {
        const BootImage *image = &loader->manifest.images[i];
        const BootApplication *application = &loader->configuration.applications[i];
        if (image->core != application->core || image->address != application->region.address ||
            !image->bytes || image->bytes > application->region.bytes)
            return false;
        uint8_t *entry = ticket + 116 + i * 44;
        boot_write_u32(entry, image->core);
        boot_write_u32(entry + 4, image->address);
        boot_write_u32(entry + 8, image->bytes);
        memcpy(entry + 12, image->digest, 32);
    }
    boot_write_u32(ticket + 216, boot_crc32(ticket, 216));
    boot_trial_clear(shared);
    memcpy(shared->ticket, ticket, sizeof(ticket));
    atomic_store_explicit(&shared->tag, BOOT_TRIAL_TAG, memory_order_release);
    return true;
}

BootTrialState boot_trial_ready(BootTrialShared *shared,
                                const BootConfiguration *configuration,
                                uint32_t core,
                                uint32_t image_address,
                                bool healthy) {
    if (!shared_valid(shared))
        return BOOT_TRIAL_REJECTED;
    if (atomic_load_explicit(&shared->tag, memory_order_acquire) == 0)
        return BOOT_TRIAL_NONE;
    if (!ticket_valid(shared, configuration))
        return BOOT_TRIAL_REJECTED;
    unsigned index = configuration->image_count;
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (configuration->applications[i].core == core &&
            configuration->applications[i].region.address == image_address)
            index = i;
    if (index == configuration->image_count)
        return BOOT_TRIAL_REJECTED;
    if (!healthy) {
        atomic_store_explicit(&shared->ready[index], UINT32_MAX, memory_order_release);
        return BOOT_TRIAL_REJECTED;
    }
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (atomic_load_explicit(&shared->ready[i], memory_order_acquire) == UINT32_MAX)
            return BOOT_TRIAL_REJECTED;
    const uint32_t token = response_token(shared);
    atomic_store_explicit(&shared->ready[index], token, memory_order_release);
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (atomic_load_explicit(&shared->ready[i], memory_order_acquire) != token)
            return BOOT_TRIAL_WAITING;
    return BOOT_TRIAL_RESET_REQUIRED;
}

BootResult boot_trial_confirm(Bootloader *loader, BootTrialShared *shared) {
    if (!loader || loader->result != BOOT_OK || loader->receiving || loader->ready ||
        loader->record.phase != BOOT_TRIAL || loader->record.attempts != 1 ||
        !ticket_valid(shared, &loader->configuration) ||
        generation(shared->ticket) != loader->record.generation ||
        memcmp(shared->ticket + 84, loader->record.pending_digest, 32))
        return BOOT_INVALID_STATE;
    const uint32_t token = response_token(shared);
    for (unsigned i = 0; i < loader->configuration.image_count; ++i)
        if (atomic_load_explicit(&shared->ready[i], memory_order_acquire) != token)
            return BOOT_INVALID_STATE;
    const BootResult result = boot_confirm(loader, boot_read_u32(shared->ticket + 12));
    if (result == BOOT_OK)
        boot_trial_clear(shared);
    return result;
}
