#include "board_policy.h"
#include "board_peripherals.h"
#include "hardware_runtime.h"
#include "gate_driver.h"
#include "gpio.h"
#include "platform.h"
#include "ntc.h"
#include "fault_bits.h"
#include "stm32h7xx_hal.h"
#include <math.h>
#include <stddef.h>

#define BOARD_TIMER_HZ 200000000U
#define BOARD_ADC_HZ 25000000U
#define BOARD_UART_HZ 100000000U
#include "platform_ram.h"
#include "platform_startup.h"
#define PWM_HIGH_OUTPUTS (HRTIM_OUTPUT_TA1 | HRTIM_OUTPUT_TB1 | HRTIM_OUTPUT_TC1)
#define PWM_LOW_OUTPUTS (HRTIM_OUTPUT_TA2 | HRTIM_OUTPUT_TB2 | HRTIM_OUTPUT_TC2)
#define PWM_OUTPUTS (PWM_HIGH_OUTPUTS | PWM_LOW_OUTPUTS)
#define PWM_TIMERS                                                                                 \
    (HRTIM_TIMERID_MASTER | HRTIM_TIMERID_TIMER_A | HRTIM_TIMERID_TIMER_B | HRTIM_TIMERID_TIMER_C)
#define PWM_UPDATE_DISABLE (HRTIM_CR1_TAUDIS | HRTIM_CR1_TBUDIS | HRTIM_CR1_TCUDIS)

static BoardConfig configuration;
static HRTIM_HandleTypeDef pwm;
static TIM_HandleTypeDef tim_pwm;
static ADC_HandleTypeDef adc[3];
static uint32_t period_ticks, half_period_ticks, adc_resolution, adc_full_scale;
static float adc_fraction_scale, adc_bus_scale, adc_terminal_scale;
static volatile uint32_t last_frame_us, sequence;
static volatile bool ready, running, gate_on;
static volatile uint8_t resync_frames;
static bool short_active, short_full;
static volatile uint32_t board_fault;
static volatile float temperatures[2];
static volatile uint32_t temperature_updated[2];
static volatile bool temperature_valid[2];
static bool temperature_pending[2];
static uint32_t temperature_started[2];

static bool sample_time(float cycles, uint32_t *value) {
    const float choices[] = {1.5f, 2.5f, 8.5f, 16.5f, 32.5f, 64.5f, 387.5f, 810.5f};
    const uint32_t values[] = {ADC_SAMPLETIME_1CYCLE_5,
                               ADC_SAMPLETIME_2CYCLES_5,
                               ADC_SAMPLETIME_8CYCLES_5,
                               ADC_SAMPLETIME_16CYCLES_5,
                               ADC_SAMPLETIME_32CYCLES_5,
                               ADC_SAMPLETIME_64CYCLES_5,
                               ADC_SAMPLETIME_387CYCLES_5,
                               ADC_SAMPLETIME_810CYCLES_5};
    for (size_t i = 0; i < sizeof(choices) / sizeof(choices[0]); ++i) {
        if (cycles == choices[i]) {
            *value = values[i];
            return true;
        }
    }
    return false;
}

static bool valid_sample_time(float cycles) {
    uint32_t value = 0;
    return sample_time(cycles, &value);
}

static TIM_TypeDef *pwm_tim_instance(uint32_t timer) {
    return timer == 1U ? TIM1 : timer == 8U ? TIM8 : NULL;
}

static uint32_t tim_deadtime_code(uint32_t ns) {
    const uint32_t ticks = (ns + 4U) / 5U;
    if (ticks <= 127U)
        return ticks;
    if (ticks <= 254U)
        return 0x80U | (((ticks + 1U) / 2U) - 64U);
    if (ticks <= 504U)
        return 0xC0U | (((ticks + 7U) / 8U) - 32U);
    const uint32_t step = (ticks + 15U) / 16U;
    return 0xE0U | (step > 63U ? 31U : step - 32U);
}

bool board_validate_config(const BoardConfig *config) {
    if (!config ||
        (config->pwm_timer != 0U && config->pwm_timer != 1U && config->pwm_timer != 8U) ||
        config->pwm_hz < 10000U || config->pwm_hz > 100000U || !config->adc_trigger_divider ||
        config->adc_trigger_divider > 10U ||
        config->pwm_hz > 40000U * config->adc_trigger_divider ||
        config->pwm_hz < 10000U * config->adc_trigger_divider ||
        (1000000U * config->adc_trigger_divider) % config->pwm_hz ||
        BOARD_TIMER_HZ % config->pwm_hz || config->adc_clock_hz != BOARD_ADC_HZ ||
        config->deadtime_ns == 0U || config->deadtime_ns > 2555U || config->deadtime_ns % 5U ||
        !isfinite(config->adc_reference_v) || config->adc_reference_v < 1.62f ||
        config->adc_reference_v > 3.6f || !isfinite(config->bus_voltage_scale) ||
        config->bus_voltage_scale <= 0.0f ||
        !isfinite(config->bus_voltage_scale * config->adc_reference_v) ||
        !board_duty_limits_valid(config) || !valid_sample_time(config->bus_sample_cycles))
        return false;
    for (unsigned i = 0; i < 3; ++i) {
        if (!valid_sample_time(config->phase_sample_cycles[i]) ||
            config->phase_sample_cycles[i] != config->phase_sample_cycles[0])
            return false;
    }
    for (unsigned i = 0; i < 2; ++i)
        if (config->temperature_models[i] > NTC_B3900_100K ||
            (config->temperature_models[i] &&
             (!valid_sample_time(config->temperature_sample_cycles[i]) ||
              !isfinite(config->temperature_divider_ohm[i]) ||
              config->temperature_divider_ohm[i] < 1.0f ||
              config->temperature_divider_ohm[i] > 1000000.0f)))
            return false;
    for (unsigned i = 0; i < 6; ++i) {
        if (i >= 4 && !config->temperature_models[i - 4])
            continue;
        if (config->adc_ports[i] < 1u || config->adc_ports[i] > 8u || config->adc_pins[i] > 15u ||
            config->adc_channels[i] >= 20u)
            return false;
    }
    if (config->adc_bits != 8U && config->adc_bits != 10U && config->adc_bits != 12U &&
        config->adc_bits != 14U && config->adc_bits != 16U)
        return false;
    const bool has_terminal = config->terminal_voltage_scale > 0.0f;
    if (!isfinite(config->terminal_voltage_scale) || config->terminal_voltage_scale < 0.0f ||
        (has_terminal && (!isfinite(config->terminal_voltage_scale * config->adc_reference_v) ||
                          !valid_sample_time(config->terminal_sample_cycles))))
        return false;
    if (has_terminal) {
        for (unsigned i = 0; i < 3; ++i) {
            if (config->terminal_adc_ports[i] < 1u || config->terminal_adc_ports[i] > 8u ||
                config->terminal_adc_pins[i] > 15u || config->terminal_adc_channels[i] >= 20u)
                return false;
        }
    }
    if (config->pwm_timer != 0U) {
        const uint32_t full = BOARD_TIMER_HZ / config->pwm_hz;
        if ((full & 1U) != 0U || full / 2U > 65535U)
            return false;
        for (unsigned i = 0; i < 6U; ++i) {
            if (config->pwm_ports[i] < 1U || config->pwm_ports[i] > 8U || config->pwm_pins[i] > 15U)
                return false;
        }
    }
    const float period_ns = 1.0e9f / (float)config->pwm_hz;
    if (!board_deadtime_fits(config))
        return false;
    const float terminal_cycles =
        has_terminal ? (config->terminal_sample_cycles + (float)config->adc_bits * 0.5f + 2.5f)
                     : 0.0f;
    const float sequence_ns = (config->phase_sample_cycles[0] + config->bus_sample_cycles +
                               terminal_cycles + (float)config->adc_bits + 5.0f) *
                              (1.0e9f / (float)BOARD_ADC_HZ);
    if (sequence_ns >= period_ns * 0.5f)
        return false;
    return true;
}

PLATFORM_RAMFUNC void board_gate_off(void) {
    gate_driver_set_enabled(false);
    if (__HAL_RCC_HRTIM1_IS_CLK_ENABLED()) {
        HRTIM1->sCommonRegs.ODISR = PWM_OUTPUTS;
        if (period_ticks) {
            for (unsigned i = 0; i < 3; ++i) {
                HRTIM1->sTimerxRegs[i].CMP1xR = period_ticks / 4U;
                HRTIM1->sTimerxRegs[i].CMP2xR = period_ticks - period_ticks / 4U;
            }
            HRTIM1->sCommonRegs.CR2 = HRTIM_CR2_TASWU | HRTIM_CR2_TBSWU | HRTIM_CR2_TCSWU;
        }
    }
    if (__HAL_RCC_TIM1_IS_CLK_ENABLED()) {
        TIM1->BDTR &= ~TIM_BDTR_MOE;
        if (half_period_ticks)
            TIM1->CCR1 = TIM1->CCR2 = TIM1->CCR3 = half_period_ticks / 2U;
    }
    if (__HAL_RCC_TIM8_IS_CLK_ENABLED()) {
        TIM8->BDTR &= ~TIM_BDTR_MOE;
        if (half_period_ticks)
            TIM8->CCR1 = TIM8->CCR2 = TIM8->CCR3 = half_period_ticks / 2U;
    }
    __DSB();
    gate_on = false;
}

static void pins_init(void) {
    __HAL_RCC_GPIOA_CLK_ENABLE();
    __HAL_RCC_GPIOC_CLK_ENABLE();
    __HAL_RCC_GPIOF_CLK_ENABLE();
    __HAL_RCC_SYSCFG_CLK_ENABLE();
    GPIO_TypeDef *const ports[] = {GPIOA, GPIOB, GPIOC, GPIOD, GPIOE, GPIOF, GPIOG, GPIOH};
    GPIO_InitTypeDef pin = {0};
    pin.Mode = GPIO_MODE_AF_PP;
    pin.Pull = GPIO_NOPULL;
    pin.Speed = GPIO_SPEED_FREQ_VERY_HIGH;
    if (configuration.pwm_timer == 0U) {
        pin.Pin = GPIO_PIN_6 | GPIO_PIN_7 | GPIO_PIN_8;
        pin.Alternate = GPIO_AF1_HRTIM1;
        HAL_GPIO_Init(GPIOC, &pin);
        pin.Pin = GPIO_PIN_8 | GPIO_PIN_9 | GPIO_PIN_10;
        pin.Alternate = GPIO_AF2_HRTIM1;
        HAL_GPIO_Init(GPIOA, &pin);
    } else {
        pin.Alternate = configuration.pwm_timer == 1U ? GPIO_AF1_TIM1 : GPIO_AF3_TIM8;
        for (unsigned i = 0; i < 6U; ++i) {
            const uint32_t port = configuration.pwm_ports[i] - 1U;
            RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << port;
            (void)RCC->AHB4ENR;
            pin.Pin = 1U << configuration.pwm_pins[i];
            HAL_GPIO_Init(ports[port], &pin);
        }
    }
    pin.Mode = GPIO_MODE_ANALOG;
    pin.Pull = GPIO_NOPULL;
    for (unsigned i = 0; i < 6; ++i) {
        if (i >= 4 && !configuration.temperature_models[i - 4])
            continue;
        const uint32_t port = configuration.adc_ports[i] - 1u;
        RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << port;
        (void)RCC->AHB4ENR;
        pin.Pin = 1u << configuration.adc_pins[i];
        HAL_GPIO_Init(ports[port], &pin);
    }
    if (configuration.terminal_voltage_scale > 0.0f) {
        for (unsigned i = 0; i < 3; ++i) {
            const uint32_t port = configuration.terminal_adc_ports[i] - 1u;
            RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << port;
            (void)RCC->AHB4ENR;
            pin.Pin = 1u << configuration.terminal_adc_pins[i];
            HAL_GPIO_Init(ports[port], &pin);
        }
    }
    HAL_SYSCFG_AnalogSwitchConfig(SYSCFG_SWITCH_PC2, SYSCFG_SWITCH_PC2_OPEN);
    HAL_SYSCFG_AnalogSwitchConfig(SYSCFG_SWITCH_PA0, SYSCFG_SWITCH_PA0_OPEN);
    HAL_SYSCFG_AnalogSwitchConfig(SYSCFG_SWITCH_PA1, SYSCFG_SWITCH_PA1_OPEN);
    HAL_SYSCFG_AnalogSwitchConfig(SYSCFG_SWITCH_PC3, SYSCFG_SWITCH_PC3_OPEN);
}

static bool tim_pwm_init(void) {
    TIM_TypeDef *const tim = pwm_tim_instance(configuration.pwm_timer);
    if (!tim)
        return false;
    if (configuration.pwm_timer == 1U)
        __HAL_RCC_TIM1_CLK_ENABLE();
    else
        __HAL_RCC_TIM8_CLK_ENABLE();
    tim->BDTR &= ~TIM_BDTR_MOE;
    tim->CR1 &= ~TIM_CR1_CEN;
    tim_pwm.Instance = tim;
    tim_pwm.Init.Prescaler = 0U;
    tim_pwm.Init.CounterMode = TIM_COUNTERMODE_CENTERALIGNED1;
    tim_pwm.Init.Period = half_period_ticks;
    tim_pwm.Init.ClockDivision = TIM_CLOCKDIVISION_DIV1;
    tim_pwm.Init.RepetitionCounter = 2U * configuration.adc_trigger_divider - 1U;
    tim_pwm.Init.AutoReloadPreload = TIM_AUTORELOAD_PRELOAD_ENABLE;
    if (HAL_TIM_PWM_Init(&tim_pwm) != HAL_OK)
        return false;
    TIM_MasterConfigTypeDef master = {0};
    master.MasterOutputTrigger = TIM_TRGO_UPDATE;
    master.MasterOutputTrigger2 = TIM_TRGO2_RESET;
    master.MasterSlaveMode = TIM_MASTERSLAVEMODE_DISABLE;
    if (HAL_TIMEx_MasterConfigSynchronization(&tim_pwm, &master) != HAL_OK)
        return false;
    TIM_OC_InitTypeDef oc = {0};
    oc.OCMode = TIM_OCMODE_PWM2;
    oc.Pulse = half_period_ticks / 2U;
    oc.OCPolarity = TIM_OCPOLARITY_HIGH;
    oc.OCNPolarity = TIM_OCNPOLARITY_HIGH;
    oc.OCFastMode = TIM_OCFAST_DISABLE;
    oc.OCIdleState = TIM_OCIDLESTATE_RESET;
    oc.OCNIdleState = TIM_OCNIDLESTATE_RESET;
    static const uint32_t channels[3] = {TIM_CHANNEL_1, TIM_CHANNEL_2, TIM_CHANNEL_3};
    for (unsigned i = 0; i < 3U; ++i) {
        if (HAL_TIM_PWM_ConfigChannel(&tim_pwm, &oc, channels[i]) != HAL_OK)
            return false;
        __HAL_TIM_ENABLE_OCxPRELOAD(&tim_pwm, channels[i]);
    }
    TIM_BreakDeadTimeConfigTypeDef bdt = {0};
    bdt.OffStateRunMode = TIM_OSSR_ENABLE;
    bdt.OffStateIDLEMode = TIM_OSSI_ENABLE;
    bdt.LockLevel = TIM_LOCKLEVEL_OFF;
    bdt.DeadTime = tim_deadtime_code(configuration.deadtime_ns);
    bdt.BreakState = TIM_BREAK_DISABLE;
    bdt.BreakPolarity = TIM_BREAKPOLARITY_HIGH;
    bdt.BreakFilter = 0U;
    bdt.Break2State = TIM_BREAK2_DISABLE;
    bdt.Break2Polarity = TIM_BREAK2POLARITY_HIGH;
    bdt.Break2Filter = 0U;
    bdt.AutomaticOutput = TIM_AUTOMATICOUTPUT_DISABLE;
    if (HAL_TIMEx_ConfigBreakDeadTime(&tim_pwm, &bdt) != HAL_OK)
        return false;
    tim->CCER |= TIM_CCER_CC1E | TIM_CCER_CC1NE | TIM_CCER_CC2E | TIM_CCER_CC2NE | TIM_CCER_CC3E |
                 TIM_CCER_CC3NE;
    tim->BDTR &= ~TIM_BDTR_MOE;
    tim->CNT = 0U;
    tim->EGR = TIM_EGR_UG;
    tim->SR = 0U;
    return true;
}

static bool pwm_init(void) {
    if (configuration.pwm_timer != 0U)
        return tim_pwm_init();
    __HAL_RCC_HRTIM1_CLK_ENABLE();
    pwm.Instance = HRTIM1;
    pwm.Init.HRTIMInterruptResquests = HRTIM_IT_NONE;
    pwm.Init.SyncOptions = HRTIM_SYNCOPTION_NONE;
    if (HAL_HRTIM_Init(&pwm) != HAL_OK)
        return false;
    HRTIM_TimeBaseCfgTypeDef base = {0};
    base.Period = period_ticks * configuration.adc_trigger_divider;
    base.PrescalerRatio = HRTIM_PRESCALERRATIO_DIV1;
    base.Mode = HRTIM_MODE_CONTINUOUS;
    HRTIM_TimerCfgTypeDef timer = {0};
    timer.PreloadEnable = HRTIM_PRELOAD_ENABLED;
    timer.UpdateGating = HRTIM_UPDATEGATING_INDEPENDENT;
    timer.RepetitionUpdate = HRTIM_UPDATEONREPETITION_ENABLED;
    if (HAL_HRTIM_TimeBaseConfig(&pwm, HRTIM_TIMERINDEX_MASTER, &base) != HAL_OK ||
        HAL_HRTIM_WaveformTimerConfig(&pwm, HRTIM_TIMERINDEX_MASTER, &timer) != HAL_OK)
        return false;
    HRTIM_CompareCfgTypeDef compare = {0};
    compare.CompareValue = (configuration.deadtime_ns + 200U) / 5U;
    if (HAL_HRTIM_WaveformCompareConfig(
            &pwm, HRTIM_TIMERINDEX_MASTER, HRTIM_COMPAREUNIT_1, &compare) != HAL_OK)
        return false;
    HRTIM_ADCTriggerCfgTypeDef trigger = {0};
    trigger.UpdateSource = HRTIM_ADCTRIGGERUPDATE_MASTER;
    trigger.Trigger = HRTIM_ADCTRIGGEREVENT24_MASTER_CMP1;
    if (HAL_HRTIM_ADCTriggerConfig(&pwm, HRTIM_ADCTRIGGER_2, &trigger) != HAL_OK)
        return false;
    base.Period = period_ticks;
    timer.DeadTimeInsertion = HRTIM_TIMDEADTIMEINSERTION_ENABLED;
    timer.ResetTrigger = HRTIM_TIMRESETTRIGGER_MASTER_PER;
    timer.ResetUpdate = HRTIM_TIMUPDATEONRESET_ENABLED;
    HRTIM_DeadTimeCfgTypeDef dead = {0};
    dead.Prescaler = HRTIM_TIMDEADTIME_PRESCALERRATIO_DIV1;
    dead.RisingValue = configuration.deadtime_ns / 5U;
    dead.FallingValue = dead.RisingValue;
    HRTIM_OutputCfgTypeDef output = {0};
    output.Polarity = HRTIM_OUTPUTPOLARITY_HIGH;
    output.SetSource = HRTIM_OUTPUTSET_TIMCMP1;
    output.ResetSource = HRTIM_OUTPUTRESET_TIMCMP2;
    output.IdleLevel = HRTIM_OUTPUTIDLELEVEL_INACTIVE;
    output.FaultLevel = HRTIM_OUTPUTFAULTLEVEL_INACTIVE;
    const uint32_t indices[] = {
        HRTIM_TIMERINDEX_TIMER_A, HRTIM_TIMERINDEX_TIMER_B, HRTIM_TIMERINDEX_TIMER_C};
    const uint32_t first[] = {HRTIM_OUTPUT_TA1, HRTIM_OUTPUT_TB1, HRTIM_OUTPUT_TC1};
    const uint32_t second[] = {HRTIM_OUTPUT_TA2, HRTIM_OUTPUT_TB2, HRTIM_OUTPUT_TC2};
    for (unsigned i = 0; i < 3; ++i) {
        if (HAL_HRTIM_TimeBaseConfig(&pwm, indices[i], &base) != HAL_OK ||
            HAL_HRTIM_WaveformTimerConfig(&pwm, indices[i], &timer) != HAL_OK ||
            HAL_HRTIM_DeadTimeConfig(&pwm, indices[i], &dead) != HAL_OK)
            return false;
        compare.CompareValue = period_ticks / 4U;
        if (HAL_HRTIM_WaveformCompareConfig(&pwm, indices[i], HRTIM_COMPAREUNIT_1, &compare) !=
            HAL_OK)
            return false;
        compare.CompareValue = period_ticks - period_ticks / 4U;
        if (HAL_HRTIM_WaveformCompareConfig(&pwm, indices[i], HRTIM_COMPAREUNIT_2, &compare) !=
                HAL_OK ||
            HAL_HRTIM_WaveformOutputConfig(&pwm, indices[i], first[i], &output) != HAL_OK)
            return false;
        HRTIM_OutputCfgTypeDef complementary = output;
        complementary.SetSource = HRTIM_OUTPUTSET_NONE;
        complementary.ResetSource = HRTIM_OUTPUTRESET_NONE;
        if (HAL_HRTIM_WaveformOutputConfig(&pwm, indices[i], second[i], &complementary) != HAL_OK)
            return false;
    }
    return HAL_HRTIM_SoftwareUpdate(&pwm, PWM_TIMERS) == HAL_OK;
}

static bool adc_init(void) {
    __HAL_RCC_ADC12_CLK_ENABLE();
    __HAL_RCC_ADC3_CLK_ENABLE();
    ADC_TypeDef *instances[] = {ADC1, ADC2, ADC3};
    static const uint32_t channels[] = {
        ADC_CHANNEL_0,  ADC_CHANNEL_1,  ADC_CHANNEL_2,  ADC_CHANNEL_3,  ADC_CHANNEL_4,
        ADC_CHANNEL_5,  ADC_CHANNEL_6,  ADC_CHANNEL_7,  ADC_CHANNEL_8,  ADC_CHANNEL_9,
        ADC_CHANNEL_10, ADC_CHANNEL_11, ADC_CHANNEL_12, ADC_CHANNEL_13, ADC_CHANNEL_14,
        ADC_CHANNEL_15, ADC_CHANNEL_16, ADC_CHANNEL_17, ADC_CHANNEL_18, ADC_CHANNEL_19};
    for (unsigned i = 0; i < 3; ++i) {
        adc[i].Instance = instances[i];

        adc[i].Init.ClockPrescaler =
            HAL_GetREVID() <= REV_ID_Y ? ADC_CLOCK_ASYNC_DIV2 : ADC_CLOCK_ASYNC_DIV1;
        adc[i].Init.Resolution = adc_resolution;
        adc[i].Init.ScanConvMode = ADC_SCAN_ENABLE;
        adc[i].Init.EOCSelection = ADC_EOC_SEQ_CONV;
        adc[i].Init.NbrOfConversion = 1;
        adc[i].Init.ExternalTrigConv = ADC_SOFTWARE_START;
        adc[i].Init.ExternalTrigConvEdge = ADC_EXTERNALTRIGCONVEDGE_NONE;
        adc[i].Init.ConversionDataManagement = ADC_CONVERSIONDATA_DR;
        adc[i].Init.Overrun = ADC_OVR_DATA_PRESERVED;
        if (HAL_ADC_Init(&adc[i]) != HAL_OK ||
            HAL_ADCEx_Calibration_Start(&adc[i], ADC_CALIB_OFFSET_LINEARITY, ADC_SINGLE_ENDED) !=
                HAL_OK)
            return false;
        if (i < 2U && configuration.temperature_models[1U - i]) {
            ADC_ChannelConfTypeDef channel = {0};
            channel.Channel = channels[configuration.adc_channels[5U - i]];
            channel.Rank = ADC_REGULAR_RANK_1;
            channel.SingleDiff = ADC_SINGLE_ENDED;
            channel.OffsetNumber = ADC_OFFSET_NONE;
            if (!sample_time(configuration.temperature_sample_cycles[1U - i],
                             &channel.SamplingTime) ||
                HAL_ADC_ConfigChannel(&adc[i], &channel) != HAL_OK)
                return false;
        }
        const bool has_terminal = configuration.terminal_voltage_scale > 0.0f;
        ADC_InjectionConfTypeDef injected = {0};
        injected.InjectedChannel = channels[configuration.adc_channels[i]];
        injected.InjectedRank = ADC_INJECTED_RANK_1;
        if (!sample_time(configuration.phase_sample_cycles[i], &injected.InjectedSamplingTime))
            return false;
        injected.InjectedSingleDiff = ADC_SINGLE_ENDED;
        injected.InjectedOffsetNumber = ADC_OFFSET_NONE;
        injected.InjectedNbrOfConversion = has_terminal ? (i == 2U ? 3U : 2U) : (i == 2U ? 2U : 1U);
        injected.ExternalTrigInjecConv =
            configuration.pwm_timer == 1U
                ? ADC_EXTERNALTRIGINJEC_T1_TRGO
                : (configuration.pwm_timer == 8U ? ADC_EXTERNALTRIGINJEC_T8_TRGO
                                                 : ADC_EXTERNALTRIGINJEC_HR1_ADCTRG2);
        injected.ExternalTrigInjecConvEdge = ADC_EXTERNALTRIGINJECCONV_EDGE_RISING;
        if (HAL_ADCEx_InjectedConfigChannel(&adc[i], &injected) != HAL_OK)
            return false;
        if (i == 2U) {
            injected.InjectedChannel = channels[configuration.adc_channels[3]];
            injected.InjectedRank = ADC_INJECTED_RANK_2;
            if (!sample_time(configuration.bus_sample_cycles, &injected.InjectedSamplingTime) ||
                HAL_ADCEx_InjectedConfigChannel(&adc[i], &injected) != HAL_OK)
                return false;
        }
        if (has_terminal) {
            const unsigned terminal_phase = (i + 1U) % 3U;
            injected.InjectedChannel =
                channels[configuration.terminal_adc_channels[terminal_phase]];
            injected.InjectedRank = i == 2U ? ADC_INJECTED_RANK_3 : ADC_INJECTED_RANK_2;
            if (!sample_time(configuration.terminal_sample_cycles,
                             &injected.InjectedSamplingTime) ||
                HAL_ADCEx_InjectedConfigChannel(&adc[i], &injected) != HAL_OK)
                return false;
        }
    }
    HAL_NVIC_SetPriority(ADC3_IRQn, 1U, 0U);
    HAL_NVIC_EnableIRQ(ADC3_IRQn);
    return true;
}

bool board_init(const BoardConfig *config) {
    platform_ram_init();
    ready = false;
    running = false;
    board_fault = false;
    gate_on = false;
    short_active = false;
    short_full = false;
    resync_frames = 0u;
    sequence = 0;
    for (unsigned i = 0; i < 2; ++i) {
        temperatures[i] = 0.0f;
        temperature_updated[i] = 0;
        temperature_valid[i] = false;
        temperature_pending[i] = false;
        temperature_started[i] = 0;
    }

    const GateDriverConfig *gate = hardware_runtime_gate_driver();
    const bool deferred_gate = hardware_runtime_preparing() && gate->model != GATE_DRIVER_DISCRETE;
    if (deferred_gate) {
        if (!gpio_output_start(gate->port, gate->pin, !gate->enable_high))
            return false;
    } else if (!gate_driver_start(gate))
        return false;
    board_gate_off();
    if (!board_validate_config(config))
        return false;
    switch (config->adc_bits) {
    case 16:
        adc_resolution = ADC_RESOLUTION_16B;
        break;
    case 14:
        adc_resolution = ADC_RESOLUTION_14B;
        break;
    case 12:
        adc_resolution = ADC_RESOLUTION_12B;
        break;
    case 10:
        adc_resolution = ADC_RESOLUTION_10B;
        break;
    default:
        adc_resolution = ADC_RESOLUTION_8B;
        break;
    }
    configuration = *config;
    period_ticks = BOARD_TIMER_HZ / config->pwm_hz;
    half_period_ticks = period_ticks / 2U;
    adc_full_scale = (1U << config->adc_bits) - 1U;
    adc_fraction_scale = 1.0f / (float)adc_full_scale;
    adc_bus_scale =
        adc_fraction_scale * configuration.adc_reference_v * configuration.bus_voltage_scale;
    adc_terminal_scale = configuration.terminal_voltage_scale > 0.0f
                             ? adc_fraction_scale * configuration.adc_reference_v *
                                   configuration.terminal_voltage_scale
                             : 0.0f;
    if (!platform_startup(true))
        return false;
    pins_init();
    if (!pwm_init() || !adc_init()) {
        board_gate_off();
        return false;
    }
    if (!deferred_gate) {
        const uint32_t gate_started_us = board_now_us();
        while (!gate_driver_ready()) {
            const uint32_t now_us = board_now_us();
            gate_driver_service(now_us);
            if (gate_driver_fault() || now_us - gate_started_us >= 100000u) {
                board_gate_off();
                return false;
            }
            if (!gate_driver_ready())
                platform_wait_for_interrupt();
        }
    }
    ready = true;
    short_active = false;
    return true;
}

bool board_start(void) {
    board_gate_off();
    short_active = false;
    resync_frames = 0u;
    if (!ready || running || board_fault)
        return false;
    const float scale = hardware_runtime_bus_scale();
    adc_bus_scale = adc_fraction_scale * configuration.adc_reference_v *
                    (scale > 0 ? scale : configuration.bus_voltage_scale);
    for (unsigned i = 0; i < 3; ++i) {
        adc[i].Instance->ISR = ADC_ISR_JEOS | ADC_ISR_JEOC | ADC_ISR_JQOVF | ADC_ISR_OVR;
        if (HAL_ADCEx_InjectedStart(&adc[i]) != HAL_OK) {
            board_fault = FAULT_ADC;
            return false;
        }
    }
    ADC3->IER |= ADC_IER_JEOSIE | ADC_IER_JQOVFIE | ADC_IER_OVRIE;
    last_frame_us = board_now_us();
    running = true;

    if (configuration.pwm_timer == 0U) {
        if (HAL_HRTIM_WaveformCounterStart(&pwm, PWM_TIMERS) != HAL_OK) {
            running = false;
            return false;
        }
    } else {
        TIM_TypeDef *const tim = pwm_tim_instance(configuration.pwm_timer);
        if (!tim) {
            running = false;
            return false;
        }
        tim->CNT = 0U;
        tim->EGR = TIM_EGR_UG;
        tim->SR = 0U;
        tim->CR1 |= TIM_CR1_CEN;
    }
    return true;
}

PLATFORM_RAMFUNC uint32_t board_now_us(void) {
    return platform_time_us();
}

uint32_t board_uart_clock_hz(void) {
    return BOARD_UART_HZ;
}

PLATFORM_RAMFUNC static __attribute__((noinline)) void
board_apply_short_tim(TIM_TypeDef *tim, const float duty[3], bool transition) {
    const uint32_t high_ccer = TIM_CCER_CC1E | TIM_CCER_CC2E | TIM_CCER_CC3E;
    if (transition) {
        board_gate_off();
        tim->CCER &= ~high_ccer;
        const uint32_t cmp = half_period_ticks + 1U;
        tim->CR1 |= TIM_CR1_UDIS;
        tim->CCR1 = cmp;
        tim->CCR2 = cmp;
        tim->CCR3 = cmp;
        __DSB();
        tim->CR1 &= ~TIM_CR1_UDIS;
        short_active = true;
        return;
    }
    const float low_duty = isfinite(duty[0]) ? fmaxf(0.0f, fminf(1.0f, 1.0f - duty[0])) : 1.0f;
    if (low_duty <= 0.001f) {
        tim->BDTR &= ~TIM_BDTR_MOE;
        gate_on = false;
        return;
    }
    const uint32_t cmp = low_duty >= 0.999f
                             ? half_period_ticks + 1U
                             : half_period_ticks - board_pwm_compare(1.0f - low_duty,
                                                                     (float)half_period_ticks,
                                                                     3U,
                                                                     half_period_ticks - 3U);
    tim->CR1 |= TIM_CR1_UDIS;
    tim->CCR1 = cmp;
    tim->CCR2 = cmp;
    tim->CCR3 = cmp;
    __DSB();
    tim->CR1 &= ~TIM_CR1_UDIS;
    if (!gate_driver_set_enabled(true)) {
        tim->BDTR &= ~TIM_BDTR_MOE;
        gate_on = false;
        return;
    }
    tim->BDTR |= TIM_BDTR_MOE;
    __DSB();
    gate_on = true;
}

PLATFORM_RAMFUNC static __attribute__((noinline)) void board_apply_short_hrtim(const float duty[3],
                                                                               bool transition) {
    if (transition) {
        board_gate_off();
        short_active = true;
        short_full = false;
        return;
    }
    const float low_duty = isfinite(duty[0]) ? fmaxf(0.0f, fminf(1.0f, 1.0f - duty[0])) : 1.0f;
    HRTIM1->sCommonRegs.ODISR = PWM_HIGH_OUTPUTS;
    if (low_duty <= 0.001f) {
        HRTIM1->sCommonRegs.ODISR = PWM_OUTPUTS;
        __DSB();
        gate_on = false;
        return;
    }
    if (low_duty >= 0.999f) {
        if (!short_full) {
            for (unsigned i = 0; i < 3; ++i) {
                HRTIM1->sTimerxRegs[i].SETx1R = 0u;
                HRTIM1->sTimerxRegs[i].RSTx1R = HRTIM_RST1R_SRT;
            }
            __DSB();
            short_full = true;
        }
    } else {
        if (short_full) {
            for (unsigned i = 0; i < 3; ++i) {
                HRTIM1->sTimerxRegs[i].SETx1R = HRTIM_SET1R_CMP1;
                HRTIM1->sTimerxRegs[i].RSTx1R = HRTIM_RST1R_CMP2;
            }
            short_full = false;
        }
        const uint32_t width =
            board_pwm_compare(1.0f - low_duty, (float)period_ticks, 6U, period_ticks - 6U);
        const uint32_t rise = (period_ticks - width) / 2U;
        const uint32_t fall = rise + width;
        HRTIM1->sCommonRegs.CR1 |= PWM_UPDATE_DISABLE;
        for (unsigned i = 0; i < 3; ++i) {
            HRTIM1->sTimerxRegs[i].CMP1xR = rise;
            HRTIM1->sTimerxRegs[i].CMP2xR = fall;
        }
        __DSB();
        HRTIM1->sCommonRegs.CR1 &= ~PWM_UPDATE_DISABLE;
    }
    if (!gate_driver_set_enabled(true)) {
        HRTIM1->sCommonRegs.ODISR = PWM_OUTPUTS;
        gate_on = false;
        return;
    }
    HRTIM1->sCommonRegs.OENR = PWM_LOW_OUTPUTS;
    __DSB();
    gate_on = true;
}

PLATFORM_RAMFUNC void board_apply(const float duty[3], bool gate_enable, bool short_circuit) {
    if (!gate_enable) {
        if (gate_on)
            board_gate_off();
        return;
    }
    if (!ready || !running || !sequence || resync_frames || (board_fault & BOARD_FAULT_MASK) ||
        !duty) {
        board_gate_off();
        return;
    }
    if (configuration.pwm_timer != 0U) {
        TIM_TypeDef *const tim = pwm_tim_instance(configuration.pwm_timer);
        if (!tim) {
            board_gate_off();
            return;
        }
        if (short_circuit) {
            board_apply_short_tim(tim, duty, !short_active);
            return;
        }
        if (short_active) {
            board_gate_off();
            tim->CCER |= TIM_CCER_CC1E | TIM_CCER_CC2E | TIM_CCER_CC3E;
            const uint32_t cmp = half_period_ticks / 2U;
            tim->CR1 |= TIM_CR1_UDIS;
            tim->CCR1 = cmp;
            tim->CCR2 = cmp;
            tim->CCR3 = cmp;
            __DSB();
            tim->CR1 &= ~TIM_CR1_UDIS;
            short_active = false;
            return;
        }
        if (!board_duty_valid(&configuration, duty)) {
            board_fault |= FAULT_NUMERIC;
            board_gate_off();
            return;
        }
        uint32_t cmp[3];
        for (unsigned i = 0; i < 3U; ++i) {
            const uint32_t width =
                board_pwm_compare(duty[i], (float)half_period_ticks, 3U, half_period_ticks - 3U);
            cmp[i] = half_period_ticks - width;
        }
        tim->CR1 |= TIM_CR1_UDIS;
        tim->CCR1 = cmp[0];
        tim->CCR2 = cmp[1];
        tim->CCR3 = cmp[2];
        __DSB();
        tim->CR1 &= ~TIM_CR1_UDIS;
        if (!gate_driver_set_enabled(true)) {
            tim->BDTR &= ~TIM_BDTR_MOE;
            gate_on = false;
            return;
        }
        if (!gate_on) {
            tim->BDTR |= TIM_BDTR_MOE;
            __DSB();
            gate_on = true;
        }
        return;
    }
    if (short_circuit) {
        board_apply_short_hrtim(duty, !short_active);
        return;
    }
    if (short_active) {
        board_gate_off();
        for (unsigned i = 0; i < 3; ++i) {
            HRTIM1->sTimerxRegs[i].SETx1R = HRTIM_SET1R_CMP1;
            HRTIM1->sTimerxRegs[i].RSTx1R = HRTIM_RST1R_CMP2;
        }
        __DSB();
        short_active = false;
        short_full = false;
        return;
    }
    if (!board_duty_valid(&configuration, duty)) {
        board_fault |= FAULT_NUMERIC;
        board_gate_off();
        return;
    }
    uint32_t rise[3], fall[3];
    for (unsigned i = 0; i < 3; ++i) {
        const uint32_t width =
            board_pwm_compare(duty[i], (float)period_ticks, 6U, period_ticks - 6U);
        rise[i] = (period_ticks - width) / 2U;
        fall[i] = rise[i] + width;
    }

    HRTIM1->sCommonRegs.CR1 |= PWM_UPDATE_DISABLE;
    for (unsigned i = 0; i < 3; ++i) {
        HRTIM1->sTimerxRegs[i].CMP1xR = rise[i];
        HRTIM1->sTimerxRegs[i].CMP2xR = fall[i];
    }
    __DSB();
    HRTIM1->sCommonRegs.CR1 &= ~PWM_UPDATE_DISABLE;
    if (!gate_driver_set_enabled(true)) {
        HRTIM1->sCommonRegs.ODISR = PWM_OUTPUTS;
        gate_on = false;
        return;
    }
    if (!gate_on) {
        HRTIM1->sCommonRegs.OENR = PWM_OUTPUTS;
        __DSB();
        gate_on = true;
    }
}

static void temperature_poll(uint32_t now) {
    if (!running)
        return;
    for (unsigned i = 0; i < 2; ++i) {
        if (!configuration.temperature_models[i])
            continue;
        ADC_HandleTypeDef *sensor = &adc[1U - i];
        if (temperature_pending[i] && (sensor->Instance->ISR & ADC_ISR_EOS)) {
            const float fraction = (float)HAL_ADC_GetValue(sensor) / (float)adc_full_scale;
            sensor->Instance->ISR = ADC_ISR_EOS | ADC_ISR_EOC;
            float value = 0.0f;
            const uint32_t override = hardware_runtime_ntc_model(i);
            const uint32_t model = override ? override : configuration.temperature_models[i];
            const bool valid =
                ntc_temperature(model, fraction, configuration.temperature_divider_ohm[i], &value);
            const uint32_t interrupt_state = platform_irq_save();
            temperatures[i] = value;
            temperature_updated[i] = now;
            temperature_valid[i] = valid;
            platform_irq_restore(interrupt_state);
            temperature_pending[i] = false;
        }
        if (!temperature_pending[i] &&
            (uint32_t)(now - temperature_started[i]) >= TEMPERATURE_PERIOD_US) {
            const uint32_t elapsed = now - temperature_started[i];
            temperature_started[i] += elapsed - elapsed % TEMPERATURE_PERIOD_US;
            if (HAL_ADC_Start(sensor) == HAL_OK)
                temperature_pending[i] = true;
            else
                temperature_valid[i] = false;
        }
    }
}

void board_poll(void) {
    gate_driver_service(board_now_us());
    if (running && (BOARD_FAULT_MASK & FAULT_TIMING) &&
        board_frame_overdue(&last_frame_us, BOARD_FRAME_TIMEOUT_US)) {
        const uint32_t key = platform_irq_save();
        if (running && board_frame_overdue(&last_frame_us, BOARD_FRAME_TIMEOUT_US)) {
            if (gate_on)
                board_fault |= FAULT_TIMING;
            board_gate_off();
        }
        platform_irq_restore(key);
    }
}

void board_temperature_poll(void) {
    temperature_poll(board_now_us());
}

PLATFORM_RAMFUNC void ADC3_IRQHandler(void) {
    const uint32_t interrupt_started_ticks = platform_counter_read();
    const uint32_t status[3] = {ADC1->ISR, ADC2->ISR, ADC3->ISR};
    if (!(status[2] & (ADC_ISR_JEOS | ADC_ISR_JQOVF | ADC_ISR_OVR)))
        return;
    const uint32_t now = board_now_us();
    const uint32_t elapsed = sequence ? (uint32_t)(now - last_frame_us) : 0u;
    const bool overdue = sequence && elapsed > BOARD_FRAME_TIMEOUT_US;
    const BoardAdcResync action =
        board_adc_resync_step(gate_on, overdue, elapsed, 0u, &resync_frames, 1u);
    if (action == BOARD_ADC_RESYNC_RESET || action == BOARD_ADC_RESYNC_WAIT) {
        board_gate_off();
        board_fault = 0;
        for (unsigned i = 0; i < 3; ++i)
            adc[i].Instance->ISR = ADC_ISR_JEOS | ADC_ISR_JEOC | ADC_ISR_JQOVF | ADC_ISR_OVR;
        last_frame_us = now;
        if (action == BOARD_ADC_RESYNC_WAIT)
            --resync_frames;
        return;
    }
    if (action == BOARD_ADC_RESYNC_FAULT) {
        board_fault |= FAULT_ADC & BOARD_FAULT_MASK;
        board_gate_off();
    }
    BoardFrame frame = {0};
    frame.hardware_fault = gate_driver_fault();
    frame.source_faults = board_fault & BOARD_FAULT_MASK;
    board_fault = 0;
    frame.now_us = now;
    frame.sequence = board_record_frame(&sequence);
    for (unsigned i = 0; i < 3; ++i) {
        if (!(status[i] & ADC_ISR_JEOS) || (status[i] & (ADC_ISR_JQOVF | ADC_ISR_OVR)))
            board_fault |= FAULT_ADC & BOARD_FAULT_MASK;
        frame.phase_adc[i] = (float)adc[i].Instance->JDR1 * adc_fraction_scale;
        adc[i].Instance->ISR = ADC_ISR_JEOS | ADC_ISR_JEOC | ADC_ISR_JQOVF | ADC_ISR_OVR;
    }
    frame.bus_v = (float)ADC3->JDR2 * adc_bus_scale;
    if (adc_terminal_scale > 0.0f) {
        frame.terminal_v[0] = (float)ADC3->JDR3 * adc_terminal_scale;
        frame.terminal_v[1] = (float)ADC1->JDR2 * adc_terminal_scale;
        frame.terminal_v[2] = (float)ADC2->JDR2 * adc_terminal_scale;
        frame.terminal_v_valid = true;
    }
    frame.inverter_temperature_c = temperatures[0];
    frame.motor_temperature_c = temperatures[1];
    frame.inverter_temperature_valid =
        temperature_valid[0] &&
        (uint32_t)(frame.now_us - temperature_updated[0]) <= TEMPERATURE_FRESH_US;
    frame.motor_temperature_valid =
        temperature_valid[1] &&
        (uint32_t)(frame.now_us - temperature_updated[1]) <= TEMPERATURE_FRESH_US;
    last_frame_us = frame.now_us;
    frame.source_faults |= board_fault;
    if (board_fault)
        board_gate_off();
    if (running) {
        board_control_frame(&frame);
        board_control_timing(interrupt_started_ticks);
    }
}
