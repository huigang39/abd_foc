#include "board_protection.h"
#include "flash_storage.h"
#include "stm32h7xx_hal.h"

void NMI_Handler(void) {
    if (!flash_storage_nmi())
        board_emergency_stop();
}

__attribute__((used)) void stm32_hard_fault_frame(uint32_t *frame) {
    if (!flash_storage_fault(frame))
        board_emergency_stop();
}

__attribute__((naked)) void HardFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n b "
                   "stm32_hard_fault_frame");
}

void MemManage_Handler(void) {
    board_emergency_stop();
}

__attribute__((naked)) void BusFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n b "
                   "stm32_hard_fault_frame");
}

void UsageFault_Handler(void) {
    board_emergency_stop();
}
