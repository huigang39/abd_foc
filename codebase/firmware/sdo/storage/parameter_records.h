#ifndef ABD_SDO_STORAGE_PARAMETER_RECORDS_H
#define ABD_SDO_STORAGE_PARAMETER_RECORDS_H

#include <stdbool.h>
#include <stdint.h>

#if defined(ABD_NO_PARAMETER_STORAGE)
#define PARAMETER_DATA_MAX 128u
#else
#define PARAMETER_DATA_MAX 4096u
#endif
#define PARAMETER_RECORD_HEADER 24u
#define PARAMETER_RECORD_INDEX_BITS 8u
#define PARAMETER_RECORD_BUCKETS (1u << PARAMETER_RECORD_INDEX_BITS)

typedef struct {
    uint8_t *data;
    uint32_t size;
    uint16_t offsets[PARAMETER_RECORD_BUCKETS];
} ParameterRecordWriter;

bool parameter_writer_open(ParameterRecordWriter *writer, uint8_t *data, uint32_t size);
bool parameter_writer_update(ParameterRecordWriter *writer,
                             uint32_t id,
                             uint16_t type,
                             uint32_t encoded,
                             uint64_t generation);

bool parameter_records_valid(const uint8_t *data, uint32_t size);
const uint8_t *parameter_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance);
bool parameter_record_set(uint8_t *data,
                          uint32_t *size,
                          uint32_t id,
                          uint32_t instance,
                          uint16_t type,
                          const void *value,
                          uint32_t bytes,
                          uint64_t generation);

#endif
