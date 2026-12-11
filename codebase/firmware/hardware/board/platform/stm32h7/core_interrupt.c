#include "core_interrupt.h"
#include "stm32h7xx_hal.h"
#include <stdatomic.h>

typedef void (*CoreInterruptHandler)(void *);
static _Atomic(CoreInterruptHandler) callback;
static void *callback_context;
static uint32_t active_mask;

#if __CORTEX_M == 7U
#define CORE_INTERRUPT_IRQn HSEM1_IRQn
#define CORE_INTERRUPT_ENABLE HSEM->C1IER
#define CORE_INTERRUPT_CLEAR HSEM->C1ICR
#define CORE_INTERRUPT_STATUS HSEM->C1MISR
#else
#define CORE_INTERRUPT_IRQn HSEM2_IRQn
#define CORE_INTERRUPT_ENABLE HSEM->C2IER
#define CORE_INTERRUPT_CLEAR HSEM->C2ICR
#define CORE_INTERRUPT_STATUS HSEM->C2MISR
#endif

void core_interrupt_stop(void) {
    if (!active_mask)
        return;
    NVIC_DisableIRQ(CORE_INTERRUPT_IRQn);
    atomic_store_explicit(&callback, 0, memory_order_release);
    if (__HAL_RCC_HSEM_IS_CLK_ENABLED()) {
        CORE_INTERRUPT_ENABLE &= ~active_mask;
        CORE_INTERRUPT_CLEAR = active_mask;
    }
    active_mask = 0;
    NVIC_ClearPendingIRQ(CORE_INTERRUPT_IRQn);
    if (CORE_INTERRUPT_ENABLE)
        NVIC_EnableIRQ(CORE_INTERRUPT_IRQn);
    __DSB();
    __ISB();
}

bool core_interrupt_start(unsigned channel, void (*handler)(void *), void *context) {
    core_interrupt_stop();
    if (channel >= 32 || !handler)
        return false;
    __HAL_RCC_HSEM_CLK_ENABLE();
    if (CORE_INTERRUPT_ENABLE)
        return false;
    active_mask = 1u << channel;
    CORE_INTERRUPT_CLEAR = active_mask;
    callback_context = context;
    atomic_store_explicit(&callback, handler, memory_order_release);
    CORE_INTERRUPT_ENABLE |= active_mask;
    NVIC_SetPriority(CORE_INTERRUPT_IRQn, 0);
    NVIC_ClearPendingIRQ(CORE_INTERRUPT_IRQn);
    __DSB();
    NVIC_EnableIRQ(CORE_INTERRUPT_IRQn);
    return true;
}

bool core_interrupt_notify(unsigned channel) {
    if (channel >= 32)
        return false;
    __HAL_RCC_HSEM_CLK_ENABLE();
    __DMB();
    if (HSEM->RLR[channel] != (HSEM_CR_COREID_CURRENT | HSEM_RLR_LOCK))
        return false;
    HSEM->R[channel] = HSEM_CR_COREID_CURRENT;
    __DSB();
    return true;
}

static void dispatch(void) {
    const uint32_t pending = CORE_INTERRUPT_STATUS & active_mask;
    if (!pending)
        return;
    CORE_INTERRUPT_CLEAR = pending;
    __DMB();
    const CoreInterruptHandler handler = atomic_load_explicit(&callback, memory_order_acquire);
    if (handler)
        handler(callback_context);
    __DSB();
}

#if __CORTEX_M == 7U
void HSEM1_IRQHandler(void) {
    dispatch();
}
#else
void HSEM2_IRQHandler(void) {
    dispatch();
}
#endif
