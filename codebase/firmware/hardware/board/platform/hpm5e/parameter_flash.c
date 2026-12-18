#include "hpm_l1c_drv.h"
#include "hpm_romapi.h"
#include "hpm_soc.h"
#include "flash_layout.h"
#include "parameter_flash.h"
#include "platform.h"
#include <string.h>

__attribute__((section(".nor_cfg_option"), used))
const uint32_t hpm_flash_option[4] = {0xfcf90002, 0x00000001, 0x1000, 0};

#define HPM_XPI0_FLASH_BASE 0x80000000u
#define HPM_XPI0_FLASH_BYTES 0x00100000u
#define HPM_XPI0_SECTOR_BYTES 4096u

static void (*hpm_resume_control)(void);
static xpi_nor_config_t hpm_nor_cfg;
static bool hpm_nor_ready;
static int hpm_erase_result = 1;

static bool hpm_sector_range(uint32_t address, uint32_t bytes) {
    if (bytes < HPM_XPI0_SECTOR_BYTES || (bytes % HPM_XPI0_SECTOR_BYTES) != 0u ||
        address < HPM_XPI0_FLASH_BASE || (address % HPM_XPI0_SECTOR_BYTES) != 0u)
        return false;
    const uint32_t offset = address - HPM_XPI0_FLASH_BASE;
    if (offset > HPM_XPI0_FLASH_BYTES || bytes > HPM_XPI0_FLASH_BYTES - offset)
        return false;
    if (FLASH_RV32_BYTES != 0u) {
        const uint32_t fw_start = FLASH_RV32_ADDRESS;
        const uint32_t fw_end = FLASH_RV32_ADDRESS + FLASH_RV32_BYTES;
        if (address < fw_end && address + bytes > fw_start)
            return false;
    }
    return true;
}

static BackupFlashRegion hpm_region(unsigned index) {
    const BackupFlashRegion regions[] = {
        {FLASH_PARAMETERS_ADDRESS, FLASH_PARAMETERS_BYTES, 0},
        {FLASH_CALIBRATION_ADDRESS, FLASH_CALIBRATION_BYTES, 0},
        {FLASH_LOG_ADDRESS, FLASH_LOG_BYTES, 0},
    };
    return index < 3u ? regions[index] : (BackupFlashRegion){0};
}

static bool hpm_range(void *ctx, uint32_t offset, size_t size) {
    const BackupFlashRegion selected = hpm_region((unsigned)(uintptr_t)ctx);
    return hpm_sector_range(selected.address, selected.capacity_bytes) &&
           offset <= selected.capacity_bytes && size <= selected.capacity_bytes - offset;
}

static void hpm_invalidate_dcache(uint32_t address, uint32_t size) {
    if (size && l1c_dc_is_enabled()) {
        const uint32_t line = HPM_L1C_CACHELINE_SIZE;
        const uint32_t start = address & ~(line - 1u);
        const uint32_t end = (address + size + line - 1u) & ~(line - 1u);
        l1c_dc_invalidate(start, end - start);
    }
}

__attribute__((section(".fast"), noinline))
static bool hpm_xpi_write_ram(const uint32_t opt_words[4],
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
    if (!hpm_nor_ready) {
        if (rom_xpi_nor_auto_config(HPM_XPI0, &hpm_nor_cfg, &opt) != status_success) {
            restore_global_irq(mstatus);
            return false;
        }
        hpm_nor_ready = true;
    }
    const hpm_stat_t status = erase_bytes
                                  ? rom_xpi_nor_erase(HPM_XPI0,
                                                      xpi_xfer_channel_auto,
                                                      &hpm_nor_cfg,
                                                      flash_offset,
                                                      erase_bytes)
                                  : rom_xpi_nor_program(HPM_XPI0,
                                                        xpi_xfer_channel_auto,
                                                        &hpm_nor_cfg,
                                                        words,
                                                        flash_offset,
                                                        program_bytes);
    restore_global_irq(mstatus);
    return status == status_success;
}

static bool hpm_flash_write(uint32_t address, uint32_t erase_bytes, const uint32_t words[8]) {
    const uint32_t opt_words[4] = {
        hpm_flash_option[0],
        hpm_flash_option[1],
        hpm_flash_option[2],
        hpm_flash_option[3],
    };
    platform_watchdog_feed();
    const bool ok = hpm_xpi_write_ram(opt_words,
                                      address - HPM_XPI0_FLASH_BASE,
                                      erase_bytes,
                                      words,
                                      erase_bytes ? 0u : 32u);
    hpm_invalidate_dcache(address, erase_bytes ? erase_bytes : 32u);
    platform_watchdog_feed();
    if (hpm_resume_control)
        hpm_resume_control();
    return ok;
}

static bool hpm_read_flash(void *ctx, uint32_t offset, void *destination, size_t size) {
    if (hpm_erase_result == 0 || !hpm_range(ctx, offset, size))
        return false;
    if (size)
        memcpy(destination,
               (const void *)(uintptr_t)(hpm_region((unsigned)(uintptr_t)ctx).address + offset),
               size);
    return true;
}

static bool hpm_backup_region(void *ctx, unsigned index, BackupFlashRegion *usage) {
    (void)ctx;
    if (index >= 3u || !usage)
        return false;
    *usage = hpm_region(index);
    if (!usage->capacity_bytes)
        return true;
    if (index == 0u || !hpm_sector_range(usage->address, usage->capacity_bytes)) {
        usage->written_bytes = UINT32_MAX;
        return true;
    }
    for (uint32_t offset = 0; offset < usage->capacity_bytes; offset += 32u) {
        const uint8_t *word = (const uint8_t *)(uintptr_t)(usage->address + offset);
        for (unsigned i = 0; i < 32u; ++i) {
            if (word[i] != 255u) {
                usage->written_bytes += 32u;
                break;
            }
        }
    }
    return true;
}

static bool hpm_program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    if (!hpm_range(ctx, offset, 32u) || (offset % 32u) != 0u || hpm_erase_result == 0)
        return false;
    uint32_t aligned[8];
    memcpy(aligned, word, sizeof(aligned));
    return hpm_flash_write(hpm_region((unsigned)(uintptr_t)ctx).address + offset, 0u, aligned);
}

static bool hpm_erase(void *ctx, unsigned sector) {
    const BackupFlashRegion selected = hpm_region((unsigned)(uintptr_t)ctx);
    if (sector != 0u || !hpm_sector_range(selected.address, selected.capacity_bytes) ||
        hpm_erase_result == 0)
        return false;
    for (uint32_t offset = 0; offset < selected.capacity_bytes; offset += HPM_XPI0_SECTOR_BYTES) {
        if (!hpm_flash_write(selected.address + offset, HPM_XPI0_SECTOR_BYTES, NULL)) {
            hpm_erase_result = -1;
            return false;
        }
    }
    hpm_erase_result = 1;
    return true;
}

static int hpm_poll(void *ctx) {
    (void)ctx;
    return hpm_erase_result;
}

static bool hpm_select_region(void *ctx, unsigned index, ParameterStorage *storage) {
    (void)ctx;
    const BackupFlashRegion selected = hpm_region(index);
    if (!storage || index >= 3u || !hpm_sector_range(selected.address, selected.capacity_bytes))
        return false;
    const uint32_t slot_bytes = selected.capacity_bytes % PARAMETER_SLOT_BYTES == 0
                                    ? PARAMETER_SLOT_BYTES
                                    : HPM_XPI0_SECTOR_BYTES;
    *storage = (ParameterStorage){
        .context = (void *)(uintptr_t)index,
        .capacity_bytes = selected.capacity_bytes,
        .slot_bytes = slot_bytes,
        .read = hpm_read_flash,
        .program = hpm_program,
        .erase = hpm_erase,
        .poll = hpm_poll,
        .backup_region = index == 0u ? hpm_backup_region : NULL,
        .select_region = hpm_select_region,
    };
    return true;
}

ParameterStorage parameter_flash_storage(void (*resume)(void)) {
    hpm_resume_control = resume;
    hpm_erase_result = 1;
    ParameterStorage storage = {
        .backup_region = hpm_backup_region,
        .select_region = hpm_select_region,
    };
    (void)hpm_select_region(NULL, 0u, &storage);
    return storage;
}

bool parameter_flash_nmi(void) {
    return false;
}

bool parameter_flash_fault(uint32_t *frame) {
    (void)frame;
    return false;
}
