#ifndef SDO_RECORDS_H
#define SDO_RECORDS_H

#include <stdbool.h>
#include <stdint.h>

#if defined(NO_FLASH_STORAGE)
#define SDO_DATA_MAX 128u
#else
#define SDO_DATA_MAX 4096u
#endif
#define SDO_RECORD_HEADER 24u
#define SDO_RECORD_INDEX_BITS 8u
#define SDO_RECORD_BUCKETS (1u << SDO_RECORD_INDEX_BITS)

typedef struct {
    const uint8_t *data;
    uint32_t size;
    uint16_t offsets[SDO_RECORD_BUCKETS];
} SdoRecordIndex;

typedef struct {
    uint8_t *data;
    uint32_t size;
    uint16_t offsets[SDO_RECORD_BUCKETS];
} SdoRecordWriter;

bool sdo_index_open(SdoRecordIndex *index, const uint8_t *data, uint32_t size);
const uint8_t *sdo_index_find(const SdoRecordIndex *index, uint32_t id, uint32_t instance);

bool sdo_writer_open(SdoRecordWriter *writer, uint8_t *data, uint32_t size);
bool sdo_writer_update(
    SdoRecordWriter *writer, uint32_t id, uint16_t type, uint32_t encoded, uint64_t generation);
bool sdo_writer_set(SdoRecordWriter *writer,
                    uint32_t id,
                    uint32_t instance,
                    uint16_t type,
                    const void *value,
                    uint32_t bytes,
                    uint64_t generation);

bool sdo_records_valid(const uint8_t *data, uint32_t size);
const uint8_t *sdo_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance);
bool sdo_record_set(uint8_t *data,
                    uint32_t *size,
                    uint32_t id,
                    uint32_t instance,
                    uint16_t type,
                    const void *value,
                    uint32_t bytes,
                    uint64_t generation);

#endif
