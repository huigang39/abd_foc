#include "neo_shared_memory.h"
#include "stm32h7xx_hal.h"
#include <string.h>

void neo_shared_memory_start(void) {
    HAL_RCC_MCOConfig(RCC_MCO2, RCC_MCO2SOURCE_HSE, RCC_MCODIV_1);
    volatile uint32_t *memory = (volatile uint32_t *)0x38000000u;
    const uint32_t uid[] = {HAL_GetUIDw0(), HAL_GetUIDw1(), HAL_GetUIDw2()};
    for (unsigned i = 0; i < 3; ++i) {
        memory[0x20u / 4u + i] = uid[i];
        memory[0x4c00u / 4u + i] = uid[i];
    }
    memory[0x2cu / 4u] = memory[0x4c0cu / 4u] = uid[0] + uid[1] + uid[2];
    memory[0x80u / 4u] = memory[0x4d00u / 4u] = 0x00010000u;
    const char version[] = "ABD-FOC CM7 shared-memory v1";
    for (unsigned i = 0; i < sizeof(version); ++i) {
        ((volatile char *)memory)[0x84u + i] = version[i];
        ((volatile char *)memory)[0x4d04u + i] = version[i];
    }
    __HAL_RCC_HSEM_CLK_ENABLE();
    __DSB();
    (void)HSEM->RLR[0];
    __DSB();
}
