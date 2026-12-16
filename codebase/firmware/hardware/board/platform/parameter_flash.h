#ifndef ABD_HARDWARE_BOARD_PLATFORM_PARAMETER_FLASH_H
#define ABD_HARDWARE_BOARD_PLATFORM_PARAMETER_FLASH_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PARAMETER_SECTOR_BYTES 131072u
#define PARAMETER_SLOT_BYTES 8192u

typedef struct {
    uint32_t address, capacity_bytes, written_bytes;
} BackupFlashRegion;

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

ParameterStorage parameter_flash_storage(void (*resume)(void));
bool parameter_flash_nmi(void);
bool parameter_flash_fault(uint32_t *frame);

#endif
