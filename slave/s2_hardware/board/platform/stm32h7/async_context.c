#include "async_context.h"
#include "platform.h"
#include <string.h>

static AsyncContext *volatile active;

__attribute__((naked, noinline)) static void context_switch(uint32_t **outgoing
                                                            __attribute__((unused)),
                                                            uint32_t **incoming
                                                            __attribute__((unused))) {
    __asm volatile("mrs r2, primask\n"
                   "cpsid i\n"
                   "push {r4-r11, r12, lr}\n"
                   "vpush {d8-d15}\n"
                   "str sp, [r0]\n"
                   "ldr sp, [r1]\n"
                   "vpop {d8-d15}\n"
                   "pop {r4-r11, r12, lr}\n"
                   "msr primask, r2\n"
                   "bx lr\n" ::
                       : "memory");
}

static _Noreturn void enter(void) {
    active->entry();
    active->finished = true;
    for (;;)
        async_context_yield();
}

bool async_context_start(AsyncContext *context,
                         uint32_t *stack,
                         size_t words,
                         void (*entry)(void)) {
    if (!context || !stack || !entry || words < 128u || ((uintptr_t)stack & 7u) || (words & 1u) ||
        active == context)
        return false;
    memset(context, 0, sizeof *context);
    memset(stack, 0, words * sizeof *stack);
    for (unsigned n = 0; n < 8u; ++n)
        stack[n] = 0x8a53c16du;
    context->guard = stack;
    context->stack = stack + words - 26u;
    context->stack[25] = (uint32_t)(uintptr_t)enter;
    context->entry = entry;
    return true;
}

void async_context_resume(AsyncContext *context, uint32_t now_us) {
    if (active || !context || context->finished || context->failed || !context->entry ||
        __get_IPSR() || __get_PRIMASK())
        return;
    for (unsigned n = 0; n < 8u; ++n)
        if (context->guard[n] != 0x8a53c16du) {
            context->failed = true;
            return;
        }
    if (context->waiting && context->waiting->status == IO_PENDING)
        return;
    if (context->delay_us && (uint32_t)(now_us - context->delay_start_us) < context->delay_us)
        return;
    context->delay_us = 0;
    active = context;
    context_switch(&context->caller, &context->stack);
    active = NULL;
}

void async_context_yield(void) {
    AsyncContext *context = active;
    if (!context || __get_IPSR() || __get_PRIMASK())
        return;
    active = NULL;
    context_switch(&context->stack, &context->caller);
}

void async_context_wait(const IoTransfer *transfer) {
    if (!active || !transfer)
        return;
    active->waiting = transfer;
    while (transfer->status == IO_PENDING)
        async_context_yield();
    active->waiting = NULL;
}

void async_context_delay(uint32_t now_us, uint32_t delay_us) {
    if (!active || !delay_us)
        return;
    active->delay_start_us = now_us;
    active->delay_us = delay_us;
    async_context_yield();
}

_Noreturn void async_context_fail(void) {
    if (active)
        active->failed = true;
    for (;;) {
        if (!active || __get_IPSR() || __get_PRIMASK())
            NVIC_SystemReset();
        async_context_yield();
    }
}
