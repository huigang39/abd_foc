#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_FLASH_IO_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_FLASH_IO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { BOOT_FLASH_SECTOR_BYTES = 131072, BOOT_FLASH_WORD_BYTES = 32 };

bool boot_flash_io_initialize(void);
unsigned boot_flash_io_core(void);
bool boot_flash_io_contains(uint32_t address, size_t bytes);
bool boot_flash_io_read(uint32_t address, void *destination, size_t bytes);
bool boot_flash_io_read_corrupt(uint32_t address, size_t bytes);
bool boot_flash_io_program(uint32_t address, const void *word, uint32_t supply_mv);
bool boot_flash_io_erase(uint32_t address, uint32_t supply_mv);

#endif
