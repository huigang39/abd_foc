#include "platform_startup.h"
#include "stm32h7xx_hal.h"
#define PLATFORM_TIMEBASE TIM5
static void platform_timebase_clock_enable(void) {
    __HAL_RCC_TIM5_CLK_ENABLE();
}

static bool platform_timebase_clock_enabled(void) {
    return __HAL_RCC_TIM5_IS_CLK_ENABLED() != 0U;
}

extern bool memory_init(void);
static bool prepared;

static bool clocks_init(void) {
    if (HAL_PWREx_ConfigSupply(PWR_DIRECT_SMPS_SUPPLY) != HAL_OK)
        return false;
    __HAL_PWR_VOLTAGESCALING_CONFIG(PWR_REGULATOR_VOLTAGE_SCALE1);
    uint32_t started = HAL_GetTick();
    while (!__HAL_PWR_GET_FLAG(PWR_FLAG_VOSRDY))
        if ((uint32_t)(HAL_GetTick() - started) > 100U)
            return false;
    RCC_OscInitTypeDef oscillator = {0};
    oscillator.OscillatorType = RCC_OSCILLATORTYPE_HSE;
    oscillator.HSEState = RCC_HSE_ON;
    oscillator.PLL.PLLState = RCC_PLL_ON;
    oscillator.PLL.PLLSource = RCC_PLLSOURCE_HSE;
    oscillator.PLL.PLLM = 5;
    oscillator.PLL.PLLN = 160;
    oscillator.PLL.PLLP = 2;
    oscillator.PLL.PLLQ = 4;
    oscillator.PLL.PLLR = 2;
    oscillator.PLL.PLLRGE = RCC_PLL1VCIRANGE_2;
    oscillator.PLL.PLLVCOSEL = RCC_PLL1VCOWIDE;
    if (HAL_RCC_OscConfig(&oscillator) != HAL_OK)
        return false;
    RCC_ClkInitTypeDef clock = {0};
    clock.ClockType = RCC_CLOCKTYPE_SYSCLK | RCC_CLOCKTYPE_HCLK | RCC_CLOCKTYPE_D1PCLK1 |
                      RCC_CLOCKTYPE_PCLK1 | RCC_CLOCKTYPE_PCLK2 | RCC_CLOCKTYPE_D3PCLK1;
    clock.SYSCLKSource = RCC_SYSCLKSOURCE_PLLCLK;
    clock.SYSCLKDivider = RCC_SYSCLK_DIV1;
    clock.AHBCLKDivider = RCC_HCLK_DIV2;
    clock.APB3CLKDivider = RCC_APB3_DIV2;
    clock.APB1CLKDivider = RCC_APB1_DIV2;
    clock.APB2CLKDivider = RCC_APB2_DIV2;
    clock.APB4CLKDivider = RCC_APB4_DIV2;
    if (HAL_RCC_ClockConfig(&clock, FLASH_LATENCY_4) != HAL_OK)
        return false;
    RCC_PeriphCLKInitTypeDef peripheral = {0};
    peripheral.PeriphClockSelection = RCC_PERIPHCLK_ADC | RCC_PERIPHCLK_USART2;
    peripheral.PLL2.PLL2M = 5;
    peripheral.PLL2.PLL2N = 80;
    peripheral.PLL2.PLL2P = 8;
    peripheral.PLL2.PLL2Q = 8;
    peripheral.PLL2.PLL2R = 8;
    peripheral.PLL2.PLL2RGE = RCC_PLL2VCIRANGE_2;
    peripheral.PLL2.PLL2VCOSEL = RCC_PLL2VCOWIDE;
    peripheral.AdcClockSelection = RCC_ADCCLKSOURCE_PLL2;
    peripheral.Usart234578ClockSelection = RCC_USART234578CLKSOURCE_D2PCLK1;
    if (HAL_RCCEx_PeriphCLKConfig(&peripheral) != HAL_OK)
        return false;
    __HAL_RCC_HRTIM1_CONFIG(RCC_HRTIM1CLK_TIMCLK);
    return HAL_RCC_GetSysClockFreq() == 400000000U && HAL_RCC_GetHCLKFreq() == 200000000U &&
           HAL_RCC_GetPCLK1Freq() == 100000000U;
}

static bool clocks_ready(void) {
    return __HAL_RCC_GET_SYSCLK_SOURCE() == RCC_SYSCLKSOURCE_STATUS_PLLCLK &&
           HAL_RCC_GetSysClockFreq() == 400000000U && HAL_RCC_GetHCLKFreq() == 200000000U &&
           HAL_RCC_GetPCLK1Freq() == 100000000U;
}

bool platform_startup(bool initialize_clocks) {
    const bool clock_ready = clocks_ready();
    const bool timer_ready = platform_timebase_clock_enabled() &&
                             (PLATFORM_TIMEBASE->CR1 & TIM_CR1_CEN) != 0U &&
                             PLATFORM_TIMEBASE->PSC == 199U && PLATFORM_TIMEBASE->ARR == UINT32_MAX;
    if (prepared)
        return clock_ready && timer_ready;
    if (!initialize_clocks && (!clock_ready || !timer_ready))
        return false;
    if (!memory_init())
        return false;
    SystemCoreClockUpdate();
    if (HAL_Init() != HAL_OK || (initialize_clocks && !clock_ready && !clocks_init()))
        return false;
    if (initialize_clocks && (!clock_ready || !timer_ready)) {
        platform_timebase_clock_enable();
        PLATFORM_TIMEBASE->CR1 = 0;
        PLATFORM_TIMEBASE->PSC = 199U;
        PLATFORM_TIMEBASE->ARR = UINT32_MAX;
        PLATFORM_TIMEBASE->EGR = TIM_EGR_UG;
        PLATFORM_TIMEBASE->SR = 0;
        PLATFORM_TIMEBASE->CR1 = TIM_CR1_CEN;
    }
    __DSB();
    prepared = clocks_ready();
    return prepared;
}

uint32_t platform_time_us(void) {
    return PLATFORM_TIMEBASE->CNT;
}

void SysTick_Handler(void) {
    HAL_IncTick();
}
