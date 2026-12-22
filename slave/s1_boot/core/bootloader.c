#include "bootloader.h"
#include "boot_hash.h"
#include <string.h>

uint32_t boot_read_u32(const uint8_t *data) {
    return (uint32_t)data[0] | (uint32_t)data[1] << 8 | (uint32_t)data[2] << 16 |
           (uint32_t)data[3] << 24;
}

void boot_write_u32(uint8_t *data, uint32_t value) {
    for (unsigned i = 0; i < 4; ++i)
        data[i] = (uint8_t)(value >> (8u * i));
}

uint32_t boot_crc32(const void *data, size_t bytes) {
    static const uint32_t table[16] = {
        0x00000000u,
        0x1db71064u,
        0x3b6e20c8u,
        0x26d930acu,
        0x76dc4190u,
        0x6b6b51f4u,
        0x4db26158u,
        0x5005713cu,
        0xedb88320u,
        0xf00f9344u,
        0xd6d6a3e8u,
        0xcb61b38cu,
        0x9b64c2b0u,
        0x86d3d2d4u,
        0xa00ae278u,
        0xbdbdf21cu,
    };
    const uint8_t *input = data;
    uint32_t crc = UINT32_MAX;
    while (bytes--) {
        crc ^= *input++;
        crc = (crc >> 4) ^ table[crc & 0x0fu];
        crc = (crc >> 4) ^ table[crc & 0x0fu];
    }
    return ~crc;
}

static bool zeros(const uint8_t *data, size_t size) {
    for (size_t i = 0; i < size; ++i)
        if (data[i])
            return false;
    return true;
}

static bool region_valid(BootRegion region) {
    return region.bytes && region.erase_bytes >= BOOT_HEADER_BYTES && region.program_bytes &&
           BOOT_HEADER_BYTES % region.program_bytes == 0 &&
           region.address % region.erase_bytes == 0 && region.bytes % region.erase_bytes == 0 &&
           region.erase_bytes % BOOT_HEADER_BYTES == 0 &&
           (uint64_t)region.address + region.bytes <= UINT64_C(0x100000000);
}

bool boot_configuration_valid(const BootConfiguration *configuration) {
    if (!configuration || !configuration->core || !configuration->image_count ||
        configuration->image_count > BOOT_MAX_IMAGES || zeros(configuration->target, 32) ||
        zeros(configuration->layout, 32))
        return false;
    const BootRegion *regions[5 + BOOT_MAX_IMAGES + BOOT_DATA_KINDS] = {&configuration->loader,
                                                                        &configuration->journal[0],
                                                                        &configuration->journal[1],
                                                                        &configuration->package[0],
                                                                        &configuration->package[1]};
    unsigned count = 5;
    for (unsigned i = 0; i < configuration->image_count; ++i) {
        const BootApplication *application = &configuration->applications[i];
        if (!application->core)
            return false;
        for (unsigned j = 0; j < i; ++j)
            if (configuration->applications[j].core == application->core)
                return false;
        regions[count++] = &application->region;
    }
    for (unsigned i = 0; i < BOOT_DATA_KINDS; ++i) {
        if (configuration->data[i].bytes)
            regions[count++] = &configuration->data[i];
        else if (configuration->data_versions[i])
            return false;
    }
    for (unsigned i = 0; i < count; ++i) {
        if (!region_valid(*regions[i]))
            return false;
        for (unsigned j = 0; j < i; ++j) {
            if ((uint64_t)regions[i]->address < (uint64_t)regions[j]->address + regions[j]->bytes &&
                (uint64_t)regions[j]->address < (uint64_t)regions[i]->address + regions[i]->bytes)
                return false;
        }
    }
    return true;
}

BootResult boot_manifest_read(const BootConfiguration *configuration,
                              const uint8_t header[BOOT_HEADER_BYTES],
                              BootManifest *manifest) {
    if (!configuration || !configuration->image_count ||
        configuration->image_count > BOOT_MAX_IMAGES || !header || !manifest ||
        memcmp(header, "ABDFOTA1", 8) || boot_read_u32(header + 8) != 1 ||
        boot_read_u32(header + 12) != BOOT_HEADER_BYTES || !boot_read_u32(header + 20) ||
        !boot_read_u32(header + 24) || boot_read_u32(header + 24) > BOOT_VERSION ||
        boot_read_u32(header + 28) != configuration->image_count || !zeros(header + 132, 28) ||
        !zeros(header + 160 + BOOT_MAX_IMAGES * 64, 220) ||
        boot_read_u32(header + 508) != boot_crc32(header, 508))
        return BOOT_INVALID_IMAGE;
    if (memcmp(header + 32, configuration->target, 32) ||
        memcmp(header + 64, configuration->layout, 32))
        return BOOT_WRONG_TARGET;
    for (unsigned i = 0; i < BOOT_DATA_KINDS; ++i) {
        const uint8_t *schema = header + 96 + i * 12;
        const uint32_t current = configuration->data_versions[i];
        if (boot_read_u32(schema) > current || boot_read_u32(schema + 4) < current ||
            boot_read_u32(schema + 8) != current)
            return BOOT_DATA_INCOMPATIBLE;
    }
    BootManifest candidate = {.bytes = boot_read_u32(header + 16),
                              .release = boot_read_u32(header + 20),
                              .image_count = configuration->image_count};
    uint64_t offset = BOOT_HEADER_BYTES;
    for (unsigned i = 0; i < BOOT_MAX_IMAGES; ++i) {
        const uint8_t *entry = header + 160 + i * 64;
        if (i >= candidate.image_count) {
            if (!zeros(entry, 64))
                return BOOT_INVALID_IMAGE;
            continue;
        }
        const BootApplication *application = &configuration->applications[i];
        BootImage *image = &candidate.images[i];
        *image = (BootImage){.core = boot_read_u32(entry),
                             .address = boot_read_u32(entry + 4),
                             .bytes = boot_read_u32(entry + 8),
                             .offset = boot_read_u32(entry + 12)};
        memcpy(image->digest, entry + 16, 32);
        if (image->core != application->core || image->address != application->region.address ||
            !image->bytes || image->bytes > application->region.bytes || image->offset != offset ||
            !zeros(entry + 48, 16))
            return BOOT_INVALID_IMAGE;
        offset += ((uint64_t)image->bytes + BOOT_HEADER_BYTES - 1) / BOOT_HEADER_BYTES *
                  BOOT_HEADER_BYTES;
    }
    if (offset != candidate.bytes || offset > configuration->package[0].bytes ||
        offset > configuration->package[1].bytes)
        return BOOT_INVALID_IMAGE;
    *manifest = candidate;
    return BOOT_OK;
}

static void service(Bootloader *loader) {
    if (loader->storage.service)
        loader->storage.service(loader->storage.context);
}

static bool read_bytes(Bootloader *loader, uint32_t address, void *data, size_t bytes) {
    service(loader);
    return loader->storage.read(loader->storage.context, address, data, bytes);
}

static bool erase_region(Bootloader *loader, BootRegion region) {
    if (!loader->storage.quiesce(loader->storage.context))
        return false;
    for (uint32_t offset = 0; offset < region.bytes; offset += region.erase_bytes) {
        service(loader);
        if (!loader->storage.erase(
                loader->storage.context, region.address + offset, region.erase_bytes))
            return false;
    }
    return true;
}

static bool
program_page(Bootloader *loader, BootRegion region, uint32_t offset, const uint8_t *data) {
    if (offset > region.bytes || BOOT_HEADER_BYTES > region.bytes - offset ||
        offset % BOOT_HEADER_BYTES)
        return false;
    for (unsigned i = 0; i < BOOT_HEADER_BYTES; i += region.program_bytes) {
        service(loader);
        if (!loader->storage.program(loader->storage.context,
                                     region.address + offset + i,
                                     data + i,
                                     region.program_bytes))
            return false;
    }
    uint8_t check[BOOT_HEADER_BYTES];
    return read_bytes(loader, region.address + offset, check, sizeof(check)) &&
           !memcmp(check, data, sizeof(check));
}

static BootResult fail(Bootloader *loader, BootResult result) {
    loader->receiving = false;
    loader->ready = false;
    loader->result = result;
    return result;
}

static bool record_decode(const uint8_t *data, BootRecord *record) {
    if (memcmp(data, "ABDBOOT1", 8) || boot_read_u32(data + 8) != 1 ||
        boot_read_u32(data + 508) != boot_crc32(data, 508) || !zeros(data + 12, 4) ||
        !zeros(data + 40, 24) || !zeros(data + 128, 380))
        return false;
    *record = (BootRecord){.generation = (uint64_t)boot_read_u32(data + 16) |
                                         (uint64_t)boot_read_u32(data + 20) << 32,
                           .confirmed = boot_read_u32(data + 24),
                           .pending = boot_read_u32(data + 28),
                           .phase = (BootPhase)boot_read_u32(data + 32),
                           .attempts = boot_read_u32(data + 36)};
    memcpy(record->confirmed_digest, data + 64, 32);
    memcpy(record->pending_digest, data + 96, 32);
    return record->generation && record->phase <= BOOT_ROLLBACK && record->attempts <= 1 &&
           (record->confirmed <= 1 || record->confirmed == BOOT_NO_SLOT) &&
           (record->pending <= 1 || record->pending == BOOT_NO_SLOT) &&
           (record->phase == BOOT_CONFIRMED
                ? record->confirmed <= 1 && record->pending == BOOT_NO_SLOT
                : record->pending <= 1 && record->pending != record->confirmed);
}

static BootResult save_record(Bootloader *loader, BootRecord record) {
    if (loader->result == BOOT_READ_ONLY || loader->record.generation == UINT64_MAX)
        return fail(loader, BOOT_READ_ONLY);
    record.generation = loader->record.generation + 1;
    uint8_t data[BOOT_HEADER_BYTES] = {0};
    memcpy(data, "ABDBOOT1", 8);
    boot_write_u32(data + 8, 1);
    boot_write_u32(data + 16, (uint32_t)record.generation);
    boot_write_u32(data + 20, (uint32_t)(record.generation >> 32));
    boot_write_u32(data + 24, record.confirmed);
    boot_write_u32(data + 28, record.pending);
    boot_write_u32(data + 32, record.phase);
    boot_write_u32(data + 36, record.attempts);
    memcpy(data + 64, record.confirmed_digest, 32);
    memcpy(data + 96, record.pending_digest, 32);
    const unsigned next = 1u - loader->journal_index;
    boot_write_u32(data + 508, boot_crc32(data, 508));
    const BootRegion region = loader->configuration.journal[next];
    if (!erase_region(loader, region) || !program_page(loader, region, 0, data))
        return fail(loader, BOOT_STORAGE_ERROR);
    loader->journal_index = next;
    loader->record = record;
    loader->result = BOOT_OK;
    return BOOT_OK;
}

BootResult
boot_initialize(Bootloader *loader, const BootConfiguration *configuration, BootStorage storage) {
    if (!loader)
        return BOOT_INVALID_LAYOUT;
    *loader = (Bootloader){.record = {.confirmed = BOOT_NO_SLOT, .pending = BOOT_NO_SLOT},
                           .receiving_slot = BOOT_NO_SLOT};
    if (!boot_configuration_valid(configuration) || !storage.quiesce || !storage.read ||
        !storage.erase || !storage.program)
        return fail(loader, BOOT_INVALID_LAYOUT);
    loader->configuration = *configuration;
    loader->storage = storage;
    bool unavailable = false;
    for (unsigned i = 0; i < 2; ++i) {
        uint8_t data[BOOT_HEADER_BYTES];
        BootRecord candidate;
        if (!read_bytes(loader, configuration->journal[i].address, data, sizeof(data))) {
            if (!storage.read_corrupt || !storage.read_corrupt(storage.context,
                                                               configuration->journal[i].address,
                                                               sizeof(data)))
                unavailable = true;
            continue;
        }
        if (!memcmp(data, "ABDBOOT1", 8) && boot_read_u32(data + 8) > 1 &&
            boot_read_u32(data + 508) == boot_crc32(data, 508))
            return fail(loader, BOOT_READ_ONLY);
        if (record_decode(data, &candidate) && candidate.generation >= loader->record.generation) {
            if (candidate.generation == loader->record.generation &&
                (candidate.confirmed != loader->record.confirmed ||
                 candidate.pending != loader->record.pending ||
                 candidate.phase != loader->record.phase ||
                 candidate.attempts != loader->record.attempts ||
                 memcmp(candidate.confirmed_digest, loader->record.confirmed_digest, 32) ||
                 memcmp(candidate.pending_digest, loader->record.pending_digest, 32)))
                return fail(loader, BOOT_STORAGE_ERROR);
            loader->record = candidate;
            loader->journal_index = i;
        }
    }
    if (unavailable)
        return fail(loader, BOOT_STORAGE_ERROR);
    loader->result = loader->record.generation ? BOOT_OK : BOOT_RECOVERY;
    return loader->result;
}

static bool
digest_at(Bootloader *loader, uint32_t address, uint32_t bytes, const uint8_t expected[32]) {
    BootHash hash;
    boot_hash_init(&hash);
    uint8_t data[BOOT_HEADER_BYTES];
    while (bytes) {
        uint32_t count = bytes > sizeof(data) ? sizeof(data) : bytes;
        if (!read_bytes(loader, address, data, count))
            return false;
        boot_hash_update(&hash, data, count);
        address += count;
        bytes -= count;
    }
    uint8_t digest[32];
    boot_hash_finish(&hash, digest);
    return !memcmp(digest, expected, sizeof(digest));
}

static bool package_valid(Bootloader *loader,
                          uint32_t slot,
                          const uint8_t expected[32],
                          BootManifest *manifest) {
    if (slot > 1)
        return false;
    const BootRegion region = loader->configuration.package[slot];
    uint8_t header[BOOT_HEADER_BYTES];
    if (!read_bytes(loader, region.address, header, sizeof(header)) ||
        boot_manifest_read(&loader->configuration, header, manifest) != BOOT_OK)
        return false;
    uint8_t digest[32];
    boot_hash(header, sizeof(header), digest);
    if (expected && memcmp(expected, digest, sizeof(digest)))
        return false;
    for (unsigned i = 0; i < manifest->image_count; ++i) {
        const BootImage *image = &manifest->images[i];
        if (!digest_at(loader, region.address + image->offset, image->bytes, image->digest))
            return false;
        const uint32_t padding =
            (BOOT_HEADER_BYTES - image->bytes % BOOT_HEADER_BYTES) % BOOT_HEADER_BYTES;
        if (padding) {
            if (!read_bytes(loader, region.address + image->offset + image->bytes, header, padding))
                return false;
            for (uint32_t j = 0; j < padding; ++j)
                if (header[j] != 255)
                    return false;
        }
    }
    return true;
}

static bool active_valid(Bootloader *loader, const BootManifest *manifest) {
    for (unsigned i = 0; i < manifest->image_count; ++i) {
        const BootImage *image = &manifest->images[i];
        if (!digest_at(loader, image->address, image->bytes, image->digest))
            return false;
    }
    return true;
}

BootResult boot_receive_begin(Bootloader *loader) {
    if (!loader || (loader->result != BOOT_OK && loader->result != BOOT_RECOVERY))
        return BOOT_INVALID_STATE;
    if (loader->receiving ||
        (loader->result != BOOT_RECOVERY &&
         (loader->record.phase == BOOT_INSTALLING || loader->record.phase == BOOT_ROLLBACK ||
          (loader->record.phase == BOOT_TRIAL && loader->record.attempts == 0))))
        return BOOT_INVALID_STATE;
    loader->receiving = true;
    loader->ready = false;
    loader->received = loader->persisted = loader->buffered = 0;
    loader->receiving_slot = loader->record.confirmed == 0 ? 1 : 0;
    loader->manifest = (BootManifest){0};
    return BOOT_OK;
}

BootResult boot_receive_data(Bootloader *loader, uint32_t offset, const void *data, size_t bytes) {
    if (!loader || !loader->receiving || !data || !bytes)
        return BOOT_INVALID_STATE;
    if (offset != loader->received || bytes > UINT32_MAX - offset)
        return fail(loader, BOOT_INVALID_SEQUENCE);
    if (loader->manifest.bytes && bytes > loader->manifest.bytes - offset)
        return fail(loader, BOOT_INVALID_IMAGE);
    const uint8_t *input = data;
    const BootRegion region = loader->configuration.package[loader->receiving_slot];
    while (bytes) {
        size_t count = BOOT_HEADER_BYTES - loader->buffered;
        if (count > bytes)
            count = bytes;
        memcpy(loader->page + loader->buffered, input, count);
        loader->buffered += (uint32_t)count;
        loader->received += (uint32_t)count;
        input += count;
        bytes -= count;
        if (loader->buffered != BOOT_HEADER_BYTES)
            continue;
        if (loader->persisted == 0) {
            const BootResult result =
                boot_manifest_read(&loader->configuration, loader->page, &loader->manifest);
            if (result != BOOT_OK)
                return fail(loader, result);
            if (bytes > loader->manifest.bytes - BOOT_HEADER_BYTES)
                return fail(loader, BOOT_INVALID_IMAGE);
            memcpy(loader->header, loader->page, BOOT_HEADER_BYTES);
            if (!erase_region(loader, region))
                return fail(loader, BOOT_STORAGE_ERROR);
        }
        if (!program_page(loader, region, loader->persisted, loader->page))
            return fail(loader, BOOT_STORAGE_ERROR);
        loader->persisted += BOOT_HEADER_BYTES;
        loader->buffered = 0;
    }
    return BOOT_OK;
}

BootResult boot_receive_finish(Bootloader *loader) {
    if (!loader || !loader->receiving)
        return BOOT_INVALID_STATE;
    loader->receiving = false;
    if (!loader->manifest.bytes || loader->received != loader->manifest.bytes || loader->buffered ||
        !package_valid(loader, loader->receiving_slot, NULL, &loader->manifest))
        return fail(loader, BOOT_INVALID_IMAGE);
    BootRecord record = loader->record;
    record.pending = loader->receiving_slot;
    record.phase = BOOT_INSTALLING;
    record.attempts = 0;
    boot_hash(loader->header, BOOT_HEADER_BYTES, record.pending_digest);
    return save_record(loader, record);
}

void boot_receive_abort(Bootloader *loader) {
    if (loader)
        loader->receiving = false;
}

static BootResult install(Bootloader *loader, uint32_t slot, const uint8_t digest[32]) {
    BootManifest manifest;
    if (!package_valid(loader, slot, digest, &manifest))
        return fail(loader, BOOT_RECOVERY);
    uint8_t page[BOOT_HEADER_BYTES];
    for (unsigned i = 0; i < manifest.image_count; ++i) {
        const BootImage *image = &manifest.images[i];
        const BootRegion region = loader->configuration.applications[i].region;
        if (!erase_region(loader, region))
            return fail(loader, BOOT_STORAGE_ERROR);
        for (uint32_t offset = 0; offset < image->bytes; offset += BOOT_HEADER_BYTES) {
            const uint32_t address =
                loader->configuration.package[slot].address + image->offset + offset;
            if (!read_bytes(loader, address, page, sizeof(page)) ||
                !program_page(loader, region, offset, page))
                return fail(loader, BOOT_STORAGE_ERROR);
        }
    }
    if (!active_valid(loader, &manifest))
        return fail(loader, BOOT_STORAGE_ERROR);
    loader->manifest = manifest;
    return BOOT_OK;
}

BootResult boot_resume(Bootloader *loader) {
    if (!loader || loader->receiving || loader->result != BOOT_OK)
        return BOOT_INVALID_STATE;
    loader->ready = false;
    BootRecord record = loader->record;
    if (!record.generation)
        return fail(loader, BOOT_RECOVERY);
    if (record.phase == BOOT_CONFIRMED) {
        if (!package_valid(loader, record.confirmed, record.confirmed_digest, &loader->manifest))
            return fail(loader, BOOT_RECOVERY);
        if (!active_valid(loader, &loader->manifest)) {
            if (install(loader, record.confirmed, record.confirmed_digest) != BOOT_OK)
                return loader->result;
        }
    } else if (record.phase == BOOT_INSTALLING) {
        if (install(loader, record.pending, record.pending_digest) != BOOT_OK) {
            if (record.confirmed != BOOT_NO_SLOT) {
                loader->result = BOOT_OK;
                if (install(loader, record.confirmed, record.confirmed_digest) == BOOT_OK) {
                    record.pending = BOOT_NO_SLOT;
                    record.phase = BOOT_CONFIRMED;
                    record.attempts = 0;
                    if (save_record(loader, record) == BOOT_OK) {
                        loader->ready = true;
                        return BOOT_OK;
                    }
                }
            }
            return loader->result;
        }
        record.phase = BOOT_TRIAL;
        record.attempts = 0;
        if (save_record(loader, record) != BOOT_OK)
            return loader->result;
    } else if (record.phase == BOOT_ROLLBACK || record.attempts) {
        if (record.confirmed == BOOT_NO_SLOT)
            return fail(loader, BOOT_RECOVERY);
        record.phase = BOOT_ROLLBACK;
        if (save_record(loader, record) != BOOT_OK ||
            install(loader, record.confirmed, record.confirmed_digest) != BOOT_OK)
            return loader->result;
        record.phase = BOOT_CONFIRMED;
        record.pending = BOOT_NO_SLOT;
        record.attempts = 0;
        memset(record.pending_digest, 0, 32);
        if (save_record(loader, record) != BOOT_OK)
            return loader->result;
    } else if (!package_valid(loader, record.pending, record.pending_digest, &loader->manifest) ||
               !active_valid(loader, &loader->manifest))
        return fail(loader, BOOT_RECOVERY);
    loader->ready = true;
    return BOOT_OK;
}

BootResult boot_prepare_start(Bootloader *loader, BootManifest *manifest) {
    if (!loader || !manifest || !loader->ready || loader->receiving || loader->result != BOOT_OK)
        return BOOT_INVALID_STATE;
    if (loader->record.phase == BOOT_TRIAL) {
        if (loader->record.attempts)
            return BOOT_INVALID_STATE;
        BootRecord record = loader->record;
        record.attempts = 1;
        if (save_record(loader, record) != BOOT_OK)
            return loader->result;
    }
    *manifest = loader->manifest;
    loader->ready = false;
    return BOOT_OK;
}

BootResult boot_reject_start(Bootloader *loader) {
    if (!loader || !loader->ready || loader->receiving || loader->result != BOOT_OK)
        return BOOT_INVALID_STATE;
    loader->ready = false;
    if (loader->record.phase == BOOT_CONFIRMED)
        return fail(loader, BOOT_RECOVERY);
    if (loader->record.phase != BOOT_TRIAL || loader->record.attempts)
        return fail(loader, BOOT_INVALID_STATE);
    BootRecord record = loader->record;
    record.attempts = 1;
    if (save_record(loader, record) != BOOT_OK)
        return loader->result;
    return boot_resume(loader);
}

BootResult boot_confirm(Bootloader *loader, uint32_t release) {
    if (!loader || loader->result != BOOT_OK || loader->receiving ||
        loader->record.phase != BOOT_TRIAL || loader->record.attempts != 1)
        return BOOT_INVALID_STATE;
    BootManifest manifest;
    if (!package_valid(loader, loader->record.pending, loader->record.pending_digest, &manifest) ||
        manifest.release != release || !active_valid(loader, &manifest))
        return fail(loader, BOOT_INVALID_IMAGE);
    BootRecord record = loader->record;
    record.confirmed = record.pending;
    record.pending = BOOT_NO_SLOT;
    record.phase = BOOT_CONFIRMED;
    record.attempts = 0;
    memcpy(record.confirmed_digest, record.pending_digest, 32);
    memset(record.pending_digest, 0, 32);
    return save_record(loader, record);
}
