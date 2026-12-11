#define PLATFORM_TIMEBASE TIM5
static void platform_timebase_clock_enable(void) {
    __HAL_RCC_TIM5_CLK_ENABLE();
}

static bool platform_timebase_clock_enabled(void) {
    return __HAL_RCC_TIM5_IS_CLK_ENABLED() != 0U;
}
