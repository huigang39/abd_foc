#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_SERVICE_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_SERVICE_H

#include "hardware_transport.h"

typedef struct {
    bool (*calibration_start)(void *context, uint8_t target, uint32_t now_us);
    void (*calibration_cancel)(void *context);
    HardwareCalibration (*calibration_status)(void *context);
    DriverStatistics (*encoder_statistics)(void *context, uint32_t now_us);
    DriverStatistics (*torque_statistics)(void *context, uint32_t now_us);
    FocTiming (*foc_timing)(void *context, uint32_t now_us);
    void *context;
} HardwareServiceOps;

typedef struct {
    HardwareTransport *transport;
    HardwareServiceOps ops;
    HardwareCommand command;
    HardwareTelemetry telemetry;
    uint32_t sequence, timeout_us;
    bool initialized, received, accepted, cancelled, command_fault;
} HardwareService;

bool hardware_service_init(HardwareService *service,
                           HardwareTransport *transport,
                           const HardwareServiceOps *ops,
                           uint32_t timeout_us);
void hardware_service_poll(HardwareService *service, uint32_t (*clock_us)(void));

#endif
