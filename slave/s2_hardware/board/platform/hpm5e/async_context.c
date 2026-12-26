#include "async_context.h"
#include "ethercat_platform.h"
#include "hpm_soc.h"
#include <string.h>

static AsyncContext *volatile active;

__attribute__((naked, noinline, noipa)) static void context_switch(uint32_t **outgoing
                                                                   __attribute__((unused)),
                                                                   uint32_t **incoming
                                                                   __attribute__((unused))) {
    __asm volatile("csrrci t0, mstatus, 8\n"
                   "addi sp, sp, -160\n"
                   "sw ra, 0(sp)\n"
                   "sw s0, 4(sp)\n"
                   "sw s1, 8(sp)\n"
                   "sw s2, 12(sp)\n"
                   "sw s3, 16(sp)\n"
                   "sw s4, 20(sp)\n"
                   "sw s5, 24(sp)\n"
                   "sw s6, 28(sp)\n"
                   "sw s7, 32(sp)\n"
                   "sw s8, 36(sp)\n"
                   "sw s9, 40(sp)\n"
                   "sw s10, 44(sp)\n"
                   "sw s11, 48(sp)\n"
                   "fsd fs0, 56(sp)\n"
                   "fsd fs1, 64(sp)\n"
                   "fsd fs2, 72(sp)\n"
                   "fsd fs3, 80(sp)\n"
                   "fsd fs4, 88(sp)\n"
                   "fsd fs5, 96(sp)\n"
                   "fsd fs6, 104(sp)\n"
                   "fsd fs7, 112(sp)\n"
                   "fsd fs8, 120(sp)\n"
                   "fsd fs9, 128(sp)\n"
                   "fsd fs10, 136(sp)\n"
                   "fsd fs11, 144(sp)\n"
                   "sw sp, 0(a0)\n"
                   "lw sp, 0(a1)\n"
                   "fld fs0, 56(sp)\n"
                   "fld fs1, 64(sp)\n"
                   "fld fs2, 72(sp)\n"
                   "fld fs3, 80(sp)\n"
                   "fld fs4, 88(sp)\n"
                   "fld fs5, 96(sp)\n"
                   "fld fs6, 104(sp)\n"
                   "fld fs7, 112(sp)\n"
                   "fld fs8, 120(sp)\n"
                   "fld fs9, 128(sp)\n"
                   "fld fs10, 136(sp)\n"
                   "fld fs11, 144(sp)\n"
                   "lw ra, 0(sp)\n"
                   "lw s0, 4(sp)\n"
                   "lw s1, 8(sp)\n"
                   "lw s2, 12(sp)\n"
                   "lw s3, 16(sp)\n"
                   "lw s4, 20(sp)\n"
                   "lw s5, 24(sp)\n"
                   "lw s6, 28(sp)\n"
                   "lw s7, 32(sp)\n"
                   "lw s8, 36(sp)\n"
                   "lw s9, 40(sp)\n"
                   "lw s10, 44(sp)\n"
                   "lw s11, 48(sp)\n"
                   "addi sp, sp, 160\n"
                   "andi t0, t0, 8\n"
                   "csrs mstatus, t0\n"
                   "ret\n" ::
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
    uint32_t *top = (uint32_t *)((uintptr_t)(stack + words) & ~(uintptr_t)15u);
    if (top <= stack + 48u)
        return false;
    context->guard = stack;
    context->stack = top - 40u;
    context->stack[0] = (uint32_t)(uintptr_t)enter;
    context->entry = entry;
    return true;
}

void async_context_resume(AsyncContext *context, uint32_t now_us) {
    if ((read_csr(CSR_MSTATUS) & CSR_MSTATUS_MIE_MASK) == 0u)
        return;
    if (active || !context || context->finished || context->failed || !context->entry)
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
    if ((read_csr(CSR_MSTATUS) & CSR_MSTATUS_MIE_MASK) == 0u)
        return;
    AsyncContext *context = active;
    if (!context)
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
        if (!active || (read_csr(CSR_MSTATUS) & CSR_MSTATUS_MIE_MASK) == 0u)
            ethercat_platform_restart();
        async_context_yield();
    }
}
