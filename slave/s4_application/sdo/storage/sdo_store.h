#ifndef SDO_STORE_H
#define SDO_STORE_H

#include "flash_storage.h"
#include "sdo_records.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if __has_include("flash_layout.h")
#include "flash_layout.h"
#endif
#ifndef FLASH_STORAGE_MAX_SLOTS
#define FLASH_STORAGE_MAX_SLOTS 256u
#endif
#define SDO_MAX_SLOTS FLASH_STORAGE_MAX_SLOTS
#define SDO_CAL_STORE_TAG 0x314c4143u
#define SDO_LOG_STORE_TAG 0x31474f4cu

typedef struct {
    BackupFlashRegion regions[3];
    uint32_t sdo_valid_bytes;
} BackupFlashUsage;

typedef struct {
    uint64_t sequence;
    uint32_t length, checksum, written_bytes, problem;
    bool valid;
} SdoSnapshot;

enum {
    SDO_SNAPSHOT_READ_ERROR = 1,
    SDO_SNAPSHOT_UNKNOWN_FORMAT = 2,
    SDO_SNAPSHOT_INCOMPLETE = 3,
    SDO_SNAPSHOT_VERSION = 4,
    SDO_SNAPSHOT_HEADER_CHECKSUM = 5,
    SDO_SNAPSHOT_DATA_CHECKSUM = 6,
    SDO_SNAPSHOT_RECORD_INVALID = 7
};

typedef struct {
    FlashStorage io;
    void *access_context;
    uint32_t capacity_bytes, slot_bytes, slot_count;
    uint8_t data[SDO_DATA_MAX], pending[SDO_DATA_MAX];
    uint32_t length, pending_length, slot, cursor, crc;
    uint64_t generation;
    uint32_t tag, context, flags, pending_tag, pending_context, pending_flags;
    int32_t latest_slot;
    uint32_t occupied[(SDO_MAX_SLOTS + 31u) / 32u], written_bytes, valid_bytes;
    SdoSnapshot snapshots[SDO_MAX_SLOTS];
    BackupFlashUsage backup;
    unsigned phase;
    bool available, readonly, failed, erase_needed, usage_valid, backup_available;
} SdoStore;

typedef struct {
    uint32_t written_bytes, capacity_bytes, occupied_bytes;
} SdoFlashUsage;

void sdo_store_init(SdoStore *store, FlashStorage io);
bool sdo_store_begin(SdoStore *store, const uint8_t *data, uint32_t size);
bool sdo_store_begin_tagged(
    SdoStore *, const uint8_t *, uint32_t size, uint32_t tag, uint32_t context, uint32_t flags);
int sdo_store_poll(SdoStore *store);
bool sdo_store_snapshot(const SdoStore *,
                        unsigned slot,
                        uint64_t *sequence,
                        uint8_t *data,
                        uint32_t *length,
                        uint32_t *written);
const SdoSnapshot *sdo_store_snapshot_info(const SdoStore *, unsigned slot);
bool sdo_store_snapshot_read(const SdoStore *,
                             unsigned slot,
                             uint64_t sequence,
                             uint32_t offset,
                             void *data,
                             uint32_t length);
bool sdo_store_usage(const SdoStore *store, SdoFlashUsage *usage);
bool sdo_store_backup_usage(const SdoStore *store, BackupFlashUsage *usage);

#endif
