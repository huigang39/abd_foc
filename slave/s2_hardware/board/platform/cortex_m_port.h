#ifndef CORTEX_M_PORT_H
#define CORTEX_M_PORT_H

#include <stdint.h>

static inline void platform_counter_start(void) {
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
#if defined(__CORTEX_M) && __CORTEX_M == 7U
    DWT->LAR = 0xC5ACCE55u;
#endif
    if (!(DWT->CTRL & DWT_CTRL_CYCCNTENA_Msk)) {
        DWT->CYCCNT = 0u;
        DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
    }
    __DSB();
    __ISB();
}

static inline uint32_t platform_counter_read(void) {
    return DWT->CYCCNT;
}

static inline uint32_t platform_counter_hz(void) {
    return SystemCoreClock;
}

static inline uint32_t platform_irq_save(void) {
    const uint32_t state = __get_PRIMASK();
    __disable_irq();
    return state;
}

static inline void platform_irq_restore(uint32_t state) {
    __set_PRIMASK(state);
}

static inline void platform_fence(void) {
    __DMB();
}

static inline void platform_wait_for_interrupt(void) {
    __WFI();
}

#endif
