#ifndef IO_EXCHANGE_H
#define IO_EXCHANGE_H

#include "hardware_transport.h"
#include <stdbool.h>
#include <stdint.h>

typedef HardwareCommand IoCommand;

typedef struct {
    HardwareTelemetry telemetry;
    bool received;
    bool healthy;
    bool protection_tripped;
} IoStatus;

bool io_exchange(HardwareTransport *transport,
                 const IoCommand *command,
                 IoStatus *status,
                 uint32_t now_us,
                 uint32_t timeout_us);

#endif
