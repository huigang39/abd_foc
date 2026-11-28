#include "hpm_l1c_drv.h"
#include "hpm_pmp_drv.h"
#include <stdbool.h>

/* ADC DMA buffers and both debugger mailboxes share AHB SRAM. Exclude the
 * entire aligned 32 KiB bank before enabling D-cache. AXI SRAM uses write-through
 * caching so live debugger reads also observe CPU-updated variables. */
__attribute__((noinline, used)) bool memory_init(void) {
  const uint32_t base = 0xF0200000u;
  const uint32_t size = 32u * 1024u;
  if (l1c_dc_is_enabled()) {
    l1c_dc_writeback_all();
    l1c_dc_disable();
  }
  l1c_dc_invalidate_all();
  const pma_attr_t regions[] = {
      {.pma_cfg.val = PMA_CFG(ADDR_MATCH_NAPOT, MEM_TYPE_MEM_NON_CACHE_NON_BUF, AMO_EN),
       .pma_addr = PMA_NAPOT_ADDR(base, size)},
      {.pma_cfg.val = PMA_CFG(ADDR_MATCH_NAPOT, MEM_TYPE_MEM_WT_READ_ALLOC, AMO_EN),
       .pma_addr = PMA_NAPOT_ADDR(0x01200000u, 256u * 1024u)},
  };
  if (pma_config_attributes(regions, 2) != status_success)
    return false;
  for (uint32_t i = 0; i < 2; ++i)
    if (read_pma_addr(i) != regions[i].pma_addr ||
        ((read_pma_cfg(0) >> (8u * i)) & 0xffu) != regions[i].pma_cfg.val)
      return false;
  __asm volatile("fence iorw, iorw" ::: "memory");
  l1c_ic_enable();
  l1c_dc_enable();
  l1c_fence_i();
  return l1c_ic_is_enabled() && l1c_dc_is_enabled();
}
