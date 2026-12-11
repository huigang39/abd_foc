#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_PORT_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_PLATFORM_PORT_H

#include "stm32h7xx.h"
#define PLATFORM_IMAGE_ADDRESS 0x08000000u

static inline void platform_counter_start(void) {
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
}

static inline uint32_t platform_counter_read(void) {
    return DWT->CYCCNT;
}

static inline uint32_t platform_counter_hz(void) {
    return SystemCoreClock;
}

static inline uint32_t platform_irq_save(void) {
    uint32_t state = __get_PRIMASK();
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
