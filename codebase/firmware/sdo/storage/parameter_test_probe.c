#include "parameter_test_probe.h"
#include "byte_order.h"
#include <string.h>

void parameter_test_storage_abi(ParameterStorageAbi *out) {
    if (!out)
        return;
    out->parameter_mailbox_bytes = (uint32_t)sizeof(ParameterMailbox);
    out->parameter_magic = PARAMETER_MAGIC;
    out->parameter_max_entries = PARAMETER_MAX;
    out->parameter_data_max_bytes = PARAMETER_DATA_MAX;
    out->parameter_record_header_bytes = PARAMETER_RECORD_HEADER;
    out->parameter_record_buckets = PARAMETER_RECORD_BUCKETS;
    out->parameter_max_slots = PARAMETER_MAX_SLOTS;
    out->parameter_sector_bytes = PARAMETER_SECTOR_BYTES;
    out->parameter_slot_bytes = PARAMETER_SLOT_BYTES;
    out->parameter_snapshot_bytes = (uint32_t)sizeof(ParameterSnapshot);
}

static bool ram_flash_read(void *ctx, uint32_t offset, void *out, size_t len) {
    ParameterRamFlash *flash = (ParameterRamFlash *)ctx;
    if (!flash || !flash->memory || !out || flash->fail_reads)
        return false;
    if (offset > flash->capacity_bytes || len > (size_t)(flash->capacity_bytes - offset))
        return false;
    memcpy(out, flash->memory + offset, len);
    flash->read_ops++;
    return true;
}

static bool ram_flash_program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    ParameterRamFlash *flash = (ParameterRamFlash *)ctx;
    if (!flash || !flash->memory || !word || flash->fail_programs)
        return false;
    if ((offset & 31u) != 0u || offset > flash->capacity_bytes ||
        32u > flash->capacity_bytes - offset)
        return false;
    for (unsigned i = 0u; i < 32u; ++i)
        flash->memory[offset + i] &= word[i];
    flash->program_ops++;
    return true;
}

static bool ram_flash_erase(void *ctx, unsigned sector) {
    ParameterRamFlash *flash = (ParameterRamFlash *)ctx;
    if (!flash || !flash->memory || flash->fail_erases || flash->sector_bytes == 0u)
        return false;
    const uint32_t offset = (uint32_t)sector * flash->sector_bytes;
    if (offset >= flash->capacity_bytes)
        return false;
    const uint32_t span = flash->capacity_bytes - offset < flash->sector_bytes
                              ? flash->capacity_bytes - offset
                              : flash->sector_bytes;
    memset(flash->memory + offset, 0xFF, span);
    flash->erase_ops++;
    return true;
}

static int ram_flash_poll(void *ctx) {
    (void)ctx;
    return 1;
}

void parameter_ram_flash_init(ParameterRamFlash *flash,
                              uint8_t *backing_buffer,
                              uint32_t capacity_bytes,
                              uint32_t sector_bytes,
                              uint32_t slot_bytes) {
    if (!flash)
        return;
    memset(flash, 0, sizeof(*flash));
    flash->memory = backing_buffer;
    flash->capacity_bytes = capacity_bytes;
    flash->sector_bytes = sector_bytes ? sector_bytes : capacity_bytes;
    flash->slot_bytes = slot_bytes ? slot_bytes : PARAMETER_SLOT_BYTES;
    if (backing_buffer && capacity_bytes > 0u)
        memset(backing_buffer, 0xFF, capacity_bytes);
}

ParameterStorage parameter_ram_flash_storage(ParameterRamFlash *flash) {
    ParameterStorage io = {0};
    if (!flash)
        return io;
    io.context = flash;
    io.capacity_bytes = flash->capacity_bytes;
    io.slot_bytes = flash->slot_bytes;
    io.read = ram_flash_read;
    io.program = ram_flash_program;
    io.erase = ram_flash_erase;
    io.poll = ram_flash_poll;
    return io;
}

bool parameter_test_storage_selftest(uint8_t *scratch_flash,
                                     uint32_t scratch_bytes,
                                     uint32_t slot_bytes,
                                     ParameterStorageSelfTestReport *report) {
    ParameterStorageSelfTestReport local = {0};
    local.checks_total = 3u;

    if (!scratch_flash || slot_bytes < 128u || scratch_bytes < slot_bytes * 2u) {
        local.failed_mask = 0x7u;
        if (report)
            *report = local;
        return false;
    }

    ParameterRamFlash flash;
    parameter_ram_flash_init(&flash, scratch_flash, scratch_bytes, scratch_bytes, slot_bytes);
    ParameterStorage io = parameter_ram_flash_storage(&flash);

    ParameterStore store;
    parameter_store_init(&store, io);
    uint8_t payload[128];
    uint32_t payload_size = 0u;
    const uint32_t test_val = 0x3FC00000u;
    const bool built = parameter_record_set(
        payload, &payload_size, 0x6001u, 0u, 1u, &test_val, sizeof(test_val), 1u);
    bool saved = built && parameter_store_begin(&store, payload, payload_size);
    for (unsigned step = 0u; saved && step < 4096u; ++step) {
        const int rc = parameter_store_poll(&store);
        if (rc > 0)
            break;
        if (rc < 0) {
            saved = false;
            break;
        }
    }
    if (saved && store.phase == 0u && !store.failed && flash.program_ops > 0u) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 0;
    }

    ParameterStore reloaded;
    parameter_store_init(&reloaded, io);
    const uint8_t *rec = parameter_record(reloaded.data, reloaded.length, 0x6001u, 0u);
    if (reloaded.available && reloaded.length == payload_size && rec != NULL &&
        byte_order_read_u32_le(rec + PARAMETER_RECORD_HEADER) == test_val) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 1;
    }

    const uint32_t target_off =
        (reloaded.latest_slot >= 0 ? (uint32_t)reloaded.latest_slot : 0u) * slot_bytes + 36u;
    if (target_off < scratch_bytes) {
        scratch_flash[target_off] ^= 0x55u;
        ParameterStore corrupted;
        parameter_store_init(&corrupted, io);
        if (corrupted.latest_slot < 0 || corrupted.length == 0u) {
            local.checks_passed++;
        } else {
            local.failed_mask |= 1u << 2;
        }
    } else {
        local.failed_mask |= 1u << 2;
    }

    local.passed = (local.checks_passed == local.checks_total);
    if (report)
        *report = local;
    return local.passed;
}
