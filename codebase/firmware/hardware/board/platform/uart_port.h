#ifndef ABD_HARDWARE_BOARD_PLATFORM_UART_PORT_H
#define ABD_HARDWARE_BOARD_PLATFORM_UART_PORT_H

#include "uart.h"

#define UART_RX_CAPACITY 512u
#define UART_TX_CAPACITY 128u

typedef struct {
    uint8_t rx[UART_RX_CAPACITY], tx[UART_TX_CAPACITY];
    uint32_t received_us[UART_RX_CAPACITY];
    volatile uint32_t head, tail, errors;
    IoTransfer transfer;
    uint32_t baud;
    UartReceiver receiver;
    void *receiver_context;
    bool ready;
} UartPort;

UartPort *uart_port_get(uint8_t instance);
bool uart_port_open(const UartConfig *config, uint32_t kernel_hz);
bool uart_port_idle(uint8_t instance);
void uart_port_transmit(uint8_t instance);
void uart_port_abort(uint8_t instance);
void uart_port_reset(uint8_t instance);
void uart_port_receive(UartPort *port, uint8_t byte);
void uart_port_error(UartPort *port, uint32_t errors);
bool uart_port_next(UartPort *port, uint8_t *byte);
void uart_port_complete(UartPort *port);

#endif
