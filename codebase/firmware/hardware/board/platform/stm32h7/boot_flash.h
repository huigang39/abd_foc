#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_FLASH_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_FLASH_H

#include "bootloader.h"

typedef struct {
    BootConfiguration configuration;
    void *context;
    bool (*quiesce)(void *);
    void (*service)(void *);
    uint32_t supply_mv;
    bool initialized;
} BootFlash;

typedef struct {
    unsigned register_bank, physical_bank, sector;
} BootFlashAddress;

bool boot_flash_resolve(uint16_t flash_kib,
                        bool swapped,
                        uint32_t address,
                        size_t bytes,
                        BootFlashAddress *location);
BootStorage boot_flash_open(BootFlash *flash,
                            const BootConfiguration *configuration,
                            void *context,
                            bool (*quiesce)(void *),
                            void (*service)(void *),
                            uint32_t supply_mv);
bool boot_flash_nmi(void);
bool boot_flash_fault(uint32_t *frame);

#endif
