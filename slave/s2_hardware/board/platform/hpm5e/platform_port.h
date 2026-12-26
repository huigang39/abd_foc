#ifndef PLATFORM_PORT_H
#define PLATFORM_PORT_H

#include "hpm_soc.h"
#include "hpm_mchtmr_drv.h"
#include "riscv/riscv_core.h"
#define PLATFORM_IMAGE_ADDRESS 0x80000000u
#if !defined(COLD_ITCM_UNIT)
#define PLATFORM_RAMFUNC __attribute__((section(".fast")))
#else
#define PLATFORM_RAMFUNC
#endif

static inline void platform_counter_start(void) {
}

static inline uint32_t platform_counter_read(void) {
    return (uint32_t)read_csr(CSR_MCYCLE);
}

static inline uint32_t platform_counter_hz(void) {
    return platform_clock_hz();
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
