#include "../../../../application/fault/detection_limits.h"
#include "encoder.h"
#include "platform.h"
#include <string.h>

static struct {
    EncoderCalibrationStatus status;
    uint32_t started_us, sent_us;
    uint8_t target, operation, response[9], used;
    bool started, waiting;
} calibration;

static void fail(uint8_t error) {
    calibration.status.active = false;
    calibration.status.failed = true;
    calibration.status.error = error;
}

static bool calibration_start(uint8_t target, uint32_t now_us) {
    if (target > 2u || calibration.status.active)
        return false;
    memset(&calibration, 0, sizeof(calibration));
    calibration.target = target;
    calibration.started_us = now_us;
    calibration.status.active = true;
    return true;
}

static void calibration_cancel(void) {
    calibration.status.active = false;
}

static EncoderCalibrationStatus calibration_status(void) {
    return calibration.status;
}

static void receive(uint8_t byte) {
    if (!calibration.waiting)
        return;
    if (!calibration.used && byte != 0x76u)
        return;
    calibration.response[calibration.used++] = byte;
    const unsigned size = calibration.operation == 0x0au ? 9u : 5u;
    if (calibration.used != size)
        return;
    uint8_t checksum = 0;
    for (unsigned i = 0; i < size; ++i)
        checksum ^= calibration.response[i];
    if (checksum) {
        fail(0xf2u);
        return;
    }
    if (calibration.response[1] != calibration.operation) {
        fail(0xf3u);
        return;
    }
    calibration.waiting = false;
    const uint8_t stage = calibration.response[2];
    if (calibration.operation == 0x0au) {
        const bool output = calibration.status.stage == 0x36u;
        const uint8_t error = calibration.response[output ? 5u : 2u];
        fail(error >= 0xe1u && error <= 0xe7u ? error : 0xf3u);
        return;
    }
    if (stage == 0x11u) {
        calibration.status.stage = stage;
        calibration.status.progress = 1000u;
        calibration.status.completed = true;
        calibration.status.active = false;
    } else if (stage == 0x36u || stage == 0x3fu) {
        calibration.status.stage = stage;
        calibration.operation = 0x0au;
    } else if (stage <= 0x10u) {
        const unsigned output_step =
            calibration.target == 2u ? (stage >= 9u ? stage - 8u : stage) : 0u;
        calibration.status.stage = (calibration.target == 2u && stage >= 1u && stage <= 8u)
                                       ? (uint8_t)(stage + 8u)
                                       : stage;
        unsigned progress = calibration.target == 2u   ? output_step * 100u
                            : calibration.target == 1u ? stage * 100u
                                                       : stage * 55u;
        if (progress > 900u)
            progress = 900u;
        if (progress > calibration.status.progress)
            calibration.status.progress = (uint16_t)progress;
    } else {
        calibration.status.stage = stage;
        fail(0xf3u);
    }
}

static void calibration_service(uint8_t instance, uint32_t now_us) {
    if (!calibration.status.active)
        return;
    const uint32_t timeout_us =
        calibration.target == 0u ? ABD_ENCODER_BOTH_US : ABD_ENCODER_SINGLE_US;
    if (now_us - calibration.started_us >= timeout_us) {
        fail(0xf7u);
        return;
    }
    uart_service(instance, now_us);
    if (uart_failed(instance)) {
        fail(0xf1u);
        return;
    }
    uint8_t bytes[16];
    const size_t received = uart_read(instance, bytes, sizeof(bytes));
    for (size_t i = 0; i < received && calibration.status.active; ++i)
        receive(bytes[i]);
    if (!calibration.status.active)
        return;
    if (calibration.waiting) {
        if (now_us - calibration.sent_us > ABD_ENCODER_QUERY_US) {
            if (calibration.operation == 0u) {
                calibration.waiting = false;
            } else {
                fail(0xf0u);
            }
        }
        return;
    }
    if (uart_busy(instance) || (calibration.started && calibration.operation != 0x0au &&
                                now_us - calibration.sent_us < 1000000u))
        return;
    const uint8_t operation = !calibration.started             ? 0u
                              : calibration.operation == 0x0au ? 0x0au
                                                               : 1u;
    uint8_t request[5] = {0x76u, operation, 0u, operation ? 0u : calibration.target, 0u};
    for (unsigned i = 0; i < 4u; ++i)
        request[4] ^= request[i];
    if (!uart_submit(instance, request, sizeof(request), now_us, ABD_ENCODER_TX_US)) {
        fail(0xf1u);
        return;
    }
    calibration.operation = operation;
    calibration.used = 0;
    calibration.sent_us = now_us;
    calibration.started = calibration.waiting = true;
    uart_service(instance, now_us);
}

PLATFORM_RAMFUNC static uint32_t status_errors(const EncoderConfig *config, uint8_t status) {
    if (config->request_byte != 0x3bu || config->header_byte != 0x3bu ||
        !((config->frame_bytes == 9u && config->status_offset == 7u) ||
          (config->frame_bytes == 10u && config->status_offset == 8u &&
           config->header_offset == 1u)))
        return 0;
    return ((status & 0x01u) ? ENCODER_GW_OVERSPEED : 0u) |
           ((status & 0x04u) ? ENCODER_GW_AIRGAP : 0u) |
           ((status & 0x10u) ? ENCODER_GW_OVERTEMPERATURE : 0u);
}

const EncoderDriver encoder_driver = {.vendor = "gw",
                                      .dual_axis = true,
                                      .status_errors = status_errors,
                                      .calibration_start = calibration_start,
                                      .calibration_service = calibration_service,
                                      .calibration_cancel = calibration_cancel,
                                      .calibration_status = calibration_status};
