#include "qspi.h"

static const IoTransfer idle = {.status = IO_IDLE};

bool qspi_open(uint8_t prescaler) {
    (void)prescaler;
    return true;
}

bool qspi_submit(
    const QspiCommand *command, uint8_t *data, size_t size, uint32_t now_us, uint32_t timeout_us) {
    (void)command;
    (void)data;
    (void)size;
    (void)now_us;
    (void)timeout_us;
    return false;
}

const IoTransfer *qspi_transfer(void) {
    return &idle;
}

void qspi_service(uint32_t now_us) {
    (void)now_us;
}

void qspi_cancel(void) {
}
