#include "protection.h"
#include "peripherals.h"
#include "parameter_flash.h"
#include "stm32h7xx_hal.h"

void protection_stop(void) {
    __disable_irq();
    board_gate_off();
    for (;;)
        __WFI();
}
void NMI_Handler(void) { if (!parameter_flash_nmi()) protection_stop(); }
__attribute__((used)) void hard_fault_frame(uint32_t *frame, uint32_t exception_return) {
    if (!(exception_return & 16u)) frame+=18; /* extended FP exception frame */
    if (!parameter_flash_fault(frame)) protection_stop();
}
__attribute__((naked)) void HardFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n mov r1, lr\n b hard_fault_frame");
}
void MemManage_Handler(void) { protection_stop(); }
void BusFault_Handler(void) { protection_stop(); }
void UsageFault_Handler(void) { protection_stop(); }

