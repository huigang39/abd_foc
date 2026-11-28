#ifndef UART_H
#define UART_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint8_t instance;
    uint32_t baud;
    uint8_t tx_port, tx_pin, rx_port, rx_pin;
    bool rs485;
    uint8_t de_port, de_pin;
} UartConfig;

bool uart_start(const UartConfig *config, uint32_t kernel_hz);

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity);

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size);

void uart_service(uint8_t instance);
bool uart_busy(uint8_t instance);

bool uart_failed(uint8_t instance);
void uart_recover(uint8_t instance);
#endif
