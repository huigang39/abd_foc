#include "board_peripherals.h"
#include "board_protection.h"
#include "fault_bits.h"
#include "gate_driver.h"
#include "hardware_runtime.h"
#include "platform.h"
#include "cycfg.h"
#include "board_binding.h"
#include "uart_binding.h"
#include <math.h>
static BoardConfig config;
static volatile uint32_t faults, last_frame, sequence;
static uint32_t period, frame_timeout_us, interrupt_limit_ticks;
static float inv_adc_scale, bus_v_scale;
static volatile bool initialized, running, gate_on;
static float temperature_c;
static bool temperature_valid;
static uint32_t previous_cycles, elapsed_us, remainder_cycles;

bool board_gpio_output_allowed(uint8_t port, uint8_t pin) {
    return port == DV_EN_PORT_NUM && pin == DV_EN_NUM;
}

bool board_uart_binding(const UartConfig *config, Psc3UartBinding *binding) {
    if (!config || !binding || config->instance == 0u || config->instance > PSC3_UART_PORT_COUNT)
        return false;
    const bool encoder = config->instance == 1u;
    const uint8_t port = encoder ? 9u : 7u;
    if (!config->rs485 || config->tx_port != port || config->rx_port != port ||
        config->de_port != port || config->tx_pin != (encoder ? 3u : 1u) || config->rx_pin != 2u ||
        config->de_pin != 0u)
        return false;
    *binding = (Psc3UartBinding){
        .base = encoder ? UART_485_HW : UART2_485_HW,
        .configuration = encoder ? &UART_485_config : &UART2_485_config,
        .clock_hz =
            encoder
                ? Cy_SysClk_PeriPclkGetFrequency(PCLK_SCB0_CLOCK_SCB_EN, CY_SYSCLK_DIV_16_5_BIT, 0u)
                : Cy_SysClk_PeriPclkGetFrequency(PCLK_SCB2_CLOCK_SCB_EN, CY_SYSCLK_DIV_16_BIT, 0u),
        .irq = encoder ? UART_485_IRQ : UART2_485_IRQ,
        .priority = encoder ? 2u : 3u};
    return true;
}

static inline uint32_t div_u32_by_180(uint32_t x) {
    return (uint32_t)(((uint64_t)(x >> 2) * UINT64_C(0x2d82d82e)) >> 35);
}

PLATFORM_RAMFUNC uint32_t board_now_us(void) {
    const uint32_t key = platform_irq_save(), now = platform_counter_read();
    const uint32_t delta = now - previous_cycles;
    previous_cycles = now;
    const uint32_t total = remainder_cycles + delta;
    if (total < 180u) {
        remainder_cycles = total;
    } else if (total < 360u) {
        elapsed_us += 1u;
        remainder_cycles = total - 180u;
    } else if (total < remainder_cycles) {
        uint32_t whole = div_u32_by_180(delta);
        remainder_cycles += delta - whole * 180u;
        if (remainder_cycles >= 180u) {
            ++whole;
            remainder_cycles -= 180u;
        }
        elapsed_us += whole;
    } else {
        const uint32_t whole = div_u32_by_180(total);
        elapsed_us += whole;
        remainder_cycles = total - whole * 180u;
    }
    const uint32_t result = elapsed_us;
    platform_irq_restore(key);
    return result;
}

uint32_t board_uart_clock_hz(void) {
    return SystemCoreClock;
}

static void outputs(bool enabled, bool short_circuit, uint8_t short_mode) {
    const cy_en_line_select_config_t high =
        enabled && !short_circuit ? CY_TCPWM_OUTPUT_PWM_SIGNAL : CY_TCPWM_OUTPUT_CONSTANT_0;
    const cy_en_line_select_config_t low = !enabled           ? CY_TCPWM_OUTPUT_CONSTANT_0
                                           : !short_circuit   ? CY_TCPWM_OUTPUT_INVERTED_PWM_SIGNAL
                                           : short_mode == 1u ? CY_TCPWM_OUTPUT_CONSTANT_0
                                           : short_mode == 3u ? CY_TCPWM_OUTPUT_CONSTANT_1
                                                              : CY_TCPWM_OUTPUT_INVERTED_PWM_SIGNAL;
    Cy_TCPWM_PWM_Configure_LineSelect(PWM_U_HW, PWM_U_NUM, high, low);
    Cy_TCPWM_PWM_Configure_LineSelect(PWM_V_HW, PWM_V_NUM, high, low);
    Cy_TCPWM_PWM_Configure_LineSelect(PWM_W_HW, PWM_W_NUM, high, low);
}

PLATFORM_RAMFUNC void board_gate_off(void) {
    Cy_GPIO_Write(DV_EN_PORT, DV_EN_NUM, 0u);
    if (initialized)
        outputs(false, false, 0u);
    gate_on = false;
}

static void trip(uint32_t fault) {
    const uint32_t key = platform_irq_save();
    faults |= fault;
    board_gate_off();
    platform_irq_restore(key);
}

static void cpu_fault(void) {
    trip(FAULT_HARDWARE);
    board_emergency_stop();
}

static void stop_irq(void) {
    if (Cy_GPIO_GetInterruptStatusMasked(STOP_PORT, STOP_NUM)) {
        trip(FAULT_HARDWARE);
        Cy_GPIO_ClearInterrupt(STOP_PORT, STOP_NUM);
    }
    __DSB();
}

static void overcurrent_irq(void) {
    const uint32_t status = Cy_HPPASS_Comp_GetInterruptStatusMasked();
    if (status & CY_HPPASS_INTR_CSG_1_CMP)
        trip(FAULT_HARDWARE);
    Cy_HPPASS_Comp_ClearInterrupt(status);
    __DSB();
}

PLATFORM_RAMFUNC static void adc_irq(void) {
    const uint32_t interrupt_started_ticks = platform_counter_read();
    const uint32_t flags = Cy_HPPASS_SAR_Result_GetInterruptStatusMasked();
    if (!(flags & CY_HPPASS_INTR_SAR_RESULT_GROUP_0))
        return;
    Cy_HPPASS_SAR_Result_ClearInterrupt(CY_HPPASS_INTR_SAR_RESULT_GROUP_0);
    const uint32_t started = platform_counter_read(), now = board_now_us();
    if (sequence && now - last_frame > frame_timeout_us)
        trip(FAULT_TIMING);
    last_frame = now;
    const uint32_t fault_irq = platform_irq_save();
    const uint32_t active_faults = faults;
    faults = active_faults & FAULT_HARDWARE;
    platform_irq_restore(fault_irq);
    const BoardFrame frame = {
        .phase_adc = {(float)Cy_HPPASS_SAR_Result_ChannelRead(I_U_CHAN_IDX) * inv_adc_scale,
                      (float)Cy_HPPASS_SAR_Result_ChannelRead(I_V_CHAN_IDX) * inv_adc_scale,
                      (float)Cy_HPPASS_SAR_Result_ChannelRead(I_W_CHAN_IDX) * inv_adc_scale},
        .bus_v = (float)Cy_HPPASS_SAR_Result_ChannelRead(VDC_CHAN_IDX) * bus_v_scale,
        .inverter_temperature_c = temperature_c,
        .inverter_temperature_valid = temperature_valid,
        .now_us = now,
        .sequence = board_record_frame(&sequence),
        .source_faults = active_faults,
        .hardware_fault = (active_faults & FAULT_HARDWARE) != 0u};
    board_control_frame(&frame);
    if ((uint32_t)(platform_counter_read() - started) >= interrupt_limit_ticks ||
        (Cy_HPPASS_SAR_Result_GetInterruptStatusMasked() & CY_HPPASS_INTR_SAR_RESULT_GROUP_0))
        trip(FAULT_TIMING);
    __DSB();
    board_control_timing(interrupt_started_ticks);
}

bool board_validate_config(const BoardConfig *c) {
    return c && (c->pwm_hz == 50000u || c->pwm_hz == 100000u) && c->adc_bits == 12u &&
           c->adc_reference_v == 3.3f && c->adc_clock_hz == 180000000u && c->deadtime_ns == 80u &&
           board_duty_limits_valid(c);
}

static bool pwm_init(uint32_t number, const cy_stc_tcpwm_pwm_config_t *source) {
    cy_stc_tcpwm_pwm_config_t pwm = *source;
    pwm.period0 = period;
    pwm.compare0 = pwm.compare1 = period / 2u;
    pwm.deadTimeClocks = pwm.deadTimeClocks_linecompl_out =
        (180u * config.deadtime_ns + 999u) / 1000u;
    pwm.deadTimeClocksBuff = pwm.deadTimeClocksBuff_linecompl_out = pwm.deadTimeClocks;
    pwm.line_out_sel = pwm.linecompl_out_sel = CY_TCPWM_OUTPUT_CONSTANT_0;
    pwm.line_out_sel_buff = pwm.linecompl_out_sel_buff = CY_TCPWM_OUTPUT_CONSTANT_0;
    if (Cy_TCPWM_PWM_Init(TCPWM0, number, &pwm) != CY_TCPWM_SUCCESS)
        return false;
    Cy_TCPWM_PWM_SetCompare0BufVal(TCPWM0, number, period / 2u);
    Cy_TCPWM_PWM_Enable(TCPWM0, number);
    return true;
}

bool board_init(const BoardConfig *c) {
    const uint32_t irq = platform_irq_save();
    faults = 0u;
    initialized = false;
    running = false;
    gate_on = false;
    Cy_WDT_Unlock();
    Cy_WDT_Disable();
    Cy_WDT_Lock();
    init_cycfg_all();
    Cy_GPIO_Write(DV_EN_PORT, DV_EN_NUM, 0u);
    NVIC_SetVector(HardFault_IRQn, (uint32_t)cpu_fault);
    NVIC_SetVector(NonMaskableInt_IRQn, (uint32_t)cpu_fault);
    SystemCoreClockUpdate();
    platform_counter_start();
    previous_cycles = platform_counter_read();
    elapsed_us = remainder_cycles = 0u;
    if (SystemCoreClock != 180000000u || !board_validate_config(c)) {
        platform_irq_restore(irq);
        return false;
    }
    config = *c;
    inv_adc_scale = 1.0f / 4096.0f;
    bus_v_scale = inv_adc_scale * config.adc_reference_v * config.bus_voltage_scale;
    period = SystemCoreClock / (2u * config.pwm_hz);
    interrupt_limit_ticks = SystemCoreClock / config.pwm_hz * 9u / 10u;
    frame_timeout_us = 2u * (1000000u / config.pwm_hz);
    if (!gate_driver_start(&gate_driver_config) || !pwm_init(PWM_U_NUM, &PWM_U_config) ||
        !pwm_init(PWM_V_NUM, &PWM_V_config) || !pwm_init(PWM_W_NUM, &PWM_W_config)) {
        platform_irq_restore(irq);
        return false;
    }
    cy_stc_tcpwm_pwm_config_t adc = PWM_ADC_config, start = PWM_START_config;
    adc.period0 = 2u * period - 1u;
    start.period0 = 2u * period;
    start.compare0 = period;
    if (Cy_TCPWM_PWM_Init(PWM_ADC_HW, PWM_ADC_NUM, &adc) != CY_TCPWM_SUCCESS ||
        Cy_TCPWM_PWM_Init(PWM_START_HW, PWM_START_NUM, &start) != CY_TCPWM_SUCCESS) {
        platform_irq_restore(irq);
        return false;
    }
    Cy_TCPWM_PWM_Enable(PWM_ADC_HW, PWM_ADC_NUM);
    Cy_TCPWM_PWM_Enable(PWM_START_HW, PWM_START_NUM);
    const cy_stc_sysint_t sample_irq = {pass_interrupt_sar_entry_done_0_IRQn, 1u};
    const cy_stc_sysint_t trip_irq = {pass_interrupt_csg_cmps_IRQn, 0u};
    Cy_SysInt_Init(&sample_irq, adc_irq);
    Cy_SysInt_Init(&trip_irq, overcurrent_irq);
    const cy_stc_sysint_t button_irq = {STOP_IRQ, 0u};
    Cy_SysInt_Init(&button_irq, stop_irq);
    Cy_GPIO_SetInterruptEdge(STOP_PORT, STOP_NUM, CY_GPIO_INTR_FALLING);
    Cy_GPIO_ClearInterrupt(STOP_PORT, STOP_NUM);
    Cy_GPIO_SetInterruptMask(STOP_PORT, STOP_NUM, 1u);
    NVIC_ClearPendingIRQ(STOP_IRQ);
    NVIC_EnableIRQ(STOP_IRQ);
    Cy_HPPASS_Comp_SetInterruptMask(CY_HPPASS_INTR_CSG_1_CMP);
    Cy_HPPASS_DAC_SetValue(CURRENT_CSG_SLICE_IDX, 900u);
    Cy_HPPASS_DAC_Start(CURRENT_CSG_SLICE_IDX, CY_HPPASS_DAC_HW);
    Cy_HPPASS_SAR_Result_SetInterruptMask(CY_HPPASS_INTR_SAR_RESULT_GROUP_0);
    if (Cy_HPPASS_AC_Start(0u, 10000u) != CY_HPPASS_SUCCESS) {
        platform_irq_restore(irq);
        return false;
    }
    Cy_HPPASS_Comp_ClearInterrupt(CY_HPPASS_INTR_CSG_1_CMP);
    NVIC_EnableIRQ(pass_interrupt_csg_cmps_IRQn);
    initialized = true;
    platform_irq_restore(irq);
    return true;
}

bool board_start(void) {
    if (!initialized || running || faults)
        return false;
    const float scale = hardware_runtime_bus_scale();
    bus_v_scale =
        inv_adc_scale * config.adc_reference_v * (scale > 0.0f ? scale : config.bus_voltage_scale);
    last_frame = board_now_us();
    board_gate_off();
    running = true;
    NVIC_EnableIRQ(pass_interrupt_sar_entry_done_0_IRQn);
    Cy_TCPWM_TriggerStart_Single(PWM_START_HW, PWM_START_NUM);
    __enable_irq();
    return true;
}

PLATFORM_RAMFUNC void board_apply(const float duty[3], bool enabled, bool short_circuit) {
    if (!enabled) {
        if (gate_on)
            board_gate_off();
        return;
    }
    if (faults || !initialized || !running || !sequence || !duty) {
        board_gate_off();
        return;
    }
    uint8_t short_mode = 0u;
    if (!short_circuit) {
        if (!board_duty_valid(&config, duty)) {
            trip(FAULT_NUMERIC);
            return;
        }
        const float period_f = (float)period;
        const uint32_t max_cmp = period > 1u ? period - 1u : 1u;
        Cy_TCPWM_PWM_SetCompare0BufVal(
            PWM_U_HW, PWM_U_NUM, board_pwm_compare(duty[0], period_f, 1u, max_cmp));
        Cy_TCPWM_PWM_SetCompare0BufVal(
            PWM_V_HW, PWM_V_NUM, board_pwm_compare(duty[1], period_f, 1u, max_cmp));
        Cy_TCPWM_PWM_SetCompare0BufVal(
            PWM_W_HW, PWM_W_NUM, board_pwm_compare(duty[2], period_f, 1u, max_cmp));
    } else {
        const float low_duty = isfinite(duty[0]) ? fmaxf(0.0f, fminf(1.0f, 1.0f - duty[0])) : 1.0f;
        short_mode = low_duty <= 0.001f ? 1u : low_duty >= 0.999f ? 3u : 2u;
        if (short_mode == 2u) {
            const float period_f = (float)period;
            const uint32_t max_cmp = period > 1u ? period - 1u : 1u;
            const uint32_t cmp = board_pwm_compare(1.0f - low_duty, period_f, 1u, max_cmp);
            Cy_TCPWM_PWM_SetCompare0BufVal(PWM_U_HW, PWM_U_NUM, cmp);
            Cy_TCPWM_PWM_SetCompare0BufVal(PWM_V_HW, PWM_V_NUM, cmp);
            Cy_TCPWM_PWM_SetCompare0BufVal(PWM_W_HW, PWM_W_NUM, cmp);
        }
    }

    const uint32_t key = platform_irq_save();
    if (faults || !Cy_GPIO_Read(STOP_PORT, STOP_NUM) ||
        Cy_GPIO_GetInterruptStatusMasked(STOP_PORT, STOP_NUM) ||
        (Cy_HPPASS_Comp_GetInterruptStatusMasked() & CY_HPPASS_INTR_CSG_1_CMP)) {
        trip(FAULT_HARDWARE);
    } else {
        outputs(true, short_circuit, short_mode);
        Cy_GPIO_Write(DV_EN_PORT, DV_EN_NUM, short_mode == 1u ? 0u : 1u);
        gate_on = short_mode != 1u;
    }
    platform_irq_restore(key);
}

void board_poll(void) {
    if (running && board_frame_overdue(&last_frame, 1000u)) {
        const uint32_t key = platform_irq_save();
        if (running && board_frame_overdue(&last_frame, 1000u))
            trip(FAULT_TIMING);
        platform_irq_restore(key);
    }

    if (running && sequence > 100u && Cy_HPPASS_SAR_Result_ChannelRead(TEMP_CHAN_IDX) < 1185)
        trip(FAULT_HARDWARE);
    if (!Cy_GPIO_Read(STOP_PORT, STOP_NUM))
        trip(FAULT_HARDWARE);
}

void board_temperature_poll(void) {
}
