#include "hpm_l1c_drv.h"
#include "hpm_pmp_drv.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef uint32_t __attribute__((__may_alias__)) u32_alias;

__attribute__((used, optimize("O2", "no-tree-loop-distribute-patterns"))) void *
__wrap_memset(void *dest, int c, size_t n) {
    uint8_t *d = (uint8_t *)dest;
    const uint8_t b = (uint8_t)c;
    while (n && ((uintptr_t)d & 3u)) {
        *d++ = b;
        --n;
    }
    if (n >= 4u) {
        uint32_t w = (uint32_t)b;
        w |= w << 8;
        w |= w << 16;
        u32_alias *dw = (u32_alias *)d;
        while (n >= 16u) {
            dw[0] = w;
            dw[1] = w;
            dw[2] = w;
            dw[3] = w;
            dw += 4;
            n -= 16u;
        }
        while (n >= 4u) {
            *dw++ = w;
            n -= 4u;
        }
        d = (uint8_t *)dw;
    }
    while (n--) {
        *d++ = b;
    }
    return dest;
}

__attribute__((used, optimize("O2", "no-tree-loop-distribute-patterns"))) void *
__wrap_memcpy(void *dest, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dest;
    const uint8_t *s = (const uint8_t *)src;
    if (n >= 4u && (((uintptr_t)d ^ (uintptr_t)s) & 3u) == 0u) {
        while ((uintptr_t)d & 3u) {
            *d++ = *s++;
            --n;
        }
        u32_alias *dw = (u32_alias *)d;
        const u32_alias *sw = (const u32_alias *)s;
        while (n >= 16u) {
            const uint32_t w0 = sw[0], w1 = sw[1], w2 = sw[2], w3 = sw[3];
            dw[0] = w0;
            dw[1] = w1;
            dw[2] = w2;
            dw[3] = w3;
            sw += 4;
            dw += 4;
            n -= 16u;
        }
        while (n >= 4u) {
            *dw++ = *sw++;
            n -= 4u;
        }
        d = (uint8_t *)dw;
        s = (const uint8_t *)sw;
    }
    while (n--) {
        *d++ = *s++;
    }
    return dest;
}

__attribute__((used, optimize("O2", "no-tree-loop-distribute-patterns"))) void *
__wrap_memmove(void *dest, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dest;
    const uint8_t *s = (const uint8_t *)src;
    if ((uintptr_t)d <= (uintptr_t)s || (uintptr_t)d >= (uintptr_t)s + n)
        return __wrap_memcpy(dest, src, n);
    d += n;
    s += n;
    while (n--) {
        *--d = *--s;
    }
    return dest;
}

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
        {.pma_cfg.val = PMA_CFG(ADDR_MATCH_NAPOT, MEM_TYPE_MEM_WB_READ_WRITE_ALLOC, AMO_EN),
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
