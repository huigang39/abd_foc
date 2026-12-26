#include "stm32h7xx_hal.h"

uint32_t SystemCoreClock = 64000000u;
uint32_t SystemD2Clock = 64000000u;
const uint8_t D1CorePrescTable[16] = {0, 0, 0, 0, 1, 2, 3, 4, 1, 2, 3, 4, 6, 7, 8, 9};

void ExitRun0Mode(void) {
    RCC->AHB2ENR |= RCC_AHB2ENR_D2SRAM1EN | RCC_AHB2ENR_D2SRAM2EN | RCC_AHB2ENR_D2SRAM3EN;
    (void)RCC->AHB2ENR;
    __DSB();
    __ISB();
}

void SystemInit(void) {
    SCB->CPACR |= 15u << 20;
#if defined(__ARMCC_VERSION)
    extern const uint32_t __Vectors[];
    SCB->VTOR = (uint32_t)(uintptr_t)__Vectors;
#else
    extern const uint32_t g_pfnVectors[];
    SCB->VTOR = (uint32_t)(uintptr_t)g_pfnVectors;
#endif
    __DSB();
    __ISB();
}

void SystemCoreClockUpdate(void) {
    (void)HAL_RCC_GetHCLKFreq();
}
