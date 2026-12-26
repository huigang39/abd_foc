#include "boot_flash.h"
#include "stm32h7xx_hal.h"
#include <stdint.h>

#if defined(__ARMCC_VERSION)
extern uint32_t boot_stack_top __asm("Image$$ARM_LIB_STACK$$ZI$$Limit");
#else
extern uint32_t boot_stack_top;
#endif
int main(void);
void Reset_Handler(void);
void NMI_Handler(void);
void HardFault_Handler(void);
void BusFault_Handler(void);

static _Noreturn void unexpected_exception(void) {
    __disable_irq();
    for (;;)
        __WFE();
}

__attribute__((section(".isr_vector"), used, aligned(1024)))
const uintptr_t boot_vectors[256] = {[0] = (uintptr_t)&boot_stack_top,
                                     [1] = (uintptr_t)Reset_Handler,
                                     [2] = (uintptr_t)NMI_Handler,
                                     [3] = (uintptr_t)HardFault_Handler,
                                     [4] = (uintptr_t)unexpected_exception,
                                     [5] = (uintptr_t)BusFault_Handler,
                                     [6 ... 255] = (uintptr_t)unexpected_exception};

uint32_t SystemCoreClock = 64000000u;

__attribute__((used)) static void read_fault(uint32_t *frame) {
    if (!boot_flash_fault(frame))
        unexpected_exception();
}

__attribute__((naked)) void HardFault_Handler(void) {
    __asm volatile("tst lr, #4\n"
                   "ite eq\n"
                   "mrseq r0, msp\n"
                   "mrsne r0, psp\n"
                   "b read_fault");
}

__attribute__((naked)) void BusFault_Handler(void) {
    __asm volatile("b HardFault_Handler");
}

void NMI_Handler(void) {
    if (!boot_flash_nmi())
        unexpected_exception();
}

__attribute__((used, noreturn)) static void reset_initialize(void) {
    SCB->CPACR |= (3u << 20) | (3u << 22);
    RCC->AHB2ENR |= RCC_AHB2ENR_D2SRAM1EN | RCC_AHB2ENR_D2SRAM2EN | RCC_AHB2ENR_D2SRAM3EN;
    RCC->APB4ENR |= RCC_APB4ENR_SYSCFGEN;
    (void)RCC->AHB2ENR;
    SCB->VTOR = (uint32_t)(uintptr_t)boot_vectors;
#if __CORTEX_M == 7U
    SCB->ITCMCR |= SCB_ITCMCR_EN_Msk | SCB_ITCMCR_RMW_Msk;
#endif
    __DSB();
    __ISB();
#if defined(__ARMCC_VERSION)
    extern void __main(void);
    __main();
#else
    extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[];
    extern uint32_t _siramfunc[], _sramfunc[], _eramfunc[];
    uint32_t *source = _sidata;
    for (uint32_t *destination = _sdata; destination < _edata;)
        *destination++ = *source++;
    for (uint32_t *destination = _sbss; destination < _ebss;)
        *destination++ = 0;
    source = _siramfunc;
    for (uint32_t *destination = _sramfunc; destination < _eramfunc;)
        *destination++ = *source++;
    (void)main();
#endif
    unexpected_exception();
}

__attribute__((naked)) void Reset_Handler(void) {
    __asm volatile("cpsid i\n b reset_initialize");
}
