#include "hardware_exchange.h"
#include "fault_flags.h"
#include <string.h>

bool hardware_exchange_init(HardwareExchange *exchange,
                            HardwareTransport *transport,
                            uint32_t timeout_us) {
    if (!exchange)
        return false;
    memset(exchange, 0, sizeof(*exchange));
    if (!transport || !timeout_us || timeout_us >= 0x80000000u)
        return false;
    exchange->command.session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!exchange->command.session)
        return false;
    exchange->transport = transport;
    exchange->timeout_us = timeout_us;
    exchange->initialized = true;
    return true;
}

bool hardware_exchange_publish(HardwareExchange *exchange, uint32_t now_us) {
    if (!exchange || !exchange->initialized ||
        atomic_load_explicit(&exchange->transport->session, memory_order_acquire) !=
            exchange->command.session)
        return false;
    exchange->command.updated_us = now_us;
    return core_exchange_publish(
        &exchange->transport->commands, &exchange->command, sizeof(exchange->command));
}

bool hardware_exchange_calibrate(HardwareExchange *exchange, uint8_t target, uint32_t now_us) {
    if (!exchange || !exchange->initialized || !exchange->healthy || target > 2u)
        return false;
    exchange->command.calibration_sequence++;
    exchange->command.calibration_target = target;
    exchange->command.calibrate = true;
    exchange->calibration = (HardwareCalibration){0};
    exchange->calibration_started_us = now_us;
    return hardware_exchange_publish(exchange, now_us);
}

void hardware_exchange_cancel(HardwareExchange *exchange, uint32_t now_us) {
    if (!exchange || !exchange->initialized || !exchange->command.calibrate)
        return;
    exchange->command.calibration_sequence++;
    exchange->command.calibrate = false;
    exchange->calibration = (HardwareCalibration){0};
    hardware_exchange_publish(exchange, now_us);
}

static DriverStatistics age(DriverStatistics statistics, uint32_t elapsed_us, bool healthy) {
    if (statistics.flags & DRIVER_RECEIVED)
        driver_count_add(&statistics.last_valid_age_us, elapsed_us);
    if (!healthy)
        statistics.flags &= ~(uint32_t)DRIVER_VALID;
    return statistics;
}

bool hardware_exchange_read(HardwareExchange *exchange, uint32_t (*clock_us)(void)) {
    if (!exchange || !exchange->initialized || !clock_us)
        return false;
    HardwareTelemetry telemetry;
    if (core_exchange_receive(
            &exchange->transport->telemetry, &telemetry, sizeof(telemetry), &exchange->sequence) &&
        telemetry.session == exchange->command.session) {
        exchange->telemetry = telemetry;
        exchange->received = true;
    }
    const uint32_t now_us = clock_us(), elapsed_us = now_us - exchange->telemetry.updated_us;
    exchange->healthy = exchange->received && exchange->telemetry.healthy &&
                        atomic_load_explicit(&exchange->transport->session, memory_order_acquire) ==
                            exchange->command.session &&
                        elapsed_us <= exchange->timeout_us;
    exchange->encoder = age(exchange->telemetry.encoder, elapsed_us, exchange->healthy);
    exchange->torque = age(exchange->telemetry.torque, elapsed_us, exchange->healthy);
    exchange->calibration = (HardwareCalibration){0};
    if (exchange->command.calibrate) {
        if (exchange->healthy &&
            exchange->telemetry.calibration_sequence == exchange->command.calibration_sequence)
            exchange->calibration = exchange->telemetry.calibration;
        else if (!exchange->healthy ||
                 now_us - exchange->calibration_started_us > exchange->timeout_us)
            exchange->calibration = (HardwareCalibration){.flags = HARDWARE_CALIBRATION_FAILED,
                                                          .progress = 0xe7u << 24};
    }
    return exchange->healthy;
}

void hardware_exchange_capture(const HardwareExchange *exchange, DriveFrame *frame) {
    const HardwareCalibration calibration = exchange->calibration;
    frame->encoder_calibration_active = (calibration.flags & HARDWARE_CALIBRATION_ACTIVE) != 0;
    frame->encoder_calibration_completed =
        (calibration.flags & HARDWARE_CALIBRATION_COMPLETED) != 0;
    frame->encoder_calibration_failed = (calibration.flags & HARDWARE_CALIBRATION_FAILED) != 0;
    frame->encoder_calibration_progress = calibration.progress;
    if (!exchange->healthy) {
        frame->load_torque_valid = false;
        frame->source_faults |= FAULT_TIMING;
    }
}

void hardware_exchange_guard(const HardwareExchange *exchange, DriveSetpoint *setpoint) {
    if (!exchange->healthy)
        setpoint->enabled = false;
}
