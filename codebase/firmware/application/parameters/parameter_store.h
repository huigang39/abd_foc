#ifndef ABD_APPLICATION_PARAMETERS_PARAMETER_STORE_H
#define ABD_APPLICATION_PARAMETERS_PARAMETER_STORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PARAMETER_DATA_MAX 4096u
#define PARAMETER_SECTOR_BYTES 131072u
#define PARAMETER_SLOT_BYTES 8192u
#define PARAMETER_MAX_SLOTS (PARAMETER_SECTOR_BYTES / PARAMETER_SLOT_BYTES)
#define PARAMETER_RECORD_HEADER 24u

typedef struct {
    uint32_t address, capacity_bytes, written_bytes;
} BackupFlashRegion;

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

typedef struct ParameterStorage {
    void *context;
    uint32_t capacity_bytes, slot_bytes;
    bool (*read)(void *, uint32_t offset, void *, size_t);
    bool (*program)(void *, uint32_t offset, const uint8_t word[32]);
    bool (*erase)(void *, unsigned sector);
    int (*poll)(void *);
    int (*acquire)(void *);
    void (*release)(void *);
    bool (*backup_region)(void *, unsigned index, BackupFlashRegion *);
    bool (*select_region)(void *, unsigned index, struct ParameterStorage *);
} ParameterStorage;

typedef struct {
    ParameterStorage io;
    void *access_context;
    uint32_t capacity_bytes, slot_bytes, slot_count;
    uint8_t data[PARAMETER_DATA_MAX], pending[PARAMETER_DATA_MAX];
    uint32_t length, pending_length, slot, cursor, crc;
    uint64_t generation;
    uint32_t tag, context, flags, pending_tag, pending_context, pending_flags;
    int32_t latest_slot;
    uint32_t occupied, written_bytes, valid_bytes;
    ParameterSnapshot snapshots[PARAMETER_MAX_SLOTS];
    BackupFlashUsage backup;
    unsigned phase;
    bool available, readonly, failed, erase_needed, usage_valid, backup_available;
} ParameterStore;

typedef struct {
    uint32_t written_bytes, capacity_bytes, occupied_bytes;
} ParameterFlashUsage;

uint32_t parameter_crc(const void *data, size_t size);
uint32_t parameter_read_u32(const uint8_t *data);
void parameter_write_u32(uint8_t *data, uint32_t value);
uint64_t parameter_read_u64(const uint8_t *data);
void parameter_write_u64(uint8_t *data, uint64_t value);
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
void parameter_store_init(ParameterStore *store, ParameterStorage io);
bool parameter_store_begin(ParameterStore *store, const uint8_t *data, uint32_t size);
bool parameter_store_begin_tagged(ParameterStore *, const uint8_t *, uint32_t size,
                                  uint32_t tag, uint32_t context, uint32_t flags);
int parameter_store_poll(ParameterStore *store);
bool parameter_store_snapshot(const ParameterStore *, unsigned slot, uint64_t *sequence,
                              uint8_t *data, uint32_t *length, uint32_t *written);
const ParameterSnapshot *parameter_store_snapshot_info(const ParameterStore *, unsigned slot);
bool parameter_store_snapshot_read(const ParameterStore *, unsigned slot, uint64_t sequence,
                                    uint32_t offset, void *data, uint32_t length);
bool parameter_store_usage(const ParameterStore *store, ParameterFlashUsage *usage);
bool parameter_store_backup_usage(const ParameterStore *store, BackupFlashUsage *usage);

#endif
