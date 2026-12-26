#include "stm32h745xx.h"

void SystemInit(void) {
    SCB->VTOR = 0x08100000u;
}

void ExitRun0Mode(void) {
}

int main(void) {
    __disable_irq();
    SCB->VTOR = 0x08100000u;
    __DSB();
    __ISB();
    for (;;)
        __WFI();
}
