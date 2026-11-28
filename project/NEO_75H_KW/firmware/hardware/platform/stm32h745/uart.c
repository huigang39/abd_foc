
#include "uart.h"

#include "stm32h7xx.h"
#include <string.h>

#define UART_ERRORS (USART_ISR_PE | USART_ISR_FE | USART_ISR_NE | USART_ISR_ORE)
#define UART_CLEAR (USART_ICR_PECF | USART_ICR_FECF | USART_ICR_NECF | USART_ICR_ORECF)
#define UART_TX_CAPACITY 32u

typedef struct { uint8_t port, pin; } UartPin;
typedef struct {
    uint8_t instance;
    USART_TypeDef *usart;
    uint32_t enable, reset;
    const UartPin *tx, *rx, *de;
    uint8_t tx_count, rx_count, de_count;
} UartModel;

static const UartPin USART2_TX[] = {{1, 2}, {4, 5}}, USART2_RX[] = {{1, 3}, {4, 6}},
                     USART2_DE[] = {{1, 12}, {4, 4}};
static const UartPin USART3_TX[] = {{2, 10}, {3, 10}, {4, 8}},
                     USART3_RX[] = {{2, 11}, {3, 11}, {4, 9}}, USART3_DE[] = {{2, 14}, {4, 12}};
static const UartModel models[] = {
    {2, USART2, RCC_APB1LENR_USART2EN, RCC_APB1LRSTR_USART2RST, USART2_TX, USART2_RX, USART2_DE, 2, 2, 2},
    {3, USART3, RCC_APB1LENR_USART3EN, RCC_APB1LRSTR_USART3RST, USART3_TX, USART3_RX, USART3_DE, 3, 3, 2},
};

typedef struct {
    const UartModel *model;
    bool ready;
    uint8_t frame[UART_TX_CAPACITY];
    size_t size, position;
} UartState;
static UartState states[sizeof models / sizeof *models];

static GPIO_TypeDef *gpio_port(uint8_t letter)
{
    static GPIO_TypeDef *const ports[] = {GPIOA, GPIOB, GPIOC, GPIOD};
    return letter >= 1u && letter <= 4u ? ports[letter - 1u] : NULL;
}

static const UartModel *model_of(uint8_t instance)
{
    for (unsigned index = 0; index < sizeof models / sizeof *models; ++index)
        if (models[index].instance == instance) return &models[index];
    return NULL;
}

static UartState *state_of(uint8_t instance)
{
    for (unsigned index = 0; index < sizeof models / sizeof *models; ++index)
        if (models[index].instance == instance) return &states[index];
    return NULL;
}

static bool pin_allowed(const UartPin *list, uint8_t count, uint8_t port, uint8_t pin)
{
    for (uint8_t index = 0; index < count; ++index)
        if (list[index].port == port && list[index].pin == pin) return true;
    return false;
}

static void pin_mode_af(GPIO_TypeDef *gpio, uint8_t number, bool receive)
{
    const uint32_t mask = UINT32_C(1) << number, shift = number * 2u;
    gpio->OTYPER &= ~mask;
    gpio->OSPEEDR = (gpio->OSPEEDR & ~(3u << shift)) | (3u << shift);
    gpio->PUPDR = (gpio->PUPDR & ~(3u << shift)) | ((receive ? 1u : 0u) << shift);
    const uint32_t bank = number / 8u, af_shift = (number % 8u) * 4u;
    gpio->AFR[bank] = (gpio->AFR[bank] & ~(15u << af_shift)) | (7u << af_shift);
    gpio->MODER = (gpio->MODER & ~(3u << shift)) | (2u << shift);
}

bool uart_start(const UartConfig *config, uint32_t kernel_hz)
{
    if (!config || config->baud == 0u || kernel_hz == 0u) return false;
    const UartModel *model = model_of(config->instance);
    if (!model || !pin_allowed(model->tx, model->tx_count, config->tx_port, config->tx_pin) ||
        !pin_allowed(model->rx, model->rx_count, config->rx_port, config->rx_pin) ||
        (config->rs485 && !pin_allowed(model->de, model->de_count, config->de_port, config->de_pin)))
        return false;
    const uint64_t scaled = ((uint64_t)kernel_hz + config->baud / 2u) / config->baud;
    if (scaled < 16u || scaled > 65535u) return false;
    const uint32_t divider = (uint32_t)scaled;
    const uint64_t target = (uint64_t)config->baud * divider;
    const uint64_t difference = target > kernel_hz ? target - kernel_hz : kernel_hz - target;
    if (difference * 100u > target) return false;

    UartState *state = state_of(config->instance);
    if (!state) return false;
    if (state->ready) model->usart->CR1 = 0u;
    state->ready = false;
    state->size = state->position = 0;
    state->model = model;

    for (uint8_t letter = 1u; letter <= 4u; ++letter) {
        if (config->tx_port == letter || config->rx_port == letter ||
            (config->rs485 && config->de_port == letter))
            RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << (letter - 1u);
    }
    RCC->APB1LENR |= model->enable;
    (void)RCC->APB1LENR;
    RCC->APB1LRSTR |= model->reset;
    RCC->APB1LRSTR &= ~model->reset;
    __DSB();

    GPIO_TypeDef *de_gpio = config->rs485 ? gpio_port(config->de_port) : NULL;
    if (de_gpio) {

        de_gpio->BSRR = UINT32_C(1) << (config->de_pin + 16u);
        de_gpio->MODER = (de_gpio->MODER & ~(3u << (config->de_pin * 2u))) | (1u << (config->de_pin * 2u));
    }
    model->usart->CR1 = USART_CR1_FIFOEN | USART_CR1_TE | USART_CR1_RE;
    model->usart->CR2 = 0u;
    model->usart->CR3 = config->rs485 ? USART_CR3_DEM : 0u;
    model->usart->PRESC = 0u;
    model->usart->BRR = divider;
    model->usart->ICR = UART_CLEAR;
    model->usart->RQR = USART_RQR_RXFRQ;
    pin_mode_af(gpio_port(config->tx_port), config->tx_pin, false);
    pin_mode_af(gpio_port(config->rx_port), config->rx_pin, true);
    if (de_gpio) pin_mode_af(de_gpio, config->de_pin, false);
    model->usart->CR1 |= USART_CR1_UE;
    state->ready = true;
    return true;
}

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity)
{
    const UartState *state = state_of(instance);
    if (!state || !state->ready) return 0u;
    size_t received = 0u;

    while (received < capacity) {
        if ((state->model->usart->ISR & UART_ERRORS) != 0u) break;
        if ((state->model->usart->ISR & USART_ISR_RXNE_RXFNE) == 0u) break;
        bytes[received++] = (uint8_t)state->model->usart->RDR;
    }
    return received;
}

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size)
{
    UartState *state = state_of(instance);
    if (!state || !state->ready || size > UART_TX_CAPACITY) return false;
    if (state->position != state->size || (state->size != 0u && (state->model->usart->ISR & USART_ISR_TC) == 0u))
        return false;
    if (size != 0u) memcpy(state->frame, bytes, size);
    state->position = 0u;
    state->size = size;
    return true;
}

void uart_service(uint8_t instance)
{
    UartState *state = state_of(instance);
    if (!state || !state->ready) return;
    for (size_t sent = 0; sent < UART_TX_CAPACITY && state->position < state->size; ++sent) {
        if ((state->model->usart->ISR & USART_ISR_TXE_TXFNF) == 0u) break;
        state->model->usart->TDR = state->frame[state->position++];
    }
}

bool uart_busy(uint8_t instance)
{
    const UartState *state = state_of(instance);
    if (!state || !state->ready) return true;
    const uint32_t isr = state->model->usart->ISR;
    return state->position != state->size || (state->size != 0u && (isr & USART_ISR_TC) == 0u) ||
           (isr & (USART_ISR_TEACK | USART_ISR_REACK | USART_ISR_TXE_TXFNF)) !=
               (USART_ISR_TEACK | USART_ISR_REACK | USART_ISR_TXE_TXFNF);
}

bool uart_failed(uint8_t instance)
{
    const UartState *state = state_of(instance);
    return !state || !state->ready || (state->model->usart->ISR & UART_ERRORS) != 0u;
}

void uart_recover(uint8_t instance)
{
    const UartState *state = state_of(instance);
    if (!state || !state->ready) return;
    state->model->usart->ICR = UART_CLEAR;
    state->model->usart->RQR = USART_RQR_RXFRQ;
}
