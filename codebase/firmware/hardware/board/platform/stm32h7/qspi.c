#include "qspi.h"
#include "platform.h"
#include "stm32h7xx_hal.h"

static IoTransfer transfer;
static uint8_t *buffer;
static uint32_t configuration;
static bool writing, ready;

static void reset(void) {
    NVIC_DisableIRQ(QUADSPI_IRQn);
    __HAL_RCC_QSPI_FORCE_RESET();
    __HAL_RCC_QSPI_RELEASE_RESET();
    QUADSPI->DCR = (23u << QUADSPI_DCR_FSIZE_Pos) | (3u << QUADSPI_DCR_CSHT_Pos);
    QUADSPI->CR = configuration;
    NVIC_ClearPendingIRQ(QUADSPI_IRQn);
    NVIC_EnableIRQ(QUADSPI_IRQn);
}

bool qspi_open(uint8_t prescaler) {
    const uint32_t key = platform_irq_save();
    __HAL_RCC_QSPI_CLK_ENABLE();
    configuration = ((uint32_t)prescaler << QUADSPI_CR_PRESCALER_Pos) | QUADSPI_CR_FSEL |
                    QUADSPI_CR_EN | (15u << QUADSPI_CR_FTHRES_Pos);
    NVIC_SetPriority(QUADSPI_IRQn, 7u);
    reset();
    transfer = (IoTransfer){0};
    ready = true;
    platform_irq_restore(key);
    return true;
}

bool qspi_submit(
    const QspiCommand *command, uint8_t *data, size_t size, uint32_t now_us, uint32_t timeout_us) {
    if (!ready || !command || !data || !size || size > 65536u || command->address_bytes < 1u ||
        command->address_bytes > 4u || command->dummy_cycles > 31u)
        return false;
    const uint32_t key = platform_irq_save();
    if ((QUADSPI->SR & QUADSPI_SR_BUSY) || !io_begin(&transfer, size, now_us, timeout_us)) {
        platform_irq_restore(key);
        return false;
    }
    buffer = data;
    writing = command->write;
    QUADSPI->FCR = QUADSPI_FCR_CTCF | QUADSPI_FCR_CTEF;
    NVIC_ClearPendingIRQ(QUADSPI_IRQn);
    QUADSPI->DLR = (uint32_t)size - 1u;
    QUADSPI->CCR = command->instruction | QSPI_INSTRUCTION_1_LINE | QSPI_ADDRESS_1_LINE |
                   ((uint32_t)(command->address_bytes - 1u) << QUADSPI_CCR_ADSIZE_Pos) |
                   ((uint32_t)command->dummy_cycles << QUADSPI_CCR_DCYC_Pos) | QSPI_DATA_1_LINE |
                   (writing ? 0u : (1u << QUADSPI_CCR_FMODE_Pos));
    platform_fence();
    QUADSPI->CR |= QUADSPI_CR_TEIE | QUADSPI_CR_TCIE | QUADSPI_CR_FTIE;
    QUADSPI->AR = command->address;
    platform_irq_restore(key);
    return true;
}

const IoTransfer *qspi_transfer(void) {
    return &transfer;
}

void qspi_service(uint32_t now_us) {
    const uint32_t key = platform_irq_save();
    if (io_expired(&transfer, now_us))
        reset();
    platform_irq_restore(key);
}

void qspi_cancel(void) {
    const uint32_t key = platform_irq_save();
    if (transfer.status == IO_PENDING) {
        reset();
        io_finish(&transfer, IO_CANCELLED);
    }
    platform_irq_restore(key);
}

void QUADSPI_IRQHandler(void) {
    if (transfer.status != IO_PENDING) {
        QUADSPI->CR &= ~(QUADSPI_CR_TEIE | QUADSPI_CR_TCIE | QUADSPI_CR_FTIE);
        QUADSPI->FCR = QUADSPI_FCR_CTCF | QUADSPI_FCR_CTEF;
        return;
    }
    if (QUADSPI->SR & QUADSPI_SR_TEF) {
        reset();
        io_finish(&transfer, IO_ERROR);
        return;
    }
    volatile uint8_t *data = (volatile uint8_t *)&QUADSPI->DR;
    for (unsigned n = 0; n < 32u && transfer.transferred < transfer.size; ++n) {
        const uint32_t level = (QUADSPI->SR & QUADSPI_SR_FLEVEL) >> QUADSPI_SR_FLEVEL_Pos;
        if (writing) {
            if (level >= 32u)
                break;
            *data = buffer[transfer.transferred];
        } else {
            if (level == 0u)
                break;
            buffer[transfer.transferred] = *data;
        }
        transfer.transferred++;
    }
    if (transfer.transferred == transfer.size)
        QUADSPI->CR &= ~QUADSPI_CR_FTIE;
    if (QUADSPI->SR & QUADSPI_SR_TCF) {
        if (!writing && transfer.transferred < transfer.size &&
            (QUADSPI->SR & QUADSPI_SR_FLEVEL))
            return;
        QUADSPI->CR &= ~(QUADSPI_CR_TEIE | QUADSPI_CR_TCIE | QUADSPI_CR_FTIE);
        QUADSPI->FCR = QUADSPI_FCR_CTCF;
        platform_fence();
        io_finish(&transfer, IO_COMPLETE);
    }
}
