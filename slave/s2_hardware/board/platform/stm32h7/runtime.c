#include "platform.h"
#include "stm32h7xx_hal.h"
static IWDG_HandleTypeDef watchdog;
extern void Reset_Handler(void);

uint32_t platform_entry(void) {
    return (uint32_t)(uintptr_t)Reset_Handler;
}

uint32_t platform_uid(uint8_t output[16]) {
    const uint32_t words[3] = {HAL_GetUIDw0(), HAL_GetUIDw1(), HAL_GetUIDw2()};
    for (unsigned i = 0u; i < 3u; ++i) {
        output[4u * i + 0u] = (uint8_t)(words[i] & 0xffu);
        output[4u * i + 1u] = (uint8_t)((words[i] >> 8) & 0xffu);
        output[4u * i + 2u] = (uint8_t)((words[i] >> 16) & 0xffu);
        output[4u * i + 3u] = (uint8_t)((words[i] >> 24) & 0xffu);
    }
    return 12u;
}

const void *platform_boot_handoff(void) {
    return (const void *)0;
}

uint32_t platform_clock_hz(void) {
    return SystemCoreClock;
}

bool platform_watchdog_start(void) {
    watchdog.Instance = IWDG1;
    watchdog.Init.Prescaler = IWDG_PRESCALER_32;
    watchdog.Init.Reload = 249;
    watchdog.Init.Window = IWDG_WINDOW_DISABLE;
    return HAL_IWDG_Init(&watchdog) == HAL_OK;
}

void platform_watchdog_feed(void) {
    (void)HAL_IWDG_Refresh(&watchdog);
}

#include "shared_memory.h"

volatile void *platform_shared_region(PlatformSharedRegion region) {
    return stm32_shared_region(region);
}
