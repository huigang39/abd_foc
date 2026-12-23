#ifndef BOOT_FLASH_H
#define BOOT_FLASH_H

#include "bootloader.h"

typedef struct {
    BootConfiguration configuration;
    void *context;
    bool (*quiesce)(void *);
    void (*service)(void *);
    bool initialized;
} BootFlash;

bool boot_flash_resolve(uint32_t flash_bytes, uint32_t address, size_t bytes, uint32_t *offset);
BootStorage boot_flash_open(BootFlash *flash,
                            const BootConfiguration *configuration,
                            void *context,
                            bool (*quiet)(void *),
                            void (*poll)(void *));

#endif
