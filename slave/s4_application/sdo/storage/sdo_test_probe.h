#ifndef SDO_TEST_PROBE_H
#define SDO_TEST_PROBE_H

#include "sdo_store.h"
#include "sdo.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint32_t sdo_mailbox_bytes;
    uint32_t sdo_magic;
    uint32_t sdo_max_entries;
    uint32_t sdo_data_max_bytes;
    uint32_t sdo_record_header_bytes;
    uint32_t sdo_record_buckets;
    uint32_t sdo_max_slots;
    uint32_t sdo_sector_bytes;
    uint32_t sdo_slot_bytes;
    uint32_t sdo_snapshot_bytes;
} SdoStorageAbi;

typedef struct {
    uint8_t *memory;
    uint32_t capacity_bytes;
    uint32_t sector_bytes;
    uint32_t slot_bytes;
    uint32_t read_ops;
    uint32_t program_ops;
    uint32_t erase_ops;
    bool fail_reads;
    bool fail_programs;
    bool fail_erases;
} SdoRamFlash;

typedef struct {
    bool passed;
    uint32_t checks_passed;
    uint32_t checks_total;
    uint32_t failed_mask;
} SdoStorageSelfTestReport;

void sdo_test_storage_abi(SdoStorageAbi *out);
void sdo_ram_flash_init(SdoRamFlash *flash,
                        uint8_t *backing_buffer,
                        uint32_t capacity_bytes,
                        uint32_t sector_bytes,
                        uint32_t slot_bytes);
FlashStorage sdo_ram_flash_storage(SdoRamFlash *flash);
bool sdo_test_storage_selftest(uint8_t *scratch_flash,
                               uint32_t scratch_bytes,
                               uint32_t slot_bytes,
                               SdoStorageSelfTestReport *report);

#endif
