#ifndef ABD_HARDWARE_BOARD_PLATFORM_PSC3_PLATFORM_PORT_H
#define ABD_HARDWARE_BOARD_PLATFORM_PSC3_PLATFORM_PORT_H

#include "cy_pdl.h"
#define PLATFORM_IMAGE_ADDRESS 0x32000000u

static inline void platform_counter_start(void) {
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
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
