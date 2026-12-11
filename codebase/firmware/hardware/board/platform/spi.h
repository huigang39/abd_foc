#ifndef ABD_HARDWARE_BOARD_PLATFORM_SPI_H
#define ABD_HARDWARE_BOARD_PLATFORM_SPI_H

#include "async_io.h"

typedef struct {
    uint8_t instance, mode, alternate;
    uint8_t clock_port, clock_pin, input_port, input_pin, output_port, output_pin;
    uint8_t select_port, select_pin;
    uint16_t divider;
} SpiConfig;

bool spi_open(const SpiConfig *config);
bool spi_submit(const uint16_t *tx, uint16_t *rx, size_t words,
                uint32_t now_us, uint32_t timeout_us);
const IoTransfer *spi_transfer(void);
void spi_service(uint32_t now_us);
void spi_cancel(void);

#endif
