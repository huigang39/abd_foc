#include "board_policy.h"
#include "fault_bits.h"
#include "gpio.h"
#include "hpm_adc16_drv.h"
#include "hpm_clock_drv.h"
#include "hpm_interrupt.h"
#include "hpm_iomux.h"
#include "hpm_l1c_drv.h"
#include "hpm_mchtmr_drv.h"
#include "hpm_pllctlv2_drv.h"
#include "hpm_pwmv2_drv.h"
#include "hpm_soc.h"
#include "hpm_trgm_drv.h"
#include "hpm_trgmmux_src.h"
#include "ntc.h"
#include "board_peripherals.h"
#include "hardware_runtime.h"
#include "platform.h"
#include "gate_driver.h"
#include "board_binding.h"
#include "uart_binding.h"
#include <math.h>
#include <string.h>
extern bool memory_init(void);

bool board_gpio_output_allowed(uint8_t port, uint8_t pin) {
    return (port == 6u && pin == 6u) || (port == 3u && (pin == 2u || pin == 18u));
}

bool board_uart_binding(const UartConfig *config, HpmUartBinding *binding) {
    if (!config || !binding || (config->instance != 0u && config->instance != 4u))
        return false;
    const unsigned base = config->instance == 0u ? 0u : 16u;
    if (!config->rs485 || config->tx_port != 3u || config->rx_port != 3u || config->de_port != 3u ||
        config->tx_pin != base || config->rx_pin != base + 1u || config->de_pin != base + 2u)
        return false;
    *binding = (HpmUartBinding){.registers = config->instance == 0u ? HPM_UART0 : HPM_UART4,
                                .clock = config->instance == 0u ? clock_uart0 : clock_uart4,
                                .clock_source = clk_src_pll1_clk0,
                                .clock_hz = 100000000u,
                                .clock_divider = 4u,
                                .tx_pad = IOC_PAD_PC00 + base,
                                .rx_pad = IOC_PAD_PC01 + base,
                                .de_pad = IOC_PAD_PC02 + base,
                                .tx_function = config->instance == 0u ? IOC_PC00_FUNC_CTL_UART0_TXD
                                                                      : IOC_PC16_FUNC_CTL_UART4_TXD,
                                .rx_function = config->instance == 0u ? IOC_PC01_FUNC_CTL_UART0_RXD
                                                                      : IOC_PC17_FUNC_CTL_UART4_RXD,
                                .de_function = config->instance == 0u ? IOC_PC02_FUNC_CTL_UART0_DE
                                                                      : IOC_PC18_FUNC_CTL_UART4_DE};
    return true;
}

#define FAST_DATA __attribute__((section(".fast_ram.bss")))

static FAST_DATA BoardConfig config;
static FAST_DATA uint32_t period_ticks;
static FAST_DATA uint32_t period_us;
static FAST_DATA uint32_t half_period_u;
static FAST_DATA float half_period_f;
static FAST_DATA float bus_v_scale;
static FAST_DATA volatile uint32_t last_frame, sequence, pending, sticky_faults;
static FAST_DATA volatile bool initialized, running, short_active, gate_on;
static FAST_DATA volatile uint8_t resync_frames, short_mode;
static const uint8_t default_channels[2][3] = {{5, 6, 2}, {4, 7, 3}};
static FAST_DATA uint8_t active_channels[2][3];
__attribute__((section(".ahb_dma"),
               aligned(32))) static volatile adc16_pmt_dma_data_t samples[2][16];
static FAST_DATA volatile uint16_t temperatures[2];
static FAST_DATA volatile uint32_t temperature_time, temperature_sample_time;
static FAST_DATA volatile float temperature_c[2];
static FAST_DATA volatile bool temperature_valid[2];

PLATFORM_RAMFUNC uint32_t board_now_us(void) {
    const uint64_t ticks = mchtmr_get_count(HPM_MCHTMR);
    const uint32_t hi = (uint32_t)(ticks >> 35);
    const uint32_t lo = (uint32_t)(ticks >> 3);
    const uint32_t q_hi = hi / 3u;
    const uint32_t r_hi = hi - q_hi * 3u;
    const uint32_t q_lo = lo / 3u;
    const uint32_t r_lo = lo - q_lo * 3u + r_hi;
    return hi * 1431655765u + q_hi + q_lo + (r_lo >= 3u ? 1u : 0u);
}

uint32_t board_uart_clock_hz(void) {
    return 100000000u;
}

PLATFORM_RAMFUNC void board_gate_off(void) {
    pwmv2_shadow_register_unlock(HPM_PWM0);
    for (unsigned i = 0; i < 6; ++i) {
        pwmv2_force_output(HPM_PWM0, (pwm_channel_t)i, pwm_force_output_0, false);
        pwmv2_force_update_time_by_shadow(
            HPM_PWM0, (pwm_channel_t)i, pwm_force_update_shadow_immediately);
        pwmv2_set_force_update_time(HPM_PWM0, (pwm_channel_t)i, pwm_force_immediately);
        pwmv2_enable_force_by_software(HPM_PWM0, (pwm_channel_t)i);
    }
    pwmv2_shadow_register_lock(HPM_PWM0);
    HPM_PWM0->GLB_CTRL |= PWMV2_GLB_CTRL_SW_FORCE_SET(0x3fu);
    short_active = false;
    short_mode = 0u;
    gate_on = false;
    if (gate_driver_ready()) {
        gate_driver_set_enabled(false);
    } else {
        const GateDriverConfig *gate = hardware_runtime_gate_driver();
        gpio_write(gate->port, gate->pin, !gate->enable_high);
    }
}

bool board_validate_config(const BoardConfig *board_config) {
    if (!board_config || board_config->adc_clock_hz != 50000000 || board_config->adc_bits != 16 ||
        board_config->adc_reference_v != 3.3f || !isfinite(board_config->bus_voltage_scale) ||
        board_config->bus_voltage_scale <= 0.0f ||
        !isfinite(board_config->bus_voltage_scale * board_config->adc_reference_v) ||
        board_config->pwm_hz < 10000 || board_config->pwm_hz > 40000 ||
        200000000u % board_config->pwm_hz || board_config->deadtime_ns < 100 ||
        board_config->deadtime_ns > 2000 || (board_config->deadtime_ns * 400u) % 1000u)
        return false;
    for (unsigned i = 0; i < 3; ++i)
        if (board_config->phase_sample_cycles[i] != 20 &&
            board_config->phase_sample_cycles[i] != 40 &&
            board_config->phase_sample_cycles[i] != 80)
            return false;
    for (unsigned i = 0; i < 6; ++i) {
        if (!board_config->adc_ports[i])
            continue;
        if (board_config->adc_ports[i] != 6u || board_config->adc_channels[i] < 2u ||
            board_config->adc_channels[i] > 7u ||
            !(board_config->adc_pins[i] == 20u || board_config->adc_pins[i] == 21u ||
              (board_config->adc_pins[i] >= 28u && board_config->adc_pins[i] <= 31u)))
            return false;
    }
    return board_duty_limits_valid(board_config) && board_deadtime_fits(board_config);
}

static bool clocks(void) {
    const clock_name_t clocks[] = {clock_cpu0,
                                   clock_mchtmr0,
                                   clock_ahb0,
                                   clock_axif,
                                   clock_axis,
                                   clock_axic,
                                   clock_rom0,
                                   clock_xpi0,
                                   clock_lmm0,
                                   clock_ram0,
                                   clock_hdma,
                                   clock_xdma,
                                   clock_gpio,
                                   clock_pwm0,
                                   clock_emds,
                                   clock_adc0,
                                   clock_adc1};
    for (unsigned i = 0; i < sizeof(clocks) / sizeof(clocks[0]); ++i)
        clock_add_to_group(clocks[i], 0);

    if (clock_get_frequency(clock_cpu0) == PLLCTL_SOC_PLL_REFCLK_FREQ) {
        sysctl_clock_set_preset(HPM_SYSCTL, 2);
    }
    pllctlv2_set_pll_with_mfi_mfn(HPM_PLLCTLV2, PLLCTLV2_PLL_PLL0, 40, 0);
    pllctlv2_set_postdiv(HPM_PLLCTLV2, PLLCTLV2_PLL_PLL0, pllctlv2_clk0, pllctlv2_div_1p0);
    pllctlv2_set_pll_with_mfi_mfn(HPM_PLLCTLV2, PLLCTLV2_PLL_PLL1, 33, 80000000);
    pllctlv2_set_postdiv(HPM_PLLCTLV2, PLLCTLV2_PLL_PLL1, pllctlv2_clk0, pllctlv2_div_2p0);
    clock_set_source_divider(clock_cpu0, clk_src_pll0_clk0, 2);
    clock_set_source_divider(clock_ahb0, clk_src_pll1_clk0, 2);
    clock_set_source_divider(clock_mchtmr0, clk_src_osc24m, 1);
    clock_set_adc_source(clock_adc0, clk_adc_src_ahb0);
    clock_set_adc_source(clock_adc1, clk_adc_src_ahb0);
    clock_update_core_clock();
    return clock_get_frequency(clock_cpu0) == 480000000 &&
           clock_get_frequency(clock_pwm0) == 200000000;
}

static bool adc_init_unit(ADC16_Type *adc, unsigned index) {
    adc16_config_t board_config;
    adc16_get_default_config(&board_config);
    board_config.res = adc16_res_16_bits;
    board_config.conv_mode = adc16_conv_mode_preemption;
    board_config.adc_clk_div = adc16_clock_divider_4;
    board_config.sel_sync_ahb = true;
    board_config.adc_ahb_en = true;
    if (adc16_init(adc, &board_config) != status_success)
        return false;
    float cycles[2][3] = {{config.phase_sample_cycles[0],
                           config.phase_sample_cycles[2],
                           config.temperature_sample_cycles[0]},
                          {config.phase_sample_cycles[1],
                           config.bus_sample_cycles,
                           config.temperature_sample_cycles[1]}};
    adc16_pmt_config_t trigger = {0};
    trigger.trig_ch = 0;
    trigger.trig_len = 3;
    trigger.inten[2] = true;
    for (unsigned i = 0; i < 3; ++i) {
        adc16_channel_config_t channel;
        adc16_get_channel_default_config(&channel);
        channel.ch = active_channels[index][i];
        channel.sample_cycle = (uint32_t)cycles[index][i];
        if (adc16_init_channel(adc, &channel) != status_success)
            return false;
        trigger.adc_ch[i] = channel.ch;
    }
    adc16_init_pmt_dma(adc, (uint32_t)(uintptr_t)samples[index]);
    if (adc16_set_pmt_config(adc, &trigger) != status_success ||
        adc16_enable_pmt_queue(adc, 0) != status_success)
        return false;
    adc16_clear_status_flags(adc, UINT32_MAX);
    adc16_enable_interrupts(
        adc, adc16_event_trig_complete | adc16_event_trig_hw_conflict | adc16_event_dma_fifo_full);
    return true;
}

static bool pwm_init(void) {
    period_ticks = 200000000u / config.pwm_hz;
    period_us = 1000000u / config.pwm_hz;
    half_period_u = period_ticks >> 1;
    half_period_f = (float)period_ticks * 0.5f;
    bus_v_scale = config.adc_reference_v * config.bus_voltage_scale * (1.0f / 65535.0f);
    pwmv2_pair_config_t pair = {0};
    pwmv2_cmp_config_t cmp[2] = {0};
    for (unsigned i = 0; i < 2; ++i) {
        pwmv2_get_default_config(&pair.pwm[i]);
        pair.pwm[i].enable_output = true;
        pair.pwm[i].enable_async_fault = false;
        pair.pwm[i].enable_sync_fault = false;
        pair.pwm[i].invert_output = false;
        pair.pwm[i].enable_four_cmp = false;
        pair.pwm[i].update_trigger = pwm_reload_update_on_reload;
        pair.pwm[i].dead_zone_in_half_cycle = config.deadtime_ns * 400u / 1000u;
        cmp[i].cmp_source = cmp_value_from_shadow_val;
        cmp[i].update_trigger = pwm_shadow_register_update_on_reload;
    }
    pwmv2_shadow_register_unlock(HPM_PWM0);
    pwmv2_set_shadow_val(HPM_PWM0, 0, period_ticks - 1, 0, false);
    pwmv2_set_shadow_val(HPM_PWM0, 9, (period_ticks - 1u) >> 1, 0, false);
    for (unsigned p = 0; p < 3; ++p) {
        pwmv2_disable_counter(HPM_PWM0, p);
        pwmv2_reset_counter(HPM_PWM0, p);
        cmp[0].cmp_source_index = 1 + 2 * p;
        cmp[1].cmp_source_index = 2 + 2 * p;
        cmp[0].cmp = period_ticks / 4;
        cmp[1].cmp = period_ticks * 3 / 4;
        if (pwmv2_setup_waveform_in_pair(HPM_PWM0, 2 * p, &pair, 4 * p, cmp, 2) != status_success)
            return false;
        pwmv2_counter_select_data_offset_from_shadow_value(HPM_PWM0, p, 0);
        pwmv2_counter_burst_disable(HPM_PWM0, p);
        pwmv2_set_reload_update_time(HPM_PWM0, p, pwm_reload_update_on_reload);
    }
    pwmv2_shadow_register_lock(HPM_PWM0);
    pwmv2_select_cmp_source(HPM_PWM0, 20, cmp_value_from_shadow_val, 9);
    pwmv2_cmp_select_counter(HPM_PWM0, 20, 0);
    if (pwmv2_set_trigout_cmp_index(HPM_PWM0, 0, 20) != status_success)
        return false;
    pwmv2_issue_shadow_register_lock_event(HPM_PWM0);
    return true;
}

bool board_init(const BoardConfig *board_config) {
    const uint32_t irq = platform_irq_save();
    initialized = false;
    running = false;
    short_active = false;
    short_mode = 0u;
    gate_on = false;
    resync_frames = 0u;
    clock_add_to_group(clock_gpio, 0);
    const GateDriverConfig *gate = hardware_runtime_gate_driver();
    if (!gpio_output_start(gate->port, gate->pin, !gate->enable_high)) {
        platform_irq_restore(irq);
        return false;
    }
    if (!board_validate_config(board_config)) {
        platform_irq_restore(irq);
        return false;
    }
    config = *board_config;
    if (!clocks() || !gate_driver_start(gate)) {
        platform_irq_restore(irq);
        return false;
    }
    for (unsigned p = 0; p < 3; ++p) {
        pwmv2_disable_counter(HPM_PWM0, p);
        pwmv2_reset_counter(HPM_PWM0, p);
    }
    HPM_PCFG->DCDC_MODE &= 0xfff8ffffu;
    if (!memory_init()) {
        platform_irq_restore(irq);
        return false;
    }

    static const unsigned slot_map[2][3] = {{0u, 2u, 4u}, {1u, 3u, 5u}};
    for (unsigned a = 0; a < 2u; ++a) {
        for (unsigned i = 0; i < 3u; ++i) {
            const unsigned slot = slot_map[a][i];
            active_channels[a][i] = config.adc_ports[slot] ? (uint8_t)config.adc_channels[slot]
                                                           : default_channels[a][i];
        }
    }
    static const unsigned default_pads[6] = {
        IOC_PAD_PF28, IOC_PAD_PF29, IOC_PAD_PF30, IOC_PAD_PF31, IOC_PAD_PF21, IOC_PAD_PF20};
    for (unsigned i = 0; i < 6; ++i) {
        const unsigned pad = config.adc_ports[i]
                                 ? (config.adc_ports[i] - 1u) * 32u + config.adc_pins[i]
                                 : default_pads[i];
        HPM_IOC->PAD[pad].FUNC_CTL = IOC_PAD_FUNC_CTL_ANALOG_MASK;
        HPM_IOC->PAD[pad].PAD_CTL = 0;
    }
    memset((void *)samples, 0, sizeof(samples));
    if (!adc_init_unit(HPM_ADC0, 0) || !adc_init_unit(HPM_ADC1, 1) || !pwm_init()) {
        platform_irq_restore(irq);
        return false;
    }
    for (unsigned i = 0; i < 6; ++i)
        HPM_IOC->PAD[IOC_PAD_PE00 + i].FUNC_CTL = IOC_PE00_FUNC_CTL_PWM0_P_0;
    trgm_output_t t = {.invert = false,
                       .type = trgm_output_same_as_input,
                       .input = HPM_TRGM0_INPUT_SRC_PWM0_TRGO_0};
    trgm_output_config(HPM_TRGM0, HPM_TRGM0_OUTPUT_SRC_ADCX_PTRGI0A, &t);
    intc_m_enable_irq_with_priority(IRQn_ADC0, 6);
    intc_m_enable_irq_with_priority(IRQn_ADC1, 6);
    initialized = true;
    platform_irq_restore(irq);
    return true;
}

bool board_start(void) {
    if (!initialized)
        return false;
    short_active = false;
    short_mode = 0u;
    gate_on = false;
    resync_frames = 0u;
    const float scale = hardware_runtime_bus_scale();
    bus_v_scale = config.adc_reference_v * (scale > 0.0f ? scale : config.bus_voltage_scale) *
                  (1.0f / 65535.0f);
    for (unsigned p = 0; p < 3; ++p) {
        pwmv2_disable_counter(HPM_PWM0, p);
        pwmv2_reset_counter(HPM_PWM0, p);
    }
    memset((void *)samples, 0, sizeof(samples));
    adc16_init_pmt_dma(HPM_ADC0, (uint32_t)(uintptr_t)samples[0]);
    adc16_init_pmt_dma(HPM_ADC1, (uint32_t)(uintptr_t)samples[1]);
    adc16_clear_status_flags(HPM_ADC0, UINT32_MAX);
    adc16_clear_status_flags(HPM_ADC1, UINT32_MAX);
    last_frame = board_now_us();
    pending = 0;
    sequence = 0;
    sticky_faults = 0;
    board_gate_off();
    running = true;
    platform_fence();
    enable_global_irq(CSR_MSTATUS_MIE_MASK);
    pwmv2_enable_multi_counter_sync(HPM_PWM0, 7);
    pwmv2_start_pwm_output_sync(HPM_PWM0, 7);
    return true;
}

PLATFORM_RAMFUNC void board_apply(const float duty[3], bool enable, bool short_circuit) {
    if (!enable) {
        if (gate_on || short_active)
            board_gate_off();
        return;
    }
    if (!running || !sequence || resync_frames ||
        (sticky_faults & (BOARD_FAULT_MASK | FAULT_ADC)) || !duty) {
        board_gate_off();
        return;
    }
    if (short_circuit != short_active) {
        board_gate_off();
        short_active = short_circuit;
        short_mode = 0u;
        return;
    }
    if (short_circuit) {
        const float low_duty = isfinite(duty[0]) ? fmaxf(0.0f, fminf(1.0f, 1.0f - duty[0])) : 1.0f;
        const uint8_t mode = low_duty <= 0.001f ? 1u : low_duty >= 0.999f ? 3u : 2u;
        if (mode == 1u) {
            if (gate_on || short_mode != 1u) {
                board_gate_off();
                short_active = true;
                short_mode = 1u;
            }
            return;
        }
        if (mode == 2u) {
            const uint32_t half =
                board_pwm_compare(1.0f - low_duty, half_period_f, 1u, half_period_u - 1u);
            const uint32_t a = half_period_u - half;
            const uint32_t b = half_period_u + half;
            pwmv2_shadow_register_unlock(HPM_PWM0);
            for (unsigned i = 0; i < 3; ++i) {
                pwmv2_set_shadow_val(HPM_PWM0, 1 + 2 * i, a, 0, false);
                pwmv2_set_shadow_val(HPM_PWM0, 2 + 2 * i, b, 0, false);
            }
            if (short_mode != 2u) {
                for (unsigned i = 0; i < 6; ++i) {
                    if ((i & 1u) == 0u) {
                        pwmv2_force_output(HPM_PWM0, (pwm_channel_t)i, pwm_force_output_0, false);
                        pwmv2_force_update_time_by_shadow(
                            HPM_PWM0, (pwm_channel_t)i, pwm_force_update_shadow_immediately);
                        pwmv2_set_force_update_time(
                            HPM_PWM0, (pwm_channel_t)i, pwm_force_immediately);
                        pwmv2_enable_force_by_software(HPM_PWM0, (pwm_channel_t)i);
                    }
                }
            }
            pwmv2_shadow_register_lock(HPM_PWM0);
            if (short_mode != 2u) {
                HPM_PWM0->GLB_CTRL = (HPM_PWM0->GLB_CTRL & ~PWMV2_GLB_CTRL_SW_FORCE_SET(0x3fu)) |
                                     PWMV2_GLB_CTRL_SW_FORCE_SET(0x15u);
                platform_fence();
                short_mode = 2u;
            }
        } else if (short_mode != 3u) {
            pwmv2_shadow_register_unlock(HPM_PWM0);
            for (unsigned i = 0; i < 6; ++i) {
                pwmv2_force_output(HPM_PWM0,
                                   (pwm_channel_t)i,
                                   (i & 1u) ? pwm_force_output_1 : pwm_force_output_0,
                                   false);
                pwmv2_force_update_time_by_shadow(
                    HPM_PWM0, (pwm_channel_t)i, pwm_force_update_shadow_immediately);
                pwmv2_set_force_update_time(HPM_PWM0, (pwm_channel_t)i, pwm_force_immediately);
                pwmv2_enable_force_by_software(HPM_PWM0, (pwm_channel_t)i);
            }
            pwmv2_shadow_register_lock(HPM_PWM0);
            HPM_PWM0->GLB_CTRL |= PWMV2_GLB_CTRL_SW_FORCE_SET(0x3fu);
            platform_fence();
            short_mode = 3u;
        }
        if (!gate_driver_set_enabled(true)) {
            board_gate_off();
            return;
        }
        gate_on = true;
        return;
    }
    if (!board_duty_valid(&config, duty)) {
        board_gate_off();
        sticky_faults |= FAULT_NUMERIC;
        return;
    }
    uint32_t a[3], b[3];
    for (unsigned i = 0; i < 3; ++i) {
        const uint32_t half = board_pwm_compare(duty[i], half_period_f, 1u, half_period_u - 1u);
        a[i] = half_period_u - half;
        b[i] = half_period_u + half;
    }
    pwmv2_shadow_register_unlock(HPM_PWM0);
    for (unsigned i = 0; i < 3; ++i) {
        pwmv2_set_shadow_val(HPM_PWM0, 1 + 2 * i, a[i], 0, false);
        pwmv2_set_shadow_val(HPM_PWM0, 2 + 2 * i, b[i], 0, false);
    }
    pwmv2_shadow_register_lock(HPM_PWM0);
    if (HPM_PWM0->GLB_CTRL & PWMV2_GLB_CTRL_SW_FORCE_MASK)
        HPM_PWM0->GLB_CTRL &= ~PWMV2_GLB_CTRL_SW_FORCE_SET(0x3fu);
    if (!gate_driver_set_enabled(true)) {
        board_gate_off();
        return;
    }
    gate_on = true;
}

static inline void clear_adc_samples(void) {
    const adc16_pmt_dma_data_t zero = {0};
    for (unsigned a = 0; a < 2; ++a) {
        for (unsigned i = 0; i < 3; ++i)
            samples[a][i] = zero;
    }
}

static inline void resync_adc(uint32_t now, uint8_t remaining) {
    board_gate_off();
    pending = 0;
    sticky_faults = 0;
    clear_adc_samples();
    platform_fence();
    adc16_clear_status_flags(HPM_ADC0, UINT32_MAX);
    adc16_clear_status_flags(HPM_ADC1, UINT32_MAX);
    last_frame = now;
    resync_frames = remaining;
}

static inline uint32_t adc_flags_and_faults(uint32_t flags, unsigned index, uint32_t *faults) {
    if (flags & (adc16_event_trig_hw_conflict | adc16_event_dma_fifo_full))
        *faults |= FAULT_ADC;
    if (flags & adc16_event_trig_complete) {
        if (pending & (1u << index))
            *faults |= FAULT_ADC;
        return 1u << index;
    }
    return 0u;
}

PLATFORM_RAMFUNC static void adc_irq(ADC16_Type *adc, unsigned index) {
    if (!resync_frames && pending != 3u && adc16_get_status_flags(adc) == 0u)
        return;
    const uint32_t interrupt_started_ticks = platform_counter_read();
    const uint32_t now = board_now_us();
    const uint32_t elapsed = sequence ? (uint32_t)(now - last_frame) : 0u;
    const bool overdue = sequence && elapsed > BOARD_FRAME_TIMEOUT_US;
    const BoardAdcResync action =
        board_adc_resync_step(gate_on, overdue, elapsed, period_us / 4u, &resync_frames, 1u);
    if (action == BOARD_ADC_RESYNC_RESET) {
        resync_adc(now, resync_frames);
        return;
    }
    if (action == BOARD_ADC_RESYNC_WAIT) {
        const unsigned other = index ^ 1u;
        ADC16_Type *const other_adc = other ? HPM_ADC1 : HPM_ADC0;
        const uint32_t flags = adc16_get_status_flags(adc);
        if (flags) {
            adc16_clear_status_flags(adc, flags);
            if (flags & adc16_event_trig_complete)
                pending |= 1u << index;
        }
        if (pending != 3u) {
            const uint32_t other_flags = adc16_get_status_flags(other_adc);
            if (other_flags) {
                adc16_clear_status_flags(other_adc, other_flags);
                if (other_flags & adc16_event_trig_complete)
                    pending |= 1u << other;
            }
        }
        if (pending == 3u)
            resync_adc(now, (uint8_t)(resync_frames - 1u));
        return;
    }
    if (action == BOARD_ADC_RESYNC_FAULT) {
        sticky_faults |= FAULT_ADC;
        board_gate_off();
    }
    const unsigned other = index ^ 1u;
    ADC16_Type *const other_adc = other ? HPM_ADC1 : HPM_ADC0;
    const uint32_t flags = adc16_get_status_flags(adc);
    uint32_t frame_faults = 0u;
    uint32_t ready = pending;
    if (flags)
        ready |= adc_flags_and_faults(flags, index, &frame_faults);
    uint32_t other_flags = 0u;
    if (ready != 3u) {
        other_flags = adc16_get_status_flags(other_adc);
        if (other_flags)
            ready |= adc_flags_and_faults(other_flags, other, &frame_faults);
    }
    if (ready != 3u) {
        if (flags)
            adc16_clear_status_flags(adc, flags);
        if (other_flags)
            adc16_clear_status_flags(other_adc, other_flags);
        if (frame_faults) {
            sticky_faults |= frame_faults;
            board_gate_off();
        }
        pending = ready;
        return;
    }
    pending = 0;
    platform_fence();
    adc16_pmt_dma_data_t snapshot[2][3];
    const adc16_pmt_dma_data_t zero = {0};
    for (unsigned a = 0; a < 2; ++a) {
        for (unsigned i = 0; i < 3; ++i) {
            snapshot[a][i] = samples[a][i];
            samples[a][i] = zero;
        }
    }
    platform_fence();
    if (flags)
        adc16_clear_status_flags(adc, flags);
    if (other_flags)
        adc16_clear_status_flags(other_adc, other_flags);
    const uint32_t previous_faults = sticky_faults | frame_faults;
    sticky_faults = 0;
    for (unsigned a = 0; a < 2; ++a) {
        for (unsigned i = 0; i < 3; ++i) {
            if (snapshot[a][i].adc_ch != active_channels[a][i] || snapshot[a][i].trig_ch != 0 ||
                snapshot[a][i].seq_num != i || snapshot[a][i].cycle_bit != 1u)
                sticky_faults |= FAULT_ADC;
        }
    }
    if (overdue)
        sticky_faults |= FAULT_TIMING;
    last_frame = now;
    temperatures[0] = snapshot[0][2].result;
    temperatures[1] = snapshot[1][2].result;
    temperature_sample_time = now;
    const float inv_full = 1.0f / 65535.0f;
    BoardFrame frame = {
        .phase_adc = {(float)snapshot[0][0].result * inv_full,
                      (float)snapshot[1][0].result * inv_full,
                      (float)snapshot[0][1].result * inv_full},
        .bus_v = (float)snapshot[1][1].result * bus_v_scale,
        .now_us = now,
        .sequence = board_record_frame(&sequence),
        .source_faults = (previous_faults | sticky_faults) & BOARD_FAULT_MASK,
        .hardware_fault = gate_driver_fault(),
        .inverter_temperature_c = temperature_c[0],
        .motor_temperature_c = temperature_c[1],
        .inverter_temperature_valid =
            temperature_valid[0] && (uint32_t)(now - temperature_time) <= TEMPERATURE_FRESH_US,
        .motor_temperature_valid =
            temperature_valid[1] && (uint32_t)(now - temperature_time) <= TEMPERATURE_FRESH_US};
    if ((previous_faults | sticky_faults) & FAULT_ADC) {
        frame.phase_adc[0] = NAN;
        frame.inverter_temperature_valid = false;
        frame.motor_temperature_valid = false;
    }
    if (previous_faults | sticky_faults)
        board_gate_off();
    board_control_frame(&frame);
    board_control_timing(interrupt_started_ticks);
}

PLATFORM_RAMFUNC void ytd_adc0_isr(void) {
    adc_irq(HPM_ADC0, 0);
}
SDK_DECLARE_EXT_ISR_M(IRQn_ADC0, ytd_adc0_isr)

PLATFORM_RAMFUNC void ytd_adc1_isr(void) {
    adc_irq(HPM_ADC1, 1);
}
SDK_DECLARE_EXT_ISR_M(IRQn_ADC1, ytd_adc1_isr)

void board_poll(void) {
    gate_driver_service(board_now_us());
    if (running && (BOARD_FAULT_MASK & FAULT_TIMING) &&
        board_frame_overdue(&last_frame, BOARD_FRAME_TIMEOUT_US)) {
        const uint32_t key = platform_irq_save();
        if (running && board_frame_overdue(&last_frame, BOARD_FRAME_TIMEOUT_US)) {
            if (gate_on)
                sticky_faults |= FAULT_TIMING;
            board_gate_off();
        }
        platform_irq_restore(key);
    }
}

void board_temperature_poll(void) {
    uint16_t raw[2];
    uint32_t irq = platform_irq_save();
    raw[0] = temperatures[0];
    raw[1] = temperatures[1];
    const uint32_t sampled = temperature_sample_time;
    platform_irq_restore(irq);
    const bool fresh = (uint32_t)(board_now_us() - sampled) <= TEMPERATURE_FRESH_US;
    float values[2] = {0};
    bool valid[2];
    for (unsigned i = 0; i < 2; ++i) {
        const uint32_t override = hardware_runtime_ntc_model(i);
        const uint32_t model = override ? override : config.temperature_models[i];
        valid[i] = fresh && ntc_temperature(model,
                                            (float)raw[i] / 65535.0f,
                                            config.temperature_divider_ohm[i],
                                            &values[i]);
    }
    irq = platform_irq_save();
    for (unsigned i = 0; i < 2; ++i) {
        temperature_c[i] = values[i];
        temperature_valid[i] = valid[i];
    }
    temperature_time = sampled;
    platform_irq_restore(irq);
}
