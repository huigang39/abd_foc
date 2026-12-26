#include "stm32h7xx_hal.h"
#include "ethercat_platform.h"
#include "platform_startup.h"
#include "shared_memory.h"
#include "ethercat_runtime_board_interface.inc"
extern _Noreturn void ethercat_application_fault(void);

#include "ethercat_runtime_core_init.inc"

bool ethercat_platform_init(void) {
#include "ethercat_runtime_clock_init.inc"
    return true;
}

uint32_t ethercat_platform_now_us(void) {
    return PLATFORM_TIMEBASE->CNT;
}

uint32_t ethercat_platform_now_ms(void) {
    return HAL_GetTick();
}

_Noreturn void ethercat_platform_halt(void) {
#include "ethercat_runtime_gate_shutdown.inc"
    __disable_irq();
    for (;;)
        __WFI();
}

#include "ethercat_runtime_fault_vectors.inc"
