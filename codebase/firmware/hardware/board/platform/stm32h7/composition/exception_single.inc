#include "board_protection.h"
#include "parameter_flash.h"
#include "stm32h7xx_hal.h"

void NMI_Handler(void) {
    if (!parameter_flash_nmi())
        board_emergency_stop();
}

__attribute__((used)) void stm32_hard_fault_frame(uint32_t *frame) {
    if (!parameter_flash_fault(frame))
        board_emergency_stop();
}

__attribute__((naked)) void HardFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n b "
                   "stm32_hard_fault_frame");
}

void MemManage_Handler(void) {
    board_emergency_stop();
}

void BusFault_Handler(void) {
    board_emergency_stop();
}

void UsageFault_Handler(void) {
    board_emergency_stop();
}
