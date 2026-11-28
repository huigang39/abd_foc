#ifndef ABD_PLATFORM_H
#define ABD_PLATFORM_H
#include <stdbool.h>
#include <stdint.h>
#if defined(__riscv)
#include "hpm_soc.h"
#include "riscv/riscv_core.h"
#define PLATFORM_IMAGE_ADDRESS 0x80000000u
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
#else
#include "stm32h7xx.h"
#define PLATFORM_IMAGE_ADDRESS 0x08000000u
static inline uint32_t platform_irq_save(void) {
  uint32_t state = __get_PRIMASK();
  __disable_irq();
  return state;
}
static inline void platform_irq_restore(uint32_t state) {
  __set_PRIMASK(state);
}
static inline void platform_fence(void) { __DMB(); }
#endif
uint32_t platform_entry(void);
uint32_t platform_clock_hz(void);
bool platform_watchdog_start(void);
void platform_watchdog_feed(void);
#endif
