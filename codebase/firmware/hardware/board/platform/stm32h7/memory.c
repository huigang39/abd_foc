#include "board_policy.h"
#include "stm32h7xx.h"
#include <stdbool.h>

__attribute__((noinline, used)) bool memory_init(void) {
    const uint32_t interrupt_state = __get_PRIMASK();
    __disable_irq();
#if __CORTEX_M == 7U
    SCB_DisableICache();
    if ((SCB->CCR & SCB_CCR_DC_Msk) != 0U)
        SCB_DisableDCache();
    else
        SCB_InvalidateDCache();
#endif
    ARM_MPU_Disable();
    const uint32_t regions = (MPU->TYPE & MPU_TYPE_DREGION_Msk) >> MPU_TYPE_DREGION_Pos;
    if (regions < 3U) {
        __set_PRIMASK(interrupt_state);
        return false;
    }
    for (uint32_t index = 0; index < regions; ++index)
        ARM_MPU_ClrRegion(index);
    ARM_MPU_SetRegionEx(
        0U,
        0x30000000U,
        ARM_MPU_RASR(
            __CORTEX_M == 7U, ARM_MPU_AP_FULL, 1U, 1U, 0U, 0U, 0U, ARM_MPU_REGION_SIZE_256KB));
    ARM_MPU_SetRegionEx(
        1U,
        0x30040000U,
        ARM_MPU_RASR(1U, ARM_MPU_AP_FULL, 1U, 1U, 0U, 0U, 0U, ARM_MPU_REGION_SIZE_32KB));
    ARM_MPU_SetRegionEx(
        2U,
        0x38000000U,
        ARM_MPU_RASR(1U, ARM_MPU_AP_FULL, 1U, 1U, 0U, 0U, 0U, ARM_MPU_REGION_SIZE_64KB));
    ARM_MPU_Enable(MPU_CTRL_PRIVDEFENA_Msk);
#if __CORTEX_M == 7U
    if (BOARD_ICACHE)
        SCB_EnableICache();
    if (BOARD_DCACHE)
        SCB_EnableDCache();
#endif
    __DSB();
    __ISB();
    bool ready = (MPU->CTRL & MPU_CTRL_ENABLE_Msk) != 0U;
#if __CORTEX_M == 7U
    ready =
        ready && (SCB->CCR & (SCB_CCR_IC_Msk | SCB_CCR_DC_Msk)) ==
                     ((BOARD_ICACHE ? SCB_CCR_IC_Msk : 0U) | (BOARD_DCACHE ? SCB_CCR_DC_Msk : 0U));
#endif
    __set_PRIMASK(interrupt_state);
    return ready;
}
