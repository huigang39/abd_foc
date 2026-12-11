#ifndef ABD_HARDWARE_BOARD_PLATFORM_HPM5E_UART_BINDING_H
#define ABD_HARDWARE_BOARD_PLATFORM_HPM5E_UART_BINDING_H

#include "uart.h"
#include "hpm_clock_drv.h"
#include "hpm_soc.h"

typedef struct {
    UART_Type *registers;
    clock_name_t clock;
    clk_src_t clock_source;
    uint32_t clock_hz, clock_divider;
    uint32_t tx_pad, rx_pad, de_pad, tx_function, rx_function, de_function;
} HpmUartBinding;

bool board_uart_binding(const UartConfig *config, HpmUartBinding *binding);

#endif
