#include "core_entry.h"
#include "stm32h7xx_hal.h"

void NMI_Handler(void) {
    if (!project_core_entry.recover(0))
        core_entry_halt();
}

__attribute__((used)) void stm32_hard_fault_frame(uint32_t *frame) {
    if (!project_core_entry.recover(frame))
        core_entry_halt();
}

__attribute__((naked)) void HardFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n b "
                   "stm32_hard_fault_frame");
}

void MemManage_Handler(void) {
    core_entry_halt();
}

__attribute__((naked)) void BusFault_Handler(void) {
    __asm volatile("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n b "
                   "stm32_hard_fault_frame");
}

void UsageFault_Handler(void) {
    core_entry_halt();
}
