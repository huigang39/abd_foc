#ifndef ABD_SDO_PARAMETER_STORE_H
#define ABD_SDO_PARAMETER_STORE_H

#include "parameter_flash.h"
#include "parameter_records.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if __has_include("flash_layout.h")
#include "flash_layout.h"
#endif
#ifndef FLASH_STORAGE_MAX_SLOTS
#define FLASH_STORAGE_MAX_SLOTS 256u
#endif
#define PARAMETER_MAX_SLOTS FLASH_STORAGE_MAX_SLOTS

typedef struct {
    BackupFlashRegion regions[3];
    uint32_t parameter_valid_bytes;
} BackupFlashUsage;

typedef struct {
    uint64_t sequence;
    uint32_t length, checksum, written_bytes, problem;
    bool valid;
} ParameterSnapshot;

enum {
    PARAMETER_SNAPSHOT_READ_ERROR = 1,
    PARAMETER_SNAPSHOT_UNKNOWN_FORMAT = 2,
    PARAMETER_SNAPSHOT_INCOMPLETE = 3,
    PARAMETER_SNAPSHOT_VERSION = 4,
    PARAMETER_SNAPSHOT_HEADER_CHECKSUM = 5,
    PARAMETER_SNAPSHOT_DATA_CHECKSUM = 6,
    PARAMETER_SNAPSHOT_RECORD_INVALID = 7
};

typedef struct {
    ParameterStorage io;
    void *access_context;
    uint32_t capacity_bytes, slot_bytes, slot_count;
    uint8_t data[PARAMETER_DATA_MAX], pending[PARAMETER_DATA_MAX];
    uint32_t length, pending_length, slot, cursor, crc;
    uint64_t generation;
    uint32_t tag, context, flags, pending_tag, pending_context, pending_flags;
    int32_t latest_slot;
    uint32_t occupied[(PARAMETER_MAX_SLOTS + 31u) / 32u], written_bytes, valid_bytes;
    ParameterSnapshot snapshots[PARAMETER_MAX_SLOTS];
    BackupFlashUsage backup;
    unsigned phase;
    bool available, readonly, failed, erase_needed, usage_valid, backup_available;
} ParameterStore;

typedef struct {
    uint32_t written_bytes, capacity_bytes, occupied_bytes;
} ParameterFlashUsage;

void parameter_store_init(ParameterStore *store, ParameterStorage io);
bool parameter_store_begin(ParameterStore *store, const uint8_t *data, uint32_t size);
bool parameter_store_begin_tagged(ParameterStore *,
                                  const uint8_t *,
                                  uint32_t size,
                                  uint32_t tag,
                                  uint32_t context,
                                  uint32_t flags);
int parameter_store_poll(ParameterStore *store);
bool parameter_store_snapshot(const ParameterStore *,
                              unsigned slot,
                              uint64_t *sequence,
                              uint8_t *data,
                              uint32_t *length,
                              uint32_t *written);
const ParameterSnapshot *parameter_store_snapshot_info(const ParameterStore *, unsigned slot);
bool parameter_store_snapshot_read(const ParameterStore *,
                                   unsigned slot,
                                   uint64_t sequence,
                                   uint32_t offset,
                                   void *data,
                                   uint32_t length);
bool parameter_store_usage(const ParameterStore *store, ParameterFlashUsage *usage);
bool parameter_store_backup_usage(const ParameterStore *store, BackupFlashUsage *usage);

#endif
