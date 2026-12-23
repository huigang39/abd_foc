#ifndef BOOT_FLASH_IO_H
#define BOOT_FLASH_IO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define BOOT_FLASH_BASE 0x80000000u

enum {
    BOOT_FLASH_BYTES = 0x00100000u,
    BOOT_FLASH_SECTOR_BYTES = 4096u,
    BOOT_FLASH_PAGE_BYTES = 256u
};

bool boot_flash_io_initialize(void);
unsigned boot_flash_io_core(void);
bool boot_flash_io_contains(uint32_t address, size_t bytes);
bool boot_flash_io_read(uint32_t address, void *destination, size_t bytes);
bool boot_flash_io_read_corrupt(uint32_t address, size_t bytes);
bool boot_flash_io_program(uint32_t address, const void *page);
bool boot_flash_io_erase(uint32_t address);

#endif
