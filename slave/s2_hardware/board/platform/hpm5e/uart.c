#include "uart_port.h"
#include "gpio.h"
#include "platform.h"
#include "hpm_clock_drv.h"
#include "hpm_interrupt.h"
#include "hpm_iomux.h"
#include "hpm_soc.h"
#include "hpm_uart_drv.h"
#include "uart_binding.h"

typedef struct {
    UartPort port;
    UART_Type *registers;
    UartConfig config;
} UartState;

static UartState ports[8];

PLATFORM_RAMFUNC UartPort *uart_port_get(uint8_t instance) {
    return instance < 8u ? &ports[instance].port : NULL;
}

bool uart_port_open(const UartConfig *config, uint32_t clock) {
    HpmUartBinding binding;
    if (config->instance >= 8u || !config->rs485 || !board_uart_binding(config, &binding) ||
        !binding.registers || !binding.clock_divider || clock != binding.clock_hz)
        return false;
    UartState *state = &ports[config->instance];
    intc_m_disable_irq(IRQn_UART0 + config->instance);
    state->port.ready = false;
    state->config = *config;
    state->registers = binding.registers;
    clock_add_to_group(binding.clock, 0);
    if (clock_set_source_divider(binding.clock, binding.clock_source, binding.clock_divider) !=
        status_success)
        return false;
    HPM_IOC->PAD[binding.tx_pad].FUNC_CTL = binding.tx_function;
    HPM_IOC->PAD[binding.rx_pad].FUNC_CTL = binding.rx_function;
    HPM_IOC->PAD[binding.rx_pad].PAD_CTL = IOC_PAD_PAD_CTL_PE_SET(1) | IOC_PAD_PAD_CTL_PS_SET(1);
    HPM_IOC->PAD[binding.de_pad].FUNC_CTL = binding.de_function;
    uart_config_t hardware;
    uart_default_config(state->registers, &hardware);
    hardware.src_freq_in_hz = clock;
    hardware.baudrate = config->baud;
    hardware.fifo_enable = true;
    hardware.rx_fifo_level = uart_rx_fifo_trg_not_empty;
    hardware.tx_fifo_level = uart_tx_fifo_trg_not_full;
    hardware.txidle_config.detect_enable = true;
    hardware.txidle_config.detect_irq_enable = false;
    hardware.txidle_config.idle_cond = uart_rxline_idle_cond_state_machine_idle;
    hardware.txidle_config.threshold = 1u;
    if (uart_init(state->registers, &hardware) != status_success)
        return false;
#if defined(HPM_IP_FEATURE_UART_DE_DELAY) && (HPM_IP_FEATURE_UART_DE_DELAY == 1)
    uart_set_de_delay_before_start_bit(state->registers, 0);
    uart_set_de_delay_after_stop_bit(state->registers, 0);
#endif
    uart_enable_irq(state->registers, uart_intr_rx_data_avail_or_timeout | uart_intr_rx_line_stat);
    intc_m_enable_irq_with_priority(IRQn_UART0 + config->instance, 1u);
    return true;
}

PLATFORM_RAMFUNC bool uart_port_idle(uint8_t instance) {
    return (ports[instance].registers->LSR & UART_LSR_TEMT_MASK) != 0;
}

PLATFORM_RAMFUNC void uart_port_transmit(uint8_t instance) {
    UartState *state = &ports[instance];
    UartPort *port = &state->port;
    UART_Type *uart = state->registers;
    uart_clear_txline_idle_flag(uart);
    for (unsigned n = 0; n < UART_SOC_FIFO_SIZE && (uart->LSR & UART_LSR_THRE_MASK); ++n) {
        uint8_t byte;
        if (!uart_port_next(port, &byte))
            break;
        uart_write_byte(uart, byte);
    }
    if (port->transfer.transferred == port->transfer.size)
        uart_enable_irq(uart, uart_intr_tx_line_idle);
    else
        uart_enable_irq(uart, uart_intr_tx_slot_avail);
}

PLATFORM_RAMFUNC void uart_port_abort(uint8_t instance) {
    UartState *state = &ports[instance];
    uart_disable_irq(state->registers, uart_intr_tx_slot_avail | uart_intr_tx_line_idle);
    uart_reset_tx_fifo(state->registers);
    uart_clear_txline_idle_flag(state->registers);
}

PLATFORM_RAMFUNC void uart_port_reset(uint8_t instance) {
    UartState *state = &ports[instance];
    uart_reset_rx_fifo(state->registers);
    (void)state->registers->LSR;
}

PLATFORM_RAMFUNC static void uart_interrupt(uint8_t instance) {
    UartState *state = &ports[instance];
    UartPort *port = &state->port;
    UART_Type *uart = state->registers;
    if (!port->ready)
        return;
    const uint32_t status = uart->LSR;
    uint32_t errors = 0;
    if (status & UART_LSR_PE_MASK)
        errors |= UART_ERROR_PARITY;
    if (status & (UART_LSR_FE_MASK | UART_LSR_LBREAK_MASK | UART_LSR_ERRF_MASK))
        errors |= UART_ERROR_FRAME;
    if (status & UART_LSR_OE_MASK)
        errors |= UART_ERROR_OVERRUN;
    if (errors)
        uart_port_error(port, errors);
    for (unsigned n = 0; n < UART_SOC_FIFO_SIZE && (uart->LSR & UART_LSR_DR_MASK); ++n)
        uart_port_receive(port, uart_read_byte(uart));
    if (port->errors) {
        uart_port_abort(instance);
        return;
    }
    if (uart->IER & uart_intr_tx_slot_avail) {
        for (unsigned n = 0; n < UART_SOC_FIFO_SIZE && (uart->LSR & UART_LSR_THRE_MASK); ++n) {
            uint8_t byte;
            if (!uart_port_next(port, &byte))
                break;
            uart_write_byte(uart, byte);
        }
        if (port->transfer.transferred == port->transfer.size) {
            uart_disable_irq(uart, uart_intr_tx_slot_avail);
            uart_clear_txline_idle_flag(uart);
            uart_enable_irq(uart, uart_intr_tx_line_idle);
        }
    }
    if ((uart->IER & uart_intr_tx_line_idle) && uart_is_txline_idle(uart)) {
        uart_clear_txline_idle_flag(uart);
        if (uart->LSR & UART_LSR_TEMT_MASK) {
            uart_disable_irq(uart, uart_intr_tx_line_idle);
            uart_port_complete(port);
        }
    }
}

PLATFORM_RAMFUNC void uart0_interrupt(void) {
    uart_interrupt(0u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART0, uart0_interrupt)

PLATFORM_RAMFUNC void uart1_interrupt(void) {
    uart_interrupt(1u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART1, uart1_interrupt)

PLATFORM_RAMFUNC void uart2_interrupt(void) {
    uart_interrupt(2u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART2, uart2_interrupt)

PLATFORM_RAMFUNC void uart3_interrupt(void) {
    uart_interrupt(3u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART3, uart3_interrupt)

PLATFORM_RAMFUNC void uart4_interrupt(void) {
    uart_interrupt(4u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART4, uart4_interrupt)

PLATFORM_RAMFUNC void uart5_interrupt(void) {
    uart_interrupt(5u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART5, uart5_interrupt)

PLATFORM_RAMFUNC void uart6_interrupt(void) {
    uart_interrupt(6u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART6, uart6_interrupt)

PLATFORM_RAMFUNC void uart7_interrupt(void) {
    uart_interrupt(7u);
}
SDK_DECLARE_EXT_ISR_M(IRQn_UART7, uart7_interrupt)
