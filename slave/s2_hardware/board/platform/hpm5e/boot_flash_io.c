#include "boot_flash_io.h"
#include "hpm_l1c_drv.h"
#include "hpm_romapi.h"
#include "hpm_soc.h"
#include <string.h>

__attribute__((section(".nor_cfg_option"), used))
const uint32_t boot_hpm_flash_option[4] = {0xfcf90002u, 0x00000005u, 0x1000u, 0u};

static xpi_nor_config_t boot_nor_cfg;
static bool boot_nor_ready;

unsigned boot_flash_io_core(void) {
    return 3u;
}

bool boot_flash_io_contains(uint32_t address, size_t bytes) {
    if (!bytes || address < BOOT_FLASH_BASE)
        return false;
    const uint32_t offset = address - BOOT_FLASH_BASE;
    return offset < BOOT_FLASH_BYTES && bytes <= BOOT_FLASH_BYTES - offset;
}

static void invalidate_caches(uint32_t address, uint32_t size) {
    if (size && l1c_dc_is_enabled()) {
        const uint32_t line = HPM_L1C_CACHELINE_SIZE;
        const uint32_t start = address & ~(line - 1u);
        const uint32_t end = (address + size + line - 1u) & ~(line - 1u);
        l1c_dc_invalidate(start, end - start);
    }
    l1c_fence_i();
}

__attribute__((section(".fast"), noinline)) static bool xpi_operate_ram(const uint32_t opt_words[4],
                                                                        uint32_t flash_offset,
                                                                        uint32_t erase_bytes,
                                                                        const uint32_t *words,
                                                                        uint32_t program_bytes) {
    xpi_nor_config_option_t opt;
    opt.header.U = opt_words[0];
    opt.option0.U = opt_words[1];
    opt.option1.U = opt_words[2];
    opt.option2.U = opt_words[3];
    const uint32_t mstatus = disable_global_irq(CSR_MSTATUS_MIE_MASK);
    if (!boot_nor_ready) {
        if (rom_xpi_nor_auto_config(HPM_XPI0, &boot_nor_cfg, &opt) != status_success) {
            restore_global_irq(mstatus);
            return false;
        }
        boot_nor_ready = true;
    }
    hpm_stat_t status = status_success;
    if (erase_bytes)
        status = rom_xpi_nor_erase(
            HPM_XPI0, xpi_xfer_channel_auto, &boot_nor_cfg, flash_offset, erase_bytes);
    else if (program_bytes)
        status = rom_xpi_nor_program(
            HPM_XPI0, xpi_xfer_channel_auto, &boot_nor_cfg, words, flash_offset, program_bytes);
    fencei();
    restore_global_irq(mstatus);
    return status == status_success;
}

bool boot_flash_io_initialize(void) {
    const uint32_t opt_words[4] = {
        boot_hpm_flash_option[0],
        boot_hpm_flash_option[1],
        boot_hpm_flash_option[2],
        boot_hpm_flash_option[3],
    };
    return xpi_operate_ram(opt_words, 0u, 0u, NULL, 0u);
}

bool boot_flash_io_read(uint32_t address, void *destination, size_t bytes) {
    if (!destination || !boot_flash_io_contains(address, bytes))
        return false;
    if (l1c_dc_is_enabled()) {
        const uint32_t line = HPM_L1C_CACHELINE_SIZE;
        const uint32_t start = address & ~(line - 1u);
        const uint32_t end = (address + (uint32_t)bytes + line - 1u) & ~(line - 1u);
        l1c_dc_invalidate(start, end - start);
    }
    memcpy(destination, (const void *)(uintptr_t)address, bytes);
    return true;
}

bool boot_flash_io_read_corrupt(uint32_t address, size_t bytes) {
    (void)address;
    (void)bytes;
    return false;
}

bool boot_flash_io_erase(uint32_t address) {
    if (address % BOOT_FLASH_SECTOR_BYTES != 0u ||
        !boot_flash_io_contains(address, BOOT_FLASH_SECTOR_BYTES))
        return false;
    const uint32_t opt_words[4] = {
        boot_hpm_flash_option[0],
        boot_hpm_flash_option[1],
        boot_hpm_flash_option[2],
        boot_hpm_flash_option[3],
    };
    const bool ok =
        xpi_operate_ram(opt_words, address - BOOT_FLASH_BASE, BOOT_FLASH_SECTOR_BYTES, NULL, 0u);
    invalidate_caches(address, BOOT_FLASH_SECTOR_BYTES);
    return ok;
}

bool boot_flash_io_program(uint32_t address, const void *page) {
    if (!page || address % BOOT_FLASH_PAGE_BYTES != 0u ||
        !boot_flash_io_contains(address, BOOT_FLASH_PAGE_BYTES))
        return false;
    uint32_t words[BOOT_FLASH_PAGE_BYTES / 4u];
    memcpy(words, page, sizeof(words));
    const uint32_t opt_words[4] = {
        boot_hpm_flash_option[0],
        boot_hpm_flash_option[1],
        boot_hpm_flash_option[2],
        boot_hpm_flash_option[3],
    };
    const bool ok =
        xpi_operate_ram(opt_words, address - BOOT_FLASH_BASE, 0u, words, BOOT_FLASH_PAGE_BYTES);
    invalidate_caches(address, BOOT_FLASH_PAGE_BYTES);
    return ok;
}
