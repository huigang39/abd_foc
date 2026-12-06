#include "uart_port.h"
#include "uart_binding.h"
#include "platform.h"

typedef struct {
    UartPort port;
    CySCB_Type *base;
    cy_stc_scb_uart_context_t context;
    IRQn_Type irq;
} UartState;

static UartState ports[CY_IP_MXSCB_INSTANCES];

static UartState *state_of(uint8_t instance) {
    return instance >= 1u && instance <= CY_IP_MXSCB_INSTANCES ? &ports[instance - 1u] : NULL;
}

UartPort *uart_port_get(uint8_t instance) {
    UartState *state = state_of(instance);
    return state ? &state->port : NULL;
}

static void uart_interrupt(UartState *state) {
    UartPort *port = &state->port;
    CySCB_Type *base = state->base;
    const uint32_t flags = Cy_SCB_UART_GetRxFifoStatus(base);
    uint32_t errors = 0;
    if (flags & CY_SCB_UART_RX_OVERFLOW)
        errors |= UART_ERROR_OVERRUN;
    if (flags & CY_SCB_UART_RX_ERR_FRAME)
        errors |= UART_ERROR_FRAME;
    if (flags & CY_SCB_UART_RX_ERR_PARITY)
        errors |= UART_ERROR_PARITY;
    if (errors)
        uart_port_error(port, errors);
    for (unsigned n = 0; n < 64u && Cy_SCB_UART_GetNumInRxFifo(base); ++n)
        uart_port_receive(port, (uint8_t)Cy_SCB_UART_Get(base));
    Cy_SCB_UART_ClearRxFifoStatus(base, flags);
    if (port->errors) {
        uart_port_abort((uint8_t)(state - ports + 1u));
        return;
    }
    if (Cy_SCB_GetTxInterruptMask(base) & CY_SCB_UART_TX_NOT_FULL) {
        const uint32_t capacity = Cy_SCB_GetFifoSize(base);
        for (uint32_t n = 0; n < capacity && Cy_SCB_UART_GetNumInTxFifo(base) < capacity; ++n) {
            uint8_t byte;
            if (!uart_port_next(port, &byte))
                break;
            Cy_SCB_UART_Put(base, byte);
        }
        if (port->transfer.transferred == port->transfer.size)
            Cy_SCB_SetTxInterruptMask(base, CY_SCB_UART_TX_DONE);
    }
    if ((Cy_SCB_GetTxInterruptMask(base) & CY_SCB_UART_TX_DONE) && Cy_SCB_UART_IsTxComplete(base)) {
        Cy_SCB_SetTxInterruptMask(base, 0);
        Cy_SCB_UART_ClearTxFifoStatus(base, CY_SCB_UART_TX_DONE);
        uart_port_complete(port);
    }
}

static void uart_irq(void) {
    const IRQn_Type irq = (IRQn_Type)((int32_t)__get_IPSR() - 16);
    for (unsigned i = 0; i < CY_IP_MXSCB_INSTANCES; ++i)
        if (ports[i].port.ready && ports[i].irq == irq)
            uart_interrupt(&ports[i]);
}

bool uart_port_open(const UartConfig *config, uint32_t kernel_hz) {
    (void)kernel_hz;
    if (!config->rs485)
        return false;
    UartState *state = state_of(config->instance);
    if (!state)
        return false;
    Psc3UartBinding binding;
    if (!board_uart_binding(config, &binding) || !binding.base || !binding.configuration ||
        !binding.configuration->oversample)
        return false;
    const cy_stc_scb_uart_config_t *source = binding.configuration;
    const uint32_t baud = binding.clock_hz / source->oversample;
    if (baud < config->baud * .99f || baud > config->baud * 1.01f)
        return false;
    const IRQn_Type irq = binding.irq;
    NVIC_DisableIRQ(irq);
    state->port.ready = false;
    state->base = binding.base;
    state->irq = irq;
    Cy_SCB_UART_Disable(state->base, &state->context);
    if (Cy_SCB_UART_Init(state->base, source, &state->context) != CY_SCB_UART_SUCCESS)
        return false;
    Cy_SCB_SetRxFifoLevel(state->base, 0u);
    Cy_SCB_SetRxInterruptMask(state->base,
                              CY_SCB_UART_RX_NOT_EMPTY | CY_SCB_UART_RX_OVERFLOW |
                                  CY_SCB_UART_RX_ERR_FRAME | CY_SCB_UART_RX_ERR_PARITY);
    Cy_SCB_SetTxInterruptMask(state->base, 0u);
    const cy_stc_sysint_t interrupt = {irq, binding.priority};
    Cy_SysInt_Init(&interrupt, uart_irq);
    Cy_SCB_UART_Enable(state->base);
    NVIC_ClearPendingIRQ(irq);
    NVIC_EnableIRQ(irq);
    return true;
}

bool uart_port_idle(uint8_t instance) {
    return Cy_SCB_UART_IsTxComplete(state_of(instance)->base);
}

void uart_port_transmit(uint8_t instance) {
    CySCB_Type *base = state_of(instance)->base;
    Cy_SCB_UART_ClearTxFifoStatus(base, CY_SCB_UART_TX_DONE | CY_SCB_UART_TX_OVERFLOW);
    Cy_SCB_SetTxInterruptMask(base, CY_SCB_UART_TX_NOT_FULL);
}

void uart_port_abort(uint8_t instance) {
    CySCB_Type *base = state_of(instance)->base;
    Cy_SCB_SetTxInterruptMask(base, 0u);
    Cy_SCB_UART_ClearTxFifo(base);
    Cy_SCB_UART_ClearTxFifoStatus(base, CY_SCB_UART_TX_INTR_MASK);
}

void uart_port_reset(uint8_t instance) {
    UartState *state = state_of(instance);
    Cy_SCB_UART_ClearRxFifo(state->base);
    Cy_SCB_UART_ClearRxFifoStatus(state->base, CY_SCB_UART_RX_INTR_MASK);
    NVIC_ClearPendingIRQ(state->irq);
}
