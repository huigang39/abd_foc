#include "byte_order.h"
#include "parameter_records.h"
#include <string.h>

static uint32_t record_extent(const uint8_t *record, uint32_t available) {
    if (available < PARAMETER_RECORD_HEADER)
        return 0;
    const uint32_t bytes = byte_order_read_u32_le(record + 12);
    return bytes <= available - PARAMETER_RECORD_HEADER ? PARAMETER_RECORD_HEADER + bytes : 0;
}

static bool key_matches(const uint8_t *record, uint32_t id, uint32_t instance) {
    return byte_order_read_u32_le(record) == id && byte_order_read_u32_le(record + 4) == instance;
}

_Static_assert(PARAMETER_DATA_MAX <= UINT16_MAX, "record offset too large");
_Static_assert(PARAMETER_DATA_MAX / PARAMETER_RECORD_HEADER < PARAMETER_RECORD_BUCKETS,
               "index can fill up");

static uint16_t *
record_slot(uint16_t *offsets, const uint8_t *data, uint32_t id, uint32_t instance) {
    const uint32_t hash = (id ^ instance * 0x85ebca6bu) * 0x9e3779b9u;
    unsigned bucket = hash >> (32u - PARAMETER_RECORD_INDEX_BITS);
    while (offsets[bucket] && !key_matches(data + (offsets[bucket] - 1u), id, instance))
        bucket = (bucket + 1u) % PARAMETER_RECORD_BUCKETS;
    return offsets + bucket;
}

static bool index_records(uint16_t *offsets, const uint8_t *data, uint32_t size) {
    if ((!data && size) || size > PARAMETER_DATA_MAX)
        return false;
    memset(offsets, 0, PARAMETER_RECORD_BUCKETS * sizeof(*offsets));
    for (uint32_t pos = 0; pos < size;) {
        const uint8_t *record = data + pos;
        const uint32_t extent = record_extent(record, size - pos);
        if (!extent)
            return false;
        uint16_t *slot = record_slot(
            offsets, data, byte_order_read_u32_le(record), byte_order_read_u32_le(record + 4));
        if (*slot)
            return false;
        *slot = (uint16_t)(pos + 1u);
        pos += extent;
    }
    return true;
}

bool parameter_records_valid(const uint8_t *data, uint32_t size) {
    uint16_t offsets[PARAMETER_RECORD_BUCKETS];
    return index_records(offsets, data, size);
}

const uint8_t *
parameter_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance) {
    if (!data || size > PARAMETER_DATA_MAX)
        return NULL;
    for (uint32_t pos = 0; pos < size;) {
        const uint32_t extent = record_extent(data + pos, size - pos);
        if (!extent)
            return NULL;
        if (key_matches(data + pos, id, instance))
            return data + pos;
        pos += extent;
    }
    return NULL;
}

bool parameter_writer_open(ParameterRecordWriter *writer, uint8_t *data, uint32_t size) {
    if (!writer || !data || !index_records(writer->offsets, data, size))
        return false;
    writer->data = data;
    writer->size = size;
    return true;
}

static bool write_record(ParameterRecordWriter *writer,
                         uint16_t *slot,
                         uint32_t id,
                         uint32_t instance,
                         uint16_t type,
                         const void *value,
                         uint32_t bytes,
                         uint64_t generation) {
    const uint32_t pos = *slot ? *slot - 1u : writer->size;
    uint8_t *record = writer->data + pos;
    const uint32_t old_size = *slot ? record_extent(record, writer->size - pos) : 0;
    const uint32_t new_size = PARAMETER_RECORD_HEADER + bytes;
    if (writer->size - old_size + new_size > PARAMETER_DATA_MAX)
        return false;
    if (old_size != new_size && pos + old_size < writer->size) {
        memmove(record + new_size, record + old_size, writer->size - pos - old_size);
        for (unsigned i = 0; i < PARAMETER_RECORD_BUCKETS; ++i)
            if (writer->offsets[i] > *slot)
                writer->offsets[i] = (uint16_t)(writer->offsets[i] + new_size - old_size);
    }
    byte_order_write_u32_le(record, id);
    byte_order_write_u32_le(record + 4, instance);
    byte_order_write_u32_le(record + 8, type);
    byte_order_write_u32_le(record + 12, bytes);
    byte_order_write_u64_le(record + 16, generation);
    if (bytes)
        memcpy(record + PARAMETER_RECORD_HEADER, value, bytes);
    *slot = (uint16_t)(pos + 1u);
    writer->size = writer->size - old_size + new_size;
    return true;
}

bool parameter_writer_update(ParameterRecordWriter *writer,
                             uint32_t id,
                             uint16_t type,
                             uint32_t encoded,
                             uint64_t generation) {
    uint16_t *slot = record_slot(writer->offsets, writer->data, id, 0);
    if (*slot) {
        const uint8_t *old = writer->data + (*slot - 1u);
        if (byte_order_read_u32_le(old + 8) == type && byte_order_read_u32_le(old + 12) == 4 &&
            byte_order_read_u32_le(old + PARAMETER_RECORD_HEADER) == encoded)
            return true;
    }
    uint8_t value[4];
    byte_order_write_u32_le(value, encoded);
    return write_record(writer, slot, id, 0, type, value, sizeof(value), generation);
}

bool parameter_record_set(uint8_t *data,
                          uint32_t *size,
                          uint32_t id,
                          uint32_t instance,
                          uint16_t type,
                          const void *value,
                          uint32_t bytes,
                          uint64_t generation) {
    ParameterRecordWriter writer;
    if (!size || (!value && bytes) || bytes > PARAMETER_DATA_MAX - PARAMETER_RECORD_HEADER ||
        !parameter_writer_open(&writer, data, *size))
        return false;
    uint16_t *slot = record_slot(writer.offsets, data, id, instance);
    if (!write_record(&writer, slot, id, instance, type, value, bytes, generation))
        return false;
    *size = writer.size;
    return true;
}
