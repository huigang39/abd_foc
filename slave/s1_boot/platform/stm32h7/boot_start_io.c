#include "boot_start.h"
#include "boot_park.h"
#include "boot_flash_io.h"
#include "stm32h7xx_hal.h"

static unsigned current_core(void) {
    return __CORTEX_M == 7U ? 1u : 2u;
}

bool boot_start_io_initialize(void) {
    const uint32_t mask = __get_PRIMASK();
    __disable_irq();
#if __CORTEX_M == 7U
    SCB_DisableICache();
    if (SCB->CCR & SCB_CCR_DC_Msk)
        SCB_DisableDCache();
    else
        SCB_InvalidateDCache();
#endif
    ARM_MPU_Disable();
    RCC->AHB2ENR |= RCC_AHB2ENR_D2SRAM1EN | RCC_AHB2ENR_D2SRAM2EN | RCC_AHB2ENR_D2SRAM3EN;
    RCC->APB4ENR |= RCC_APB4ENR_SYSCFGEN;
    (void)RCC->APB4ENR;
    __DSB();
    __ISB();
    const bool initialized = boot_flash_io_initialize();
    __set_PRIMASK(mask);
    return initialized;
}

bool boot_start_io_peer_held(unsigned core) {
    if ((core != 1 && core != 2) || core == current_core())
        return false;
    const uint32_t option = core == 1 ? SYSCFG_UR1_BCM7 : SYSCFG_UR1_BCM4;
    const uint32_t enabled = core == 1 ? RCC_GCR_BOOT_C1 : RCC_GCR_BOOT_C2;
    return !(SYSCFG->UR1 & option) && !(RCC->GCR & enabled);
}

bool boot_start_io_release_peer(unsigned core, uint32_t vector) {
    if (!boot_start_io_peer_held(core) || vector % 65536 || !boot_flash_io_contains(vector, 65536))
        return false;
    if (core == 1) {
        MODIFY_REG(SYSCFG->UR2, SYSCFG_UR2_BCM7_ADD0, (vector >> 16) << SYSCFG_UR2_BCM7_ADD0_Pos);
        MODIFY_REG(SYSCFG->UR3, SYSCFG_UR3_BCM7_ADD1, vector >> 16);
        if (((SYSCFG->UR2 & SYSCFG_UR2_BCM7_ADD0) >> SYSCFG_UR2_BCM7_ADD0_Pos) != vector >> 16 ||
            (SYSCFG->UR3 & SYSCFG_UR3_BCM7_ADD1) != vector >> 16)
            return false;
    } else {
        MODIFY_REG(SYSCFG->UR3, SYSCFG_UR3_BCM4_ADD0, (vector >> 16) << SYSCFG_UR3_BCM4_ADD0_Pos);
        MODIFY_REG(SYSCFG->UR4, SYSCFG_UR4_BCM4_ADD1, vector >> 16);
        if (((SYSCFG->UR3 & SYSCFG_UR3_BCM4_ADD0) >> SYSCFG_UR3_BCM4_ADD0_Pos) != vector >> 16 ||
            (SYSCFG->UR4 & SYSCFG_UR4_BCM4_ADD1) != vector >> 16)
            return false;
    }
    __DSB();
    RCC->GCR |= core == 1 ? RCC_GCR_BOOT_C1 : RCC_GCR_BOOT_C2;
    __DSB();
    __SEV();
    return !boot_start_io_peer_held(core);
}

__attribute__((naked, noinline, noreturn)) static void enter_application(uint32_t stack
                                                                         __attribute__((unused)),
                                                                         uint32_t address
                                                                         __attribute__((unused))) {
    __asm volatile("movs r2, #0\n"
                   "msr control, r2\n"
                   "msr basepri, r2\n"
                   "msr faultmask, r2\n"
                   "msr psp, r2\n"
                   "msr msp, r0\n"
                   "dsb\n"
                   "isb\n"
                   "adr r3, 1f\n"
                   "orr r3, r3, #1\n"
                   "mov lr, r3\n"
                   "cpsie i\n"
                   "bx r1\n"
                   "1: cpsid i\n"
                   "ldr r0, =0xe000ed0c\n"
                   "ldr r1, =0x05fa0004\n"
                   "str r1, [r0]\n"
                   "dsb\n"
                   "2: b 2b");
}

bool boot_start_io_enter(const BootStartEntry *entry) {
    if (!entry || entry->core != current_core() || __get_IPSR() ||
        (FPU->FPCCR & FPU_FPCCR_LSPACT_Msk))
        return false;
    uint32_t words[2];
    BootStartEntry validated;
    if (!boot_flash_io_read(entry->vector, words, sizeof(words)) ||
        !boot_start_validate_entry(
            entry->core, entry->vector, entry->image_bytes, words, &validated) ||
        entry->stack != validated.stack || entry->entry != validated.entry)
        return false;
    const uint32_t stack = validated.stack;
    const uint32_t address = validated.entry;
    __disable_irq();
    SysTick->CTRL = 0;
    SysTick->LOAD = 0;
    SysTick->VAL = 0;
    const unsigned banks = (SCnSCB->ICTR & SCnSCB_ICTR_INTLINESNUM_Msk) + 1u;
    for (unsigned i = 0; i < banks && i < 8; ++i) {
        NVIC->ICER[i] = UINT32_MAX;
        NVIC->ICPR[i] = UINT32_MAX;
    }
    SCB->ICSR = SCB_ICSR_PENDSTCLR_Msk | SCB_ICSR_PENDSVCLR_Msk;
#if __CORTEX_M == 7U
    SCB_DisableICache();
    if (SCB->CCR & SCB_CCR_DC_Msk)
        SCB_DisableDCache();
#endif
    ARM_MPU_Disable();
    FPU->FPCCR = FPU_FPCCR_ASPEN_Msk | FPU_FPCCR_LSPEN_Msk;
    SCB->VTOR = validated.vector;
    __DSB();
    __ISB();
    enter_application(stack, address);
    return false;
}

void boot_park_io_notify(void) {
    __DSB();
    __SEV();
}

__attribute__((section(".ramfunc"), noinline)) static void
wait_for_entry(BootParkShared *shared, uint32_t owner, BootStartEntry *entry) {
    const uint32_t ticket = atomic_load_explicit(&shared->ticket, memory_order_acquire);
    if (!ticket || atomic_load_explicit(&shared->tag, memory_order_acquire) != BOOT_PARK_TAG ||
        atomic_load_explicit(&shared->owner, memory_order_acquire) != owner ||
        atomic_load_explicit(&shared->command, memory_order_acquire) != BOOT_PARK_WAIT) {
        atomic_store_explicit(&shared->peer_state, BOOT_PARK_FAILED, memory_order_release);
        for (;;)
            __WFE();
    }
    atomic_store_explicit(&shared->peer_ticket, ticket, memory_order_release);
    atomic_store_explicit(&shared->peer_state, BOOT_PARK_READY, memory_order_release);
    __DSB();
    for (;;) {
        if (atomic_load_explicit(&shared->ticket, memory_order_acquire) != ticket ||
            atomic_load_explicit(&shared->owner, memory_order_acquire) != owner ||
            atomic_load_explicit(&shared->tag, memory_order_acquire) != BOOT_PARK_TAG ||
            atomic_load_explicit(&shared->command, memory_order_acquire) == BOOT_PARK_ABORT) {
            atomic_store_explicit(&shared->peer_state, BOOT_PARK_FAILED, memory_order_release);
            for (;;)
                __WFE();
        }
        if (atomic_load_explicit(&shared->command, memory_order_acquire) == BOOT_PARK_RELEASE) {
            entry->core = shared->entry.core;
            entry->vector = shared->entry.vector;
            entry->stack = shared->entry.stack;
            entry->entry = shared->entry.entry;
            entry->image_bytes = shared->entry.image_bytes;
            atomic_store_explicit(&shared->peer_state, BOOT_PARK_LEAVING, memory_order_release);
            __DSB();
            return;
        }
        __WFE();
    }
}

_Noreturn void boot_park_io_wait(BootParkShared *shared, const BootConfiguration *configuration) {
    __disable_irq();
    BootStartPlan plan;
    BootRegion application = {0};
    const unsigned core = current_core();
    if (!shared || (uintptr_t)shared % _Alignof(BootParkShared) ||
        !boot_start_plan(configuration, &plan) || core != plan.peer || !boot_start_io_initialize())
        for (;;)
            __WFE();
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (configuration->applications[i].core == core)
            application = configuration->applications[i].region;
    BootStartEntry entry;
    wait_for_entry(shared, plan.coordinator, &entry);
    if (entry.core == core && entry.vector == application.address &&
        entry.image_bytes <= application.bytes)
        (void)boot_start_io_enter(&entry);
    atomic_store_explicit(&shared->peer_state, BOOT_PARK_FAILED, memory_order_release);
    for (;;)
        __WFE();
}
