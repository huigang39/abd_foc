#include "parameter_records.h"
#include "byte_order.h"
#include <assert.h>
#include <string.h>

static void test_batch_update(void) {
    uint8_t data[PARAMETER_DATA_MAX];
    uint32_t size = 0;
    assert(parameter_record_set(data, &size, 8, 0, 0, NULL, 0, 1));
    assert(parameter_record_set(data, &size, 8, 1, 3, "xyz", 3, 2));
    assert(parameter_record_set(data, &size, 9, 0, 4, "longer", 6, 3));
    assert(parameter_record_set(data, &size, 10, 0, 1, "abcd", 4, 4));

    ParameterRecordWriter writer;
    assert(parameter_writer_open(&writer, data, size));
    /* Both growth and shrinkage move the following records. */
    assert(parameter_writer_update(&writer, 8, 1, 0x1234u, 5));
    assert(parameter_writer_update(&writer, 9, 1, 0x5678u, 5));
    assert(parameter_writer_update(&writer, 10, 1, 0x64636261u, 5));
    assert(writer.size == size + 2 && parameter_records_valid(data, writer.size));
    const uint8_t *record = parameter_record(data, writer.size, 8, 0);
    assert(record == data && byte_order_read_u32_le(record + PARAMETER_RECORD_HEADER) == 0x1234u);
    record = parameter_record(data, writer.size, 8, 1);
    assert(record && !memcmp(record + PARAMETER_RECORD_HEADER, "xyz", 3));
    record = parameter_record(data, writer.size, 9, 0);
    assert(record && byte_order_read_u32_le(record + PARAMETER_RECORD_HEADER) == 0x5678u);
    record = parameter_record(data, writer.size, 10, 0);
    assert(record && byte_order_read_u64_le(record + 16) == 4);
    assert(parameter_writer_update(&writer, 10, 2, 0x64636261u, 6));
    assert(byte_order_read_u64_le(record + 16) == 6);
    assert(parameter_writer_update(&writer, 10, 2, 3, 7));
    assert(byte_order_read_u64_le(record + 16) == 7);
    assert(byte_order_read_u32_le(record + PARAMETER_RECORD_HEADER) == 3);
}

static void test_full_index(void) {
    uint8_t data[PARAMETER_DATA_MAX] = {0};
    const unsigned count = sizeof(data) / PARAMETER_RECORD_HEADER;
    const uint32_t size = count * PARAMETER_RECORD_HEADER;
    /* Deliberately collide every key in the same bucket. */
    for (unsigned i = 0; i < count; ++i) {
        uint8_t *record = data + i * PARAMETER_RECORD_HEADER;
        byte_order_write_u32_le(record, i * 0x85ebca6bu);
        byte_order_write_u32_le(record + 4, i);
    }
    ParameterRecordWriter writer;
    assert(parameter_writer_open(&writer, data, size));
    assert(!parameter_writer_update(&writer, 1, 1, 3, 8));
    assert(writer.size == size && parameter_records_valid(data, size));
    assert(parameter_writer_update(&writer, 0, 1, 42, 9));
    assert(writer.size == size + 4 && parameter_records_valid(data, writer.size));
    memcpy(data + writer.size - PARAMETER_RECORD_HEADER, data, 8);
    assert(!parameter_records_valid(data, writer.size));
    assert(!parameter_writer_open(&writer, data, writer.size));
}

int main(void) {
    test_batch_update();
    test_full_index();
    assert(parameter_records_valid(NULL, 0));
    assert(!parameter_records_valid(NULL, 1));
    uint8_t data[PARAMETER_DATA_MAX] = {0};
    uint32_t size = 0;
    assert(parameter_record_set(data, &size, 7, 2, 3, "abc", 3, 9));
    assert(parameter_record_set(data, &size, 7, 3, 3, "def", 3, 11));
    assert(parameter_records_valid(data, size));
    const uint8_t *item = parameter_record(data, size, 7, 3);
    assert(item && byte_order_read_u64_le(item + 16) == 11);
    assert(!parameter_record(data, size - 1, 7, 3));
    assert(!parameter_records_valid(data, size - 1));
    assert(!parameter_record(data, 1, 7, 2));
    assert(!parameter_record(data, sizeof(data) + 1, 7, 2));
    assert(!parameter_record_set(data, &size, 7, 2, 3, NULL, 1, 12));
    assert(parameter_record_set(data, &size, 7, 2, 0, NULL, 0, 13));
    item = parameter_record(data, size, 7, 3);
    assert(item && !memcmp(item + PARAMETER_RECORD_HEADER, "def", 3));
    byte_order_write_u32_le(data + 4, 3);
    assert(!parameter_records_valid(data, size));
    byte_order_write_u32_le(data + 12, UINT32_MAX - 23u);
    assert(!parameter_record(data, size, 0, 0));
    return 0;
}
