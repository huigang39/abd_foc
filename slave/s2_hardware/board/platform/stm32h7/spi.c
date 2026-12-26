#include "spi.h"
#include "gpio.h"
#include "platform.h"
#include "stm32h7xx_hal.h"

typedef uint16_t SpiDataRegister __attribute__((may_alias));

static SpiConfig configuration;
static SPI_TypeDef *peripheral;
static IRQn_Type interrupt_number;
static IoTransfer transfer;
static const uint16_t *transmit;
static uint16_t *receive;
static size_t written;

static bool pin(uint8_t port, uint8_t number, uint8_t alternate, bool input) {
    if (port < 1u || port > 8u || number > 15u || alternate > 15u)
        return false;
    RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << (port - 1u);
    (void)RCC->AHB4ENR;
    GPIO_TypeDef *gpio = (GPIO_TypeDef *)(GPIOA_BASE + (port - 1u) * 0x400u);
    GPIO_InitTypeDef setup = {.Pin = 1u << number,
                              .Mode = GPIO_MODE_AF_PP,
                              .Pull = input ? GPIO_PULLUP : GPIO_NOPULL,
                              .Speed = GPIO_SPEED_FREQ_VERY_HIGH,
                              .Alternate = alternate};
    HAL_GPIO_Init(gpio, &setup);
    return true;
}

static void finish(IoStatus status) {
    peripheral->IER = 0;
    peripheral->CR1 &= ~SPI_CR1_SPE;
    for (unsigned n = 0; n < 32u && (peripheral->SR & SPI_SR_RXP); ++n)
        (void)*(volatile SpiDataRegister *)&peripheral->RXDR;
    peripheral->IFCR = 0xffffffffu;
    gpio_write(configuration.select_port, configuration.select_pin, true);
    platform_fence();
    io_finish(&transfer, status);
}

bool spi_open(const SpiConfig *config) {
    if (!config || config->mode > 3u || config->divider < 2u || config->divider > 256u ||
        (config->divider & (config->divider - 1u)) || transfer.status == IO_PENDING)
        return false;
    SPI_TypeDef *device;
    IRQn_Type irq;
    switch (config->instance) {
    case 1:
        device = SPI1;
        irq = SPI1_IRQn;
        __HAL_RCC_SPI1_CLK_ENABLE();
        __HAL_RCC_SPI1_FORCE_RESET();
        __HAL_RCC_SPI1_RELEASE_RESET();
        break;
    case 2:
        device = SPI2;
        irq = SPI2_IRQn;
        __HAL_RCC_SPI2_CLK_ENABLE();
        __HAL_RCC_SPI2_FORCE_RESET();
        __HAL_RCC_SPI2_RELEASE_RESET();
        break;
    case 3:
        device = SPI3;
        irq = SPI3_IRQn;
        __HAL_RCC_SPI3_CLK_ENABLE();
        __HAL_RCC_SPI3_FORCE_RESET();
        __HAL_RCC_SPI3_RELEASE_RESET();
        break;
    default:
        return false;
    }
    if (!gpio_output_start(config->select_port, config->select_pin, true) ||
        !pin(config->clock_port, config->clock_pin, config->alternate, false) ||
        !pin(config->input_port, config->input_pin, config->alternate, true) ||
        !pin(config->output_port, config->output_pin, config->alternate, false))
        return false;
    const uint32_t key = platform_irq_save();
    configuration = *config;
    peripheral = device;
    interrupt_number = irq;
    unsigned prescaler = 0;
    for (unsigned divisor = config->divider; divisor > 2; divisor >>= 1u)
        ++prescaler;
    peripheral->CFG1 = 15u | (prescaler << SPI_CFG1_MBR_Pos);
    peripheral->CFG2 = SPI_CFG2_MASTER | SPI_CFG2_SSM | SPI_CFG2_AFCNTR |
                       ((config->mode & 1u) ? SPI_CFG2_CPHA : 0u) |
                       ((config->mode & 2u) ? SPI_CFG2_CPOL : 0u);
    peripheral->CR1 = SPI_CR1_SSI;
    peripheral->IFCR = 0xffffffffu;
    transfer = (IoTransfer){0};
    NVIC_SetPriority(irq, 7u);
    NVIC_ClearPendingIRQ(irq);
    NVIC_EnableIRQ(irq);
    platform_irq_restore(key);
    return true;
}

bool spi_submit(
    const uint16_t *tx, uint16_t *rx, size_t words, uint32_t now_us, uint32_t timeout_us) {
    if (!peripheral || !tx || !rx || !words || words > 32u)
        return false;
    const uint32_t key = platform_irq_save();
    if (!io_begin(&transfer, words, now_us, timeout_us)) {
        platform_irq_restore(key);
        return false;
    }
    transmit = tx;
    receive = rx;
    written = 0;
    peripheral->CR1 &= ~SPI_CR1_SPE;
    peripheral->IFCR = 0xffffffffu;
    peripheral->CR2 = (uint32_t)words;
    NVIC_ClearPendingIRQ(interrupt_number);
    gpio_write(configuration.select_port, configuration.select_pin, false);
    platform_fence();
    peripheral->CR1 |= SPI_CR1_SPE;
    peripheral->IER = SPI_IER_TXPIE | SPI_IER_RXPIE | SPI_IER_EOTIE | SPI_IER_OVRIE |
                      SPI_IER_UDRIE | SPI_IER_MODFIE;
    peripheral->CR1 |= SPI_CR1_CSTART;
    platform_irq_restore(key);
    return true;
}

const IoTransfer *spi_transfer(void) {
    return &transfer;
}

void spi_service(uint32_t now_us) {
    const uint32_t key = platform_irq_save();
    if (peripheral && io_expired(&transfer, now_us))
        finish(IO_TIMEOUT);
    platform_irq_restore(key);
}

void spi_cancel(void) {
    const uint32_t key = platform_irq_save();
    if (peripheral && transfer.status == IO_PENDING)
        finish(IO_CANCELLED);
    platform_irq_restore(key);
}

static void interrupt(SPI_TypeDef *device) {
    if (device != peripheral)
        return;
    if (transfer.status != IO_PENDING) {
        peripheral->IER = 0;
        return;
    }
    if (peripheral->SR & (SPI_SR_OVR | SPI_SR_UDR | SPI_SR_MODF)) {
        finish(IO_ERROR);
        return;
    }
    for (unsigned n = 0; n < 64u; ++n) {
        if ((peripheral->SR & SPI_SR_RXP) && transfer.transferred < transfer.size) {
            receive[transfer.transferred++] = *(volatile SpiDataRegister *)&peripheral->RXDR;
        } else if ((peripheral->SR & SPI_SR_TXP) && written < transfer.size) {
            *(volatile SpiDataRegister *)&peripheral->TXDR = transmit[written++];
        } else
            break;
    }
    if (written == transfer.size)
        peripheral->IER &= ~SPI_IER_TXPIE;
    if (peripheral->SR & SPI_SR_EOT)
        finish(transfer.transferred == transfer.size ? IO_COMPLETE : IO_ERROR);
}

void SPI1_IRQHandler(void) {
    interrupt(SPI1);
}

void SPI2_IRQHandler(void) {
    interrupt(SPI2);
}

void SPI3_IRQHandler(void) {
    interrupt(SPI3);
}
