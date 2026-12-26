#include "shared_memory_port.h"
#include "stm32h7xx_hal.h"

SharedMemoryPort shared_memory_port_open(void) {
    HAL_RCC_MCOConfig(RCC_MCO2, RCC_MCO2SOURCE_HSE, RCC_MCODIV_1);
    return (SharedMemoryPort){.memory = (volatile uint8_t *)0x38000000u,
                              .uid = {HAL_GetUIDw0(), HAL_GetUIDw1(), HAL_GetUIDw2()},
                              .version = 0x00010000u,
                              .description = "ABD-FOC CM7 shared-memory v1"};
}

void shared_memory_port_start(void) {
    __HAL_RCC_HSEM_CLK_ENABLE();
    __DSB();
    (void)HSEM->RLR[0];
    __DSB();
}
