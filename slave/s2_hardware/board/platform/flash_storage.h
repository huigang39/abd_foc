#ifndef FLASH_STORAGE_H
#define FLASH_STORAGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define FLASH_STORAGE_SECTOR_BYTES 131072u
#define FLASH_STORAGE_SLOT_BYTES 8192u

typedef struct {
    uint32_t address, capacity_bytes, written_bytes;
} BackupFlashRegion;

typedef struct FlashStorage {
    void *context;
    uint32_t capacity_bytes, slot_bytes;
    bool (*read)(void *, uint32_t offset, void *, size_t);
    bool (*program)(void *, uint32_t offset, const uint8_t word[32]);
    bool (*erase)(void *, unsigned sector);
    int (*poll)(void *);
    int (*acquire)(void *);
    void (*release)(void *);
    bool (*backup_region)(void *, unsigned index, BackupFlashRegion *);
    bool (*select_region)(void *, unsigned index, struct FlashStorage *);
} FlashStorage;

FlashStorage flash_storage_open(void (*resume)(void));
bool flash_storage_nmi(void);
bool flash_storage_fault(uint32_t *frame);

#endif
