#ifndef FLASH_IO_H
#define FLASH_IO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    FLASH_PARTITION_BOOT_JOURNAL_A = 0,
    FLASH_PARTITION_BOOT_JOURNAL_B = 1,
    FLASH_PARTITION_IMAGE_A = 2,
    FLASH_PARTITION_IMAGE_B = 3,
    FLASH_PARTITION_APPLICATION = 4,
    FLASH_PARTITION_SDO = 5,
    FLASH_PARTITION_CALIBRATION = 6,
    FLASH_PARTITION_LOG = 7,
    FLASH_PARTITION_COUNT = 8
} FlashPartition;

typedef struct {
    uint32_t address;
    uint32_t bytes;
    uint32_t erase_bytes;
    uint32_t program_bytes;
    bool writable;
} FlashPartitionSpec;

typedef struct {
    void *context;
    FlashPartitionSpec partitions[FLASH_PARTITION_COUNT];
    bool (*read)(void *, uint32_t address, void *data, size_t bytes);
    bool (*write)(void *, uint32_t address, const void *data, size_t bytes);
    bool (*erase)(void *, uint32_t address, uint32_t bytes);
} FlashIo;

bool flash_partition_bounds(const FlashIo *io,
                            FlashPartition partition,
                            uint32_t offset,
                            size_t bytes,
                            bool writing,
                            uint32_t *address);
bool flash_read(
    const FlashIo *io, FlashPartition partition, uint32_t offset, void *data, size_t bytes);
bool flash_write(
    const FlashIo *io, FlashPartition partition, uint32_t offset, const void *data, size_t bytes);
bool flash_erase(const FlashIo *io, FlashPartition partition, uint32_t offset, uint32_t bytes);

#endif
