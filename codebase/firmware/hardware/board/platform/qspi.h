#ifndef ABD_HARDWARE_BOARD_PLATFORM_QSPI_H
#define ABD_HARDWARE_BOARD_PLATFORM_QSPI_H

#include "async_io.h"

typedef struct {
    uint32_t address;
    uint8_t instruction, address_bytes, dummy_cycles;
    bool write;
} QspiCommand;

bool qspi_open(uint8_t prescaler);
bool qspi_submit(
    const QspiCommand *command, uint8_t *data, size_t size, uint32_t now_us, uint32_t timeout_us);
const IoTransfer *qspi_transfer(void);
void qspi_service(uint32_t now_us);
void qspi_cancel(void);

#endif
