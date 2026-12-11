#include "core_entry.h"
#include "ethercat_platform.h"
#include "platform_startup.h"
#include "stm32h7xx_hal.h"

bool ethercat_platform_init(void) {
    return true;
}

uint32_t ethercat_platform_now_us(void) {
    return platform_time_us();
}

uint32_t ethercat_platform_now_ms(void) {
    return HAL_GetTick();
}

void ethercat_platform_flash_wait(void) {
}

_Noreturn void ethercat_platform_halt(void) {
    core_entry_halt();
}
