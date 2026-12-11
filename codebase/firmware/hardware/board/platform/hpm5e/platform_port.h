#ifndef ABD_HARDWARE_BOARD_PLATFORM_HPM5E_PLATFORM_PORT_H
#define ABD_HARDWARE_BOARD_PLATFORM_HPM5E_PLATFORM_PORT_H

#include "hpm_soc.h"
#include "hpm_mchtmr_drv.h"
#include "riscv/riscv_core.h"
#define PLATFORM_IMAGE_ADDRESS 0x80000000u

static inline void platform_counter_start(void) {
}

static inline uint32_t platform_counter_read(void) {
    return (uint32_t)read_csr(CSR_MCYCLE);
}

static inline uint32_t platform_counter_hz(void) {
    return 480000000u;
}

static inline uint32_t platform_irq_save(void) {
    return read_clear_csr(CSR_MSTATUS, CSR_MSTATUS_MIE_MASK);
}

static inline void platform_irq_restore(uint32_t state) {
    if (state & CSR_MSTATUS_MIE_MASK)
        set_csr(CSR_MSTATUS, CSR_MSTATUS_MIE_MASK);
}

static inline void platform_fence(void) {
    __asm volatile("fence iorw, iorw" ::: "memory");
}

static inline void platform_wait_for_interrupt(void) {
    __asm volatile("wfi");
}

#endif
