#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_START_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_START_H

#include "bootloader.h"

typedef struct {
    uint32_t core, vector, stack, entry, image_bytes;
} BootStartEntry;

typedef struct {
    uint32_t address, bytes;
} BootStartArea;

typedef struct {
    uint32_t coordinator, peer;
    BootStartArea main, parking;
} BootStartPlan;

bool boot_start_plan(const BootConfiguration *configuration, BootStartPlan *plan);
bool boot_start_validate_entry(uint32_t core,
                               uint32_t vector,
                               uint32_t image_bytes,
                               const uint32_t words[2],
                               BootStartEntry *entry);
bool boot_start_inspect(Bootloader *loader, BootStartEntry entries[BOOT_MAX_IMAGES]);
bool boot_start_io_initialize(void);
bool boot_start_io_peer_held(unsigned core);
bool boot_start_io_release_peer(unsigned core, uint32_t vector);
bool boot_start_io_enter(const BootStartEntry *entry);

#endif
