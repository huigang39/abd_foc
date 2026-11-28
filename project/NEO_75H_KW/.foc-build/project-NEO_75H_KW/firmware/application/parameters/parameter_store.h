#ifndef PARAMETER_STORE_H
#define PARAMETER_STORE_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Storage ABI 1: immutable IDs/units; unknown TLVs must survive every save. */
/* One configured 128 KiB erase sector, sixteen append-only 8 KiB slots.
 * When full, erase this same sector. A power cut during erase/rewrite may lose
 * the saved parameters; boot then uses compiled defaults. No second copy.
 * Slot: 32-byte header (magic, format, generation64, length, payload CRC,
 * reserved, header CRC); TLVs at +32; 32-byte commit at +8160 programmed last.
 * TLV: id32, instance32, type16, flags16, length32, modification-generation64,
 * then length bytes. The envelope stays stable across firmware versions.
 * Type 0 with length 0 is an explicit reset-to-default tombstone; retain its
 * generation so future migrations cannot revive a value that was reset.
 * Unknown records are preserved including metadata and payload. Never persist
 * raw C structs, commands, enable states or transient faults. No automatic
 * formatting of unrecognized committed envelopes; manual save only.
 * Compatibility starts with this ABI. Older pre-ABI firmware/updaters cannot
 * be made compatible retroactively. Flashers must preserve the reserved range.
 */
#define PARAMETER_DATA_MAX 4096u
#define PARAMETER_SECTOR_BYTES 131072u
#define PARAMETER_SLOT_BYTES 8192u
#define PARAMETER_RECORD_HEADER 24u
typedef struct {
    void *context;
    bool (*read)(void *, uint32_t offset, void *, size_t);
    bool (*program)(void *, uint32_t offset, const uint8_t word[32]);
    bool (*erase)(void *, unsigned sector);
    int (*poll)(void *); /* 0 pending, 1 complete, -1 failed */
    int (*acquire)(void *);
    void (*release)(void *);
} ParameterStorage;
typedef struct {
    ParameterStorage io;
    uint8_t data[PARAMETER_DATA_MAX], pending[PARAMETER_DATA_MAX];
    uint32_t length, pending_length, slot, cursor, crc;
    uint64_t generation;
    int32_t latest_slot;
    uint32_t occupied;
    unsigned phase;
    bool available, readonly, failed, erase_needed;
} ParameterStore;

uint32_t parameter_crc(const void *data, size_t size);
uint32_t parameter_u32(const uint8_t *data);
void parameter_put32(uint8_t *data, uint32_t value);
uint64_t parameter_u64(const uint8_t *data);
void parameter_put64(uint8_t *data, uint64_t value);
bool parameter_records_valid(const uint8_t *data, uint32_t size);
const uint8_t *parameter_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance);
bool parameter_record_set(uint8_t *data, uint32_t *size, uint32_t id, uint32_t instance,
                          uint16_t type, const void *value, uint32_t bytes, uint64_t generation);
void parameter_store_init(ParameterStore *store, ParameterStorage io);
bool parameter_store_begin(ParameterStore *store, const uint8_t *data, uint32_t size);
int parameter_store_poll(ParameterStore *store);
#endif
