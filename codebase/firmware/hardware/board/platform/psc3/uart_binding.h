#ifndef ABD_HARDWARE_BOARD_PLATFORM_PSC3_UART_BINDING_H
#define ABD_HARDWARE_BOARD_PLATFORM_PSC3_UART_BINDING_H

#include "uart.h"
#include "cy_pdl.h"

/* Logical RS-485 ports exposed by the PSC3 board binding. */
#define PSC3_UART_PORT_COUNT 2u

typedef struct {
    CySCB_Type *base;
    const cy_stc_scb_uart_config_t *configuration;
    uint32_t clock_hz;
    IRQn_Type irq;
    uint8_t priority;
} Psc3UartBinding;

bool board_uart_binding(const UartConfig *config, Psc3UartBinding *binding);

#endif
