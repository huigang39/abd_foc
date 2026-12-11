#ifndef ABD_HARDWARE_BOARD_PLATFORM_UART_H
#define ABD_HARDWARE_BOARD_PLATFORM_UART_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "async_io.h"

enum {
    UART_ERROR_PARITY = 1u,
    UART_ERROR_FRAME = 2u,
    UART_ERROR_OVERRUN = 4u,
    UART_ERROR_BUFFER = 8u,
    UART_ERROR_TIMEOUT = 16u,
    UART_ERROR_TRANSMIT = 32u
};

typedef struct {
    uint8_t instance;
    uint32_t baud;
    uint8_t tx_port, tx_pin, rx_port, rx_pin;
    bool rs485;
    uint8_t de_port, de_pin;
} UartConfig;

bool uart_start(const UartConfig *config, uint32_t kernel_hz);
void uart_set_clock(uint32_t (*clock_us)(void));
typedef bool (*UartReceiver)(void *context, uint8_t byte, uint32_t received_us);
bool uart_set_receiver(uint8_t instance, UartReceiver receiver, void *context);

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity);
size_t uart_read_timed(uint8_t instance, uint8_t *bytes, uint32_t *received_us, size_t capacity);

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us);
bool uart_submit(
    uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us, uint32_t timeout_us);
IoStatus uart_status(uint8_t instance);
uint32_t uart_errors(uint8_t instance);
void uart_cancel(uint8_t instance);

void uart_service(uint8_t instance, uint32_t now_us);
bool uart_busy(uint8_t instance);

bool uart_failed(uint8_t instance);
void uart_recover(uint8_t instance);

#endif
