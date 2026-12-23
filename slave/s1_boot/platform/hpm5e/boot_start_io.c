#include "boot_start.h"
#include "boot_flash_io.h"
#include "hpm_interrupt.h"
#include "hpm_l1c_drv.h"
#include "hpm_pmp_drv.h"
#include "hpm_soc.h"

bool boot_start_io_initialize(void) {
    disable_global_irq(CSR_MSTATUS_MIE_MASK);
    write_csr(CSR_MIE, 0u);
    disable_irq_from_intc();
    if (l1c_dc_is_enabled()) {
        l1c_dc_writeback_all();
        l1c_dc_disable();
    }
    l1c_dc_invalidate_all();
    const pma_attr_t region = {
        .pma_cfg.val = PMA_CFG(ADDR_MATCH_NAPOT, MEM_TYPE_MEM_NON_CACHE_NON_BUF, AMO_EN),
        .pma_addr = PMA_NAPOT_ADDR(0xF0200000u, 32u * 1024u),
    };
    if (pma_config_attributes(&region, 1u) != status_success)
        return false;
    __asm volatile("fence iorw, iorw" ::: "memory");
    l1c_fence_i();
    return boot_flash_io_initialize();
}

__attribute__((section(".fast"), noinline, noreturn)) static void
enter_application(uint32_t entry) {
    disable_global_irq(CSR_MSTATUS_MIE_MASK);
    write_csr(CSR_MIE, 0u);
    disable_irq_from_intc();
    intc_m_set_threshold(0u);
    for (uint32_t irq = 0u; irq < 128u; ++irq)
        intc_m_complete_irq(irq);
    for (uint32_t i = 0u; i < 4u; ++i)
        *(volatile uint32_t *)(HPM_PLIC_BASE + HPM_PLIC_ENABLE_OFFSET + (i << 2)) = 0u;
    if (l1c_dc_is_enabled()) {
        l1c_dc_writeback_all();
        l1c_dc_disable();
    }
    l1c_dc_invalidate_all();
    l1c_fence_i();
    if (l1c_ic_is_enabled())
        l1c_ic_disable();
    __asm volatile("fence iorw, iorw\n"
                   "fence.i\n"
                   "jr %0\n"
                   "1: j 1b"
                   :
                   : "r"(entry)
                   : "memory");
    __builtin_unreachable();
}

bool boot_start_io_enter(const BootStartEntry *entry) {
    if (!entry || entry->core != boot_flash_io_core())
        return false;
    uint8_t header[BOOT_HPM_HEADER_BYTES];
    BootStartEntry validated = {0};
    if (!boot_flash_io_read(entry->base, header, sizeof(header)) ||
        !boot_start_validate_entry(entry->core,
                                   entry->base,
                                   entry->region_bytes,
                                   entry->image_bytes,
                                   header,
                                   &validated) ||
        validated.entry != entry->entry)
        return false;
    enter_application(validated.entry);
    return false;
}
