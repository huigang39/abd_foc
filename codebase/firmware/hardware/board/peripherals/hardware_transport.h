#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_TRANSPORT_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_HARDWARE_TRANSPORT_H

#include "core_exchange.h"
#include "driver_statistics.h"

enum {
    HARDWARE_CALIBRATION_ACTIVE = 1u,
    HARDWARE_CALIBRATION_COMPLETED = 2u,
    HARDWARE_CALIBRATION_FAILED = 4u
};

typedef struct {
    uint32_t flags, progress;
} HardwareCalibration;

typedef struct {
    uint32_t latest_ticks, window_max_ticks, maximum_ticks, average_ticks;
    uint32_t period_us, budget_ticks, samples, overruns;
    uint32_t counter_hz;
} FocTiming;

_Static_assert(sizeof(FocTiming) == 36, "FOC timing wire size");

typedef struct {
    uint32_t session, updated_us, calibration_sequence;
    uint8_t calibration_target;
    bool calibrate;
} HardwareCommand;

typedef struct {
    DriverStatistics encoder, torque;
    HardwareCalibration calibration;
    uint32_t session, updated_us, calibration_sequence;
    bool healthy;
    FocTiming foc_timing;
} HardwareTelemetry;

typedef struct {
    atomic_uint_least32_t session;
    CoreExchange commands, telemetry;
} HardwareTransport;

static inline void hardware_transport_init(HardwareTransport *transport, uint32_t session) {
    atomic_init(&transport->session, 0);
    core_exchange_init(&transport->commands);
    core_exchange_init(&transport->telemetry);
    atomic_store_explicit(&transport->session, session, memory_order_release);
}

#endif
