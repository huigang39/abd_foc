#ifndef ABD_APPLICATION_SCHEDULER_HARDWARE_EXCHANGE_H
#define ABD_APPLICATION_SCHEDULER_HARDWARE_EXCHANGE_H

#include "hardware_transport.h"
#include "current_types.h"

typedef struct {
    HardwareTransport *transport;
    HardwareCommand command;
    HardwareTelemetry telemetry;
    DriverStatistics encoder, torque;
    HardwareCalibration calibration;
    uint32_t sequence, timeout_us, calibration_started_us;
    bool initialized, received, healthy;
} HardwareExchange;

bool hardware_exchange_init(HardwareExchange *exchange,
                            HardwareTransport *transport,
                            uint32_t timeout_us);
bool hardware_exchange_publish(HardwareExchange *exchange, uint32_t now_us);
bool hardware_exchange_calibrate(HardwareExchange *exchange, uint8_t target, uint32_t now_us);
void hardware_exchange_cancel(HardwareExchange *exchange, uint32_t now_us);
bool hardware_exchange_read(HardwareExchange *exchange, uint32_t (*clock_us)(void));
void hardware_exchange_capture(const HardwareExchange *exchange, DriveFrame *frame);
void hardware_exchange_guard(const HardwareExchange *exchange, DriveSetpoint *setpoint);

#endif
