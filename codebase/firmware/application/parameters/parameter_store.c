#include "parameter_store.h"
#include <string.h>

#define SNAPSHOT_MAGIC 0x31564e50u
#define COMMIT_MAGIC 0x54494d43u

static uint32_t store_slot_bytes(const ParameterStore *store) {
    return store && store->slot_bytes ? store->slot_bytes : PARAMETER_SLOT_BYTES;
}

static uint32_t store_slot_count(const ParameterStore *store) {
    return store && store->slot_count ? store->slot_count : PARAMETER_MAX_SLOTS;
}

static uint32_t store_commit_offset(const ParameterStore *store) {
    return store_slot_bytes(store) - 32u;
}

static uint32_t store_data_max(const ParameterStore *store) {
    const uint32_t slot_bytes = store_slot_bytes(store);
    const uint32_t limit = slot_bytes > 64u ? slot_bytes - 64u : 0u;
    return limit < PARAMETER_DATA_MAX ? limit : PARAMETER_DATA_MAX;
}

uint32_t parameter_read_u32(const uint8_t *buffer) {
    return (uint32_t)buffer[0] | (uint32_t)buffer[1] << 8 | (uint32_t)buffer[2] << 16 |
           (uint32_t)buffer[3] << 24;
}

void parameter_write_u32(uint8_t *buffer, uint32_t v) {
    for (unsigned i = 0; i < 4; ++i)
        buffer[i] = (uint8_t)(v >> (8u * i));
}

uint64_t parameter_read_u64(const uint8_t *buffer) {
    return parameter_read_u32(buffer) | (uint64_t)parameter_read_u32(buffer + 4) << 32;
}

void parameter_write_u64(uint8_t *buffer, uint64_t v) {
    parameter_write_u32(buffer, (uint32_t)v);
    parameter_write_u32(buffer + 4, (uint32_t)(v >> 32));
}

uint32_t parameter_crc(const void *data, size_t size) {
    const uint8_t *buffer = data;
    uint32_t crc = UINT32_MAX;
    while (size--) {
        crc ^= *buffer++;
        for (unsigned i = 0; i < 8; ++i)
            crc = (crc >> 1) ^ (0xedb88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}

static uint32_t record_bytes(const uint8_t *buffer) {
    return PARAMETER_RECORD_HEADER + parameter_read_u32(buffer + 12);
}

bool parameter_records_valid(const uint8_t *data, uint32_t size) {
    if (size > PARAMETER_DATA_MAX)
        return false;
    for (uint32_t pos = 0; pos < size;) {
        if (size - pos < PARAMETER_RECORD_HEADER ||
            parameter_read_u32(data + pos + 12) > size - pos - PARAMETER_RECORD_HEADER)
            return false;
        for (uint32_t prior = 0; prior < pos; prior += record_bytes(data + prior))
            if (!memcmp(data + prior, data + pos, 8))
                return false;
        pos += record_bytes(data + pos);
    }
    return true;
}

const uint8_t *
parameter_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance) {
    for (uint32_t pos = 0; pos < size; pos += record_bytes(data + pos))
        if (parameter_read_u32(data + pos) == id && parameter_read_u32(data + pos + 4) == instance)
            return data + pos;
    return NULL;
}

bool parameter_record_set(uint8_t *data,
                          uint32_t *size,
                          uint32_t id,
                          uint32_t instance,
                          uint16_t type,
                          const void *value,
                          uint32_t bytes,
                          uint64_t generation) {
    if (!parameter_records_valid(data, *size) ||
        bytes > PARAMETER_DATA_MAX - PARAMETER_RECORD_HEADER)
        return false;
    const uint8_t *old = parameter_record(data, *size, id, instance);
    const uint32_t pos = old ? (uint32_t)(old - data) : *size;
    const uint32_t old_size = old ? record_bytes(old) : 0,
                   new_size = PARAMETER_RECORD_HEADER + bytes;
    if (*size - old_size + new_size > PARAMETER_DATA_MAX)
        return false;
    memmove(data + pos + new_size, data + pos + old_size, *size - pos - old_size);
    memset(data + pos, 0, PARAMETER_RECORD_HEADER);
    parameter_write_u32(data + pos, id);
    parameter_write_u32(data + pos + 4, instance);
    parameter_write_u32(data + pos + 8, type);
    parameter_write_u32(data + pos + 12, bytes);
    parameter_write_u64(data + pos + 16, generation);
    memcpy(data + pos + PARAMETER_RECORD_HEADER, value, bytes);
    *size = *size - old_size + new_size;
    return true;
}

static bool erased(const uint8_t *buffer, unsigned n) {
    for (unsigned i = 0; i < n; ++i)
        if (buffer[i] != 255)
            return false;
    return true;
}

static uint32_t snapshot_written_bytes(const uint8_t *data, uint32_t size) {
    uint32_t bytes = 64;
    for (uint32_t off = 0; off < size; off += 32) {
        const uint32_t count = size - off < 32 ? size - off : 32;
        if (!erased(data + off, count))
            bytes += 32;
    }
    return bytes;
}

bool parameter_store_snapshot(const ParameterStore *store, unsigned slot, uint64_t *sequence,
                              uint8_t *data, uint32_t *length, uint32_t *written) {
    if (!store || !store->available || store->phase || slot >= store_slot_count(store) ||
        !sequence || !data || !length || !written)
        return false;
    const uint32_t slot_bytes = store_slot_bytes(store);
    const uint32_t commit_offset = store_commit_offset(store);
    const uint32_t data_max = store_data_max(store);
    const uint32_t base = slot * slot_bytes;
    uint8_t header[32], commit[32];
    *sequence = 0;
    *length = 0;
    *written = 0;
    if (!(store->occupied & (1u << slot))) return true;
    *written = UINT32_MAX;
    if (!store->io.read(store->io.context, base, header, 32) ||
        !store->io.read(store->io.context, base + commit_offset, commit, 32) ||
        parameter_read_u32(header) != SNAPSHOT_MAGIC || parameter_read_u32(commit) != COMMIT_MAGIC ||
        parameter_read_u32(header + 4) != 1 || parameter_read_u32(commit + 4) != 1 ||
        parameter_crc(header, 28) != parameter_read_u32(header + 28) ||
        parameter_crc(commit, 28) != parameter_read_u32(commit + 28))
        return false;
    const uint32_t size = parameter_read_u32(header + 16);
    const uint64_t generation = parameter_read_u64(header + 8);
    if (size > data_max || !generation || generation == UINT64_MAX ||
        parameter_read_u64(commit + 8) != generation ||
        parameter_read_u32(commit + 16) != parameter_read_u32(header + 20) ||
        !store->io.read(store->io.context, base + 32, data, size) ||
        parameter_crc(data, size) != parameter_read_u32(header + 20) ||
        !parameter_records_valid(data, size))
        return false;
    *length = size;
    *written = snapshot_written_bytes(data, size);
    *sequence = generation;
    return true;
}

const ParameterSnapshot *parameter_store_snapshot_info(const ParameterStore *store, unsigned slot) {
    if (!store || !store->available || store->failed || store->phase ||
        slot >= store_slot_count(store))
        return NULL;
    return &store->snapshots[slot];
}

bool parameter_store_snapshot_read(const ParameterStore *store, unsigned slot, uint64_t sequence,
                                    uint32_t offset, void *data, uint32_t length) {
    const ParameterSnapshot *snapshot = parameter_store_snapshot_info(store, slot);
    if (!snapshot || !snapshot->valid || !sequence || snapshot->sequence != sequence ||
        offset > snapshot->length || length > snapshot->length - offset || (length && !data))
        return false;
    return !length || store->io.read(store->io.context,
                                     slot * store_slot_bytes(store) + 32u + offset,
                                     data, length);
}

void parameter_store_init(ParameterStore *store, ParameterStorage io) {
    memset(store, 0, sizeof(*store));
    store->io = io;
    store->access_context = io.context;
    store->latest_slot = -1;
    store->tag = store->context = store->flags = UINT32_MAX;
    const uint32_t raw_capacity = io.capacity_bytes ? io.capacity_bytes : PARAMETER_SECTOR_BYTES;
    const uint32_t slot_bytes = io.slot_bytes ? io.slot_bytes
                                              : (raw_capacity >= PARAMETER_SLOT_BYTES
                                                     ? PARAMETER_SLOT_BYTES
                                                     : raw_capacity);
    const bool geometry_valid = slot_bytes >= 256u && (slot_bytes % 32u) == 0u &&
                                raw_capacity >= slot_bytes && (raw_capacity % slot_bytes) == 0u;
    uint32_t slot_count = geometry_valid ? (raw_capacity / slot_bytes) : 0u;
    if (slot_count > PARAMETER_MAX_SLOTS)
        slot_count = PARAMETER_MAX_SLOTS;
    store->slot_bytes = slot_bytes;
    store->slot_count = slot_count;
    store->capacity_bytes = geometry_valid ? (slot_count * slot_bytes) : 0u;
    store->available = geometry_valid && slot_count > 0u &&
                       io.read && io.program && io.erase && io.poll;
    store->usage_valid = store->available;
    store->backup_available = io.backup_region != NULL;
    if (store->backup_available)
        for (unsigned i = 0; i < 3; ++i)
            if (!io.backup_region(io.context, i, &store->backup.regions[i]))
                store->backup_available = false;
    if (!store->available)
        return;

    const uint32_t commit_offset = store_commit_offset(store);
    const uint32_t data_max = store_data_max(store);
    for (unsigned slot = 0; slot < store->slot_count; ++slot) {
        ParameterSnapshot *snapshot = &store->snapshots[slot];
        snapshot->valid = true;
        uint8_t word[32], header[32], commit[32];
        const uint32_t base = slot * store->slot_bytes;
        bool blank = true;
        for (uint32_t off = 0; off < store->slot_bytes; off += 32) {
            if (!io.read(io.context, base + off, word, sizeof(word))) {
                store->usage_valid = false;
                snapshot->problem = PARAMETER_SNAPSHOT_READ_ERROR;
                blank = false;
            } else if (!erased(word, sizeof(word))) {
                store->written_bytes += sizeof(word);
                snapshot->written_bytes += sizeof(word);
                blank = false;
            }
        }
        if (blank)
            continue;
        snapshot->valid = false;
        store->occupied |= 1u << slot;
        if (snapshot->problem || !io.read(io.context, base + commit_offset, commit, 32) ||
            !io.read(io.context, base, header, 32)) {
            snapshot->problem = PARAMETER_SNAPSHOT_READ_ERROR;
            snapshot->written_bytes = UINT32_MAX;
            store->usage_valid = false;
            continue;
        }
        if (parameter_read_u32(header) != SNAPSHOT_MAGIC) {
            snapshot->problem = PARAMETER_SNAPSHOT_UNKNOWN_FORMAT;
            continue;
        }
        if (parameter_crc(header, 28) != parameter_read_u32(header + 28)) {
            snapshot->problem = PARAMETER_SNAPSHOT_HEADER_CHECKSUM;
            continue;
        }
        if (parameter_read_u32(header + 4) != 1) {
            snapshot->problem = PARAMETER_SNAPSHOT_VERSION;
            store->readonly = true;
            continue;
        }
        if (parameter_read_u32(commit) != COMMIT_MAGIC) {
            snapshot->problem = PARAMETER_SNAPSHOT_INCOMPLETE;
            continue;
        }
        if (parameter_crc(commit, 28) != parameter_read_u32(commit + 28)) {
            snapshot->problem = PARAMETER_SNAPSHOT_HEADER_CHECKSUM;
            continue;
        }
        if (parameter_read_u32(commit + 4) != 1) {
            snapshot->problem = PARAMETER_SNAPSHOT_VERSION;
            store->readonly = true;
            continue;
        }
        const uint32_t size = parameter_read_u32(header + 16);
        const uint64_t generation = parameter_read_u64(header + 8);
        if (size > data_max || !generation || generation == UINT64_MAX ||
            parameter_read_u64(commit + 8) != generation ||
            parameter_read_u32(commit + 16) != parameter_read_u32(header + 20)) {
            snapshot->problem = PARAMETER_SNAPSHOT_RECORD_INVALID;
            continue;
        }
        if (!io.read(io.context, base + 32, store->pending, size)) {
            snapshot->problem = PARAMETER_SNAPSHOT_READ_ERROR;
            continue;
        }
        if (parameter_crc(store->pending, size) != parameter_read_u32(header + 20)) {
            snapshot->problem = PARAMETER_SNAPSHOT_DATA_CHECKSUM;
            continue;
        }
        if (!parameter_records_valid(store->pending, size)) {
            snapshot->problem = PARAMETER_SNAPSHOT_RECORD_INVALID;
            continue;
        }
        *snapshot = (ParameterSnapshot){
            .sequence = generation,
            .length = size,
            .checksum = parameter_read_u32(header + 20),
            .written_bytes = snapshot_written_bytes(store->pending, size),
            .valid = true,
        };
        store->valid_bytes += snapshot->written_bytes;
        if (generation > store->generation) {
            memcpy(store->data, store->pending, size);
            store->length = size;
            store->generation = generation;
            store->latest_slot = (int32_t)slot;
            store->tag = parameter_read_u32(commit + 24);
            store->context = parameter_read_u32(header + 24);
            store->flags = parameter_read_u32(commit + 20);
        }
    }
}

bool parameter_store_usage(const ParameterStore *store, ParameterFlashUsage *usage) {
    if (!store || !usage || !store->available || !store->usage_valid || store->failed ||
        store->phase)
        return false;
    const uint32_t slot_bytes = store_slot_bytes(store);
    uint32_t occupied_bytes = 0;
    for (uint32_t slots = store->occupied; slots; slots &= slots - 1)
        occupied_bytes += slot_bytes;
    *usage = (ParameterFlashUsage){
        .written_bytes = store->written_bytes,
        .capacity_bytes = store->capacity_bytes ? store->capacity_bytes : PARAMETER_SECTOR_BYTES,
        .occupied_bytes = occupied_bytes,
    };
    return true;
}

bool parameter_store_backup_usage(const ParameterStore *store, BackupFlashUsage *usage) {
    if (!store || !usage || !store->backup_available)
        return false;
    *usage = store->backup;
    ParameterFlashUsage parameters;
    if (parameter_store_usage(store, &parameters)) {
        usage->regions[0].written_bytes = parameters.written_bytes;
        usage->parameter_valid_bytes = store->valid_bytes;
    } else {
        usage->regions[0].written_bytes = UINT32_MAX;
        usage->parameter_valid_bytes = UINT32_MAX;
    }
    return true;
}

bool parameter_store_begin(ParameterStore *store, const uint8_t *data, uint32_t size) {
    return parameter_store_begin_tagged(store, data, size, store->tag, store->context, store->flags);
}

bool parameter_store_begin_tagged(ParameterStore *store, const uint8_t *data, uint32_t size,
                                  uint32_t tag, uint32_t context, uint32_t flags) {
    if (!store->available || store->readonly || store->failed || store->phase ||
        store->generation == UINT64_MAX - 1 || size > store_data_max(store) ||
        !parameter_records_valid(data, size))
        return false;
    store->failed = false;
    if (size == store->length && !memcmp(data, store->data, size) &&
        tag == store->tag && context == store->context && flags == store->flags)
        return true;
    memcpy(store->pending, data, size);
    store->pending_length = size;
    store->pending_tag = tag;
    store->pending_context = context;
    store->pending_flags = flags;
    store->crc = parameter_crc(data, size);
    const uint32_t slot_count = store_slot_count(store);
    for (unsigned i = 0; i < slot_count; ++i) {
        if (!(store->occupied & (1u << i))) {
            store->slot = i;
            store->phase = 4;
            store->cursor = 0;
            store->erase_needed = false;
            return true;
        }
    }
    store->slot = 0;
    store->cursor = 0;
    store->phase = 4;
    store->erase_needed = true;
    return true;
}

static int fail(ParameterStore *store) {
    store->phase = 0;
    store->failed = true;
    store->usage_valid = false;
    if (store->io.release)
        store->io.release(store->access_context);
    return -1;
}

int parameter_store_poll(ParameterStore *store) {
    if (!store->phase)
        return store->failed ? -1 : 1;
    if (store->phase == 4) {
        const int acquired = store->io.acquire ? store->io.acquire(store->access_context) : 1;
        if (!acquired)
            return 0;
        if (acquired < 0)
            return fail(store);
        if (store->erase_needed) {
            if (!store->io.erase(store->io.context, 0))
                return fail(store);
            store->phase = 1;
            return 0;
        }
        store->phase = 2;
    }
    const int ready = store->io.poll(store->io.context);
    if (ready < 0)
        return fail(store);
    if (!ready)
        return 0;
    const uint32_t slot_count = store_slot_count(store);
    const uint32_t slot_bytes = store_slot_bytes(store);
    const uint32_t commit_offset = store_commit_offset(store);
    if (store->phase == 1) {
        store->occupied = 0;
        store->written_bytes = 0;
        store->valid_bytes = 0;
        store->usage_valid = true;
        memset(store->snapshots, 0, sizeof(store->snapshots));
        for (unsigned i = 0; i < slot_count; ++i)
            store->snapshots[i].valid = true;
        store->phase = 2;
    }
    uint8_t word[32], verify[32];
    memset(word, 255, sizeof(word));
    const uint32_t base = store->slot * slot_bytes;
    if (store->phase == 2) {
        if (!store->cursor) {
            parameter_write_u32(word, SNAPSHOT_MAGIC);
            parameter_write_u32(word + 4, 1);
            parameter_write_u64(word + 8, store->generation + 1);
            parameter_write_u32(word + 16, store->pending_length);
            parameter_write_u32(word + 20, store->crc);
            parameter_write_u32(word + 24, store->pending_context);
            parameter_write_u32(word + 28, parameter_crc(word, 28));
        } else {
            const uint32_t left = store->pending_length - (store->cursor - 32);
            memcpy(word, store->pending + store->cursor - 32, left < 32 ? left : 32);
        }
        store->occupied |= 1u << store->slot;
        if (!store->io.program(store->io.context, base + store->cursor, word))
            return fail(store);

        if (!store->io.read(store->io.context, base + store->cursor, verify, 32) ||
            memcmp(word, verify, 32))
            return fail(store);
        if (!erased(word, sizeof(word)))
            store->written_bytes += sizeof(word);
        store->cursor += 32;
        if (store->cursor >= 32 + store->pending_length)
            store->phase = 3;
        return 0;
    }
    if (store->phase == 3) {
        for (uint32_t off = 0; off < store->pending_length; off += 32) {
            const uint32_t count =
                store->pending_length - off < 32 ? store->pending_length - off : 32;
            if (!store->io.read(store->io.context, base + 32 + off, verify, count) ||
                memcmp(verify, store->pending + off, count))
                return fail(store);
        }
        parameter_write_u32(word, COMMIT_MAGIC);
        parameter_write_u32(word + 4, 1);
        parameter_write_u64(word + 8, store->generation + 1);
        parameter_write_u32(word + 16, store->crc);
        parameter_write_u32(word + 20, store->pending_flags);
        parameter_write_u32(word + 24, store->pending_tag);
        parameter_write_u32(word + 28, parameter_crc(word, 28));
        if (!store->io.program(store->io.context, base + commit_offset, word) ||
            !store->io.read(store->io.context, base + commit_offset, verify, 32) ||
            memcmp(word, verify, 32)) {
            return fail(store);
        }
        store->written_bytes += sizeof(word);
        const uint32_t written = snapshot_written_bytes(store->pending, store->pending_length);
        store->valid_bytes += written;
        store->generation++;
        store->snapshots[store->slot] = (ParameterSnapshot){
            .sequence = store->generation,
            .length = store->pending_length,
            .checksum = store->crc,
            .written_bytes = written,
            .valid = true,
        };
        store->latest_slot = (int32_t)store->slot;
        store->length = store->pending_length;
        store->tag = store->pending_tag;
        store->context = store->pending_context;
        store->flags = store->pending_flags;
        memcpy(store->data, store->pending, store->length);
        store->phase = 0;
        if (store->io.release)
            store->io.release(store->access_context);
        return 1;
    }
    return fail(store);
}
