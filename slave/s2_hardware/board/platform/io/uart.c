#include "uart_port.h"
#include "platform.h"
#include <string.h>

static uint32_t (*receive_clock_us)(void);

bool uart_set_receiver(uint8_t instance, UartReceiver receiver, void *context) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready)
        return false;
    const uint32_t key = platform_irq_save();
    port->receiver_context = context;
    port->receiver = receiver;
    platform_irq_restore(key);
    return true;
}

void uart_set_clock(uint32_t (*clock_us)(void)) {
    const uint32_t key = platform_irq_save();
    receive_clock_us = clock_us;
    platform_irq_restore(key);
}

bool uart_start(const UartConfig *config, uint32_t kernel_hz) {
    if (!config || !config->baud)
        return false;
    const uint32_t key = platform_irq_save();
    const bool opened = uart_port_open(config, kernel_hz);
    UartPort *port = uart_port_get(config->instance);
    if (opened && port) {
        memset(port, 0, sizeof *port);
        port->baud = config->baud;
        port->ready = true;
    }
    platform_irq_restore(key);
    return opened && port;
}

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity) {
    return uart_read_timed(instance, bytes, NULL, capacity);
}

size_t uart_read_timed(uint8_t instance, uint8_t *bytes, uint32_t *received_us, size_t capacity) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready || !bytes || port->errors)
        return 0;
    const uint32_t head = port->head;
    platform_fence();
    uint32_t tail = port->tail;
    size_t count = 0;
    while (tail != head && count < capacity) {
        const uint32_t index = tail++ & (UART_RX_CAPACITY - 1u);
        bytes[count] = port->rx[index];
        if (received_us)
            received_us[count] = port->received_us[index];
        ++count;
    }
    platform_fence();
    port->tail = tail;
    return count;
}

PLATFORM_RAMFUNC bool uart_submit(
    uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us, uint32_t timeout_us) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready || !bytes || !size || size > UART_TX_CAPACITY)
        return false;
    const uint32_t key = platform_irq_save();
    bool accepted = false;
    if (!port->errors && uart_port_idle(instance) &&
        io_begin(&port->transfer, size, now_us, timeout_us)) {
        memcpy(port->tx, bytes, size);
        platform_fence();
        uart_port_transmit(instance);
        accepted = true;
    }
    platform_irq_restore(key);
    return accepted;
}

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us) {
    const UartPort *port = uart_port_get(instance);
    if (!port || !port->ready || !port->baud || size > UART_TX_CAPACITY)
        return false;
    const uint64_t duration = ((uint64_t)size * 10000000u + port->baud - 1u) / port->baud;
    if (duration + 2000u > INT32_MAX)
        return false;
    return uart_submit(instance, bytes, size, now_us, (uint32_t)duration + 2000u);
}

PLATFORM_RAMFUNC void uart_service(uint8_t instance, uint32_t now_us) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready)
        return;
    const uint32_t key = platform_irq_save();
    if (io_expired(&port->transfer, now_us)) {
        uart_port_abort(instance);
        port->errors |= UART_ERROR_TIMEOUT;
    }
    platform_irq_restore(key);
}

PLATFORM_RAMFUNC uint32_t uart_errors(uint8_t instance) {
    const UartPort *port = uart_port_get(instance);
    return port && port->ready ? port->errors : UART_ERROR_TRANSMIT;
}

PLATFORM_RAMFUNC bool uart_busy(uint8_t instance) {
    const UartPort *port = uart_port_get(instance);
    return !port || !port->ready || port->transfer.status == IO_PENDING ||
           !uart_port_idle(instance);
}

PLATFORM_RAMFUNC bool uart_failed(uint8_t instance) {
    return uart_errors(instance) != 0;
}

void uart_cancel(uint8_t instance) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready)
        return;
    const uint32_t key = platform_irq_save();
    if (port->transfer.status == IO_PENDING) {
        uart_port_abort(instance);
        io_finish(&port->transfer, IO_CANCELLED);
    }
    platform_irq_restore(key);
}

PLATFORM_RAMFUNC void uart_recover(uint8_t instance) {
    UartPort *port = uart_port_get(instance);
    if (!port || !port->ready)
        return;
    const uint32_t key = platform_irq_save();
    uart_port_abort(instance);
    uart_port_reset(instance);
    port->tail = port->head;
    port->errors = 0;
    port->transfer = (IoTransfer){0};
    platform_irq_restore(key);
}

PLATFORM_RAMFUNC void uart_port_receive(UartPort *port, uint8_t byte) {
    const uint32_t head = port->head;
    if (port->errors)
        return;
    const uint32_t received_us = receive_clock_us ? receive_clock_us() : 0;
    if (port->receiver && port->receiver(port->receiver_context, byte, received_us))
        return;
    if (head - port->tail >= UART_RX_CAPACITY) {
        uart_port_error(port, UART_ERROR_BUFFER);
        return;
    }
    const uint32_t index = head & (UART_RX_CAPACITY - 1u);
    port->rx[index] = byte;
    port->received_us[index] = received_us;
    platform_fence();
    port->head = head + 1u;
}

PLATFORM_RAMFUNC void uart_port_error(UartPort *port, uint32_t errors) {
    port->errors |= errors;
    io_finish(&port->transfer, IO_ERROR);
}

PLATFORM_RAMFUNC bool uart_port_next(UartPort *port, uint8_t *byte) {
    const size_t count = port->transfer.transferred;
    if (port->transfer.status != IO_PENDING || count >= port->transfer.size)
        return false;
    *byte = port->tx[count];
    port->transfer.transferred = count + 1u;
    return true;
}

PLATFORM_RAMFUNC void uart_port_complete(UartPort *port) {
    io_finish(&port->transfer, IO_COMPLETE);
    if (port->transfer.status == IO_ERROR)
        port->errors |= UART_ERROR_TRANSMIT;
}
