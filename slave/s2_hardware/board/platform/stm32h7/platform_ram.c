#include "platform_ram.h"
#include "platform_startup.h"
#include "stm32h7xx.h"
#include <string.h>

void platform_ram_init(void) {
    static bool initialized;
    if (initialized)
        return;
#if __CORTEX_M == 7U
    SCB->ITCMCR |= SCB_ITCMCR_EN_Msk | SCB_ITCMCR_RMW_Msk;
    __DSB();
    __ISB();
#if !defined(__ARMCC_VERSION)
    extern uint8_t _siramfunc[], _sramfunc[], _eramfunc[];
    extern uint8_t _scold_ram[], _ecold_ram[];
    memcpy(_sramfunc, _siramfunc, (size_t)(_eramfunc - _sramfunc));
    memset(_scold_ram, 0, (size_t)(_ecold_ram - _scold_ram));
#endif
#endif
    __DSB();
    __ISB();
    initialized = true;
}

__attribute__((section(".ramfunc"), noinline)) int
platform_core_park(void *context,
                   CoreMaintenanceTransport *transport,
                   unsigned core,
                   uint32_t session,
                   uint32_t token) {
    (void)context;
    if (core > 1)
        return -1;
    const uint32_t interrupts = __get_PRIMASK();
    __disable_irq();
    atomic_store_explicit(&transport->ack_token[core], token, memory_order_relaxed);
    atomic_store_explicit(
        &transport->ack_phase[core], CORE_MAINTENANCE_PAUSE, memory_order_release);
    bool healthy = true;
    for (;;) {
        const uint32_t phase = atomic_load_explicit(&transport->phase, memory_order_acquire);
        const uint32_t deadline =
            atomic_load_explicit(&transport->deadline_us, memory_order_acquire);
        healthy = healthy &&
                  atomic_load_explicit(&transport->session, memory_order_acquire) == session &&
                  atomic_load_explicit(&transport->token, memory_order_acquire) == token &&
                  !atomic_load_explicit(&transport->fault[0], memory_order_acquire) &&
                  !atomic_load_explicit(&transport->fault[1], memory_order_acquire) &&
                  (phase == CORE_MAINTENANCE_PAUSE || phase == CORE_MAINTENANCE_RESUME) &&
                  (uint32_t)(PLATFORM_TIMEBASE->CNT - deadline) >= 0x80000000u;
        if (!healthy)
            atomic_store_explicit(&transport->fault[core], 1, memory_order_release);
        if ((!healthy || phase == CORE_MAINTENANCE_RESUME) &&
            !((FLASH->SR1 | FLASH->SR2) & (FLASH_SR_QW | FLASH_SR_BSY)))
            break;
        if (healthy)
            IWDG1->KR = 0xaaaau;
    }
    __DSB();
    __ISB();
    __set_PRIMASK(interrupts);
    return healthy ? 1 : -1;
}
