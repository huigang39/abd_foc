#ifndef ABD_HARDWARE_BOARD_PLATFORM_ASYNC_IO_H
#define ABD_HARDWARE_BOARD_PLATFORM_ASYNC_IO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    IO_IDLE,
    IO_PENDING,
    IO_COMPLETE,
    IO_CANCELLED,
    IO_TIMEOUT,
    IO_ERROR
} IoStatus;

typedef struct {
    volatile IoStatus status;
    volatile size_t transferred;
    size_t size;
    uint32_t started_us, timeout_us;
} IoTransfer;

static inline bool
io_begin(IoTransfer *transfer, size_t size, uint32_t now_us, uint32_t timeout_us) {
    if (!size || !timeout_us || timeout_us > INT32_MAX || transfer->status == IO_PENDING)
        return false;
    transfer->size = size;
    transfer->transferred = 0;
    transfer->started_us = now_us;
    transfer->timeout_us = timeout_us;
    transfer->status = IO_PENDING;
    return true;
}

static inline void io_finish(IoTransfer *transfer, IoStatus status) {
    if (transfer->status == IO_PENDING)
        transfer->status =
            status == IO_COMPLETE && transfer->transferred != transfer->size ? IO_ERROR : status;
}

static inline bool io_expired(IoTransfer *transfer, uint32_t now_us) {
    if (transfer->status != IO_PENDING ||
        (uint32_t)(now_us - transfer->started_us) < transfer->timeout_us)
        return false;
    transfer->status = IO_TIMEOUT;
    return true;
}

#endif
