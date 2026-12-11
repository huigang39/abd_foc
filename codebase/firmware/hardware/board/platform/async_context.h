#ifndef ABD_HARDWARE_BOARD_PLATFORM_ASYNC_CONTEXT_H
#define ABD_HARDWARE_BOARD_PLATFORM_ASYNC_CONTEXT_H

#include "async_io.h"

typedef struct {
    uint32_t *stack, *caller, *guard;
    void (*entry)(void);
    const IoTransfer *waiting;
    uint32_t delay_start_us, delay_us;
    bool finished, failed;
} AsyncContext;

bool async_context_start(AsyncContext *context, uint32_t *stack, size_t words, void (*entry)(void));
void async_context_resume(AsyncContext *context, uint32_t now_us);
void async_context_yield(void);
void async_context_wait(const IoTransfer *transfer);
void async_context_delay(uint32_t now_us, uint32_t delay_us);
_Noreturn void async_context_fail(void);

#endif
