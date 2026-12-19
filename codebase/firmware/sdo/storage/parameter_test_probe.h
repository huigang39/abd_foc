#ifndef ABD_SDO_STORAGE_PARAMETER_TEST_PROBE_H
#define ABD_SDO_STORAGE_PARAMETER_TEST_PROBE_H

#include "parameter_store.h"
#include "parameters.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint32_t parameter_mailbox_bytes;
    uint32_t parameter_magic;
    uint32_t parameter_max_entries;
    uint32_t parameter_data_max_bytes;
    uint32_t parameter_record_header_bytes;
    uint32_t parameter_record_buckets;
    uint32_t parameter_max_slots;
    uint32_t parameter_sector_bytes;
    uint32_t parameter_slot_bytes;
    uint32_t parameter_snapshot_bytes;
} ParameterStorageAbi;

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
} ParameterRamFlash;

typedef struct {
    bool passed;
    uint32_t checks_passed;
    uint32_t checks_total;
    uint32_t failed_mask;
} ParameterStorageSelfTestReport;

void parameter_test_storage_abi(ParameterStorageAbi *out);
void parameter_ram_flash_init(ParameterRamFlash *flash,
                              uint8_t *backing_buffer,
                              uint32_t capacity_bytes,
                              uint32_t sector_bytes,
                              uint32_t slot_bytes);
ParameterStorage parameter_ram_flash_storage(ParameterRamFlash *flash);
bool parameter_test_storage_selftest(uint8_t *scratch_flash,
                                     uint32_t scratch_bytes,
                                     uint32_t slot_bytes,
                                     ParameterStorageSelfTestReport *report);

#endif
