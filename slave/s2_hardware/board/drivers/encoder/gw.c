#include "encoder_limits.h"
#include "encoder.h"
#include "fault_bits.h"
#include "platform.h"
#include <string.h>

static struct {
    EncoderCalibrationStatus status;
    EncoderCalibrationReport report;
    uint32_t started_us, sent_us;
    uint8_t target, operation, response[24], used;
    bool started, waiting, result_pending;
} calibration;

static uint32_t report_sequence;

static uint32_t gw_query_us = ENCODER_QUERY_US;
static uint32_t gw_tx_us = ENCODER_TX_US;
static uint32_t gw_single_us = ENCODER_SINGLE_US;
static uint32_t gw_both_us = ENCODER_BOTH_US;

static uint16_t read_u16_le(const uint8_t *p) {
    return (uint16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8));
}

static int16_t read_i16_le(const uint8_t *p) {
    return (int16_t)read_u16_le(p);
}

static uint32_t next_report_sequence(void) {
    ++report_sequence;
    if (!report_sequence)
        ++report_sequence;
    return report_sequence;
}

static void
set_calibration_limits(uint32_t query_us, uint32_t tx_us, uint32_t single_us, uint32_t both_us) {
    if (query_us)
        gw_query_us = query_us;
    if (tx_us)
        gw_tx_us = tx_us;
    if (single_us)
        gw_single_us = single_us;
    if (both_us)
        gw_both_us = both_us;
}

static void fail(uint8_t error) {
    calibration.status.active = false;
    calibration.status.failed = true;
    calibration.status.error = error;
    calibration.result_pending = false;
    calibration.report.sequence = next_report_sequence();
    calibration.report.target = calibration.target;
    calibration.report.stage = calibration.status.stage;
    calibration.report.error = error;
    calibration.report.flags |= ENCODER_CAL_REPORT_FAILED;
}

static void finish_success(void) {
    calibration.status.stage = 0x11u;
    calibration.status.progress = 1000u;
    calibration.status.completed = true;
    calibration.status.active = false;
    calibration.result_pending = false;
    calibration.report.sequence = next_report_sequence();
    calibration.report.target = calibration.target;
    calibration.report.stage = 0x11u;
    calibration.report.error = 0u;
    calibration.report.flags |= ENCODER_CAL_REPORT_COMPLETED;
}

static void advance_result_query(void) {
    if (calibration.operation == 0x02u && calibration.target == 0u) {
        calibration.operation = 0x04u;
        calibration.waiting = false;
        calibration.used = 0u;
        return;
    }
    finish_success();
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
    calibration.result_pending = false;
}

static EncoderCalibrationStatus calibration_status(void) {
    EncoderCalibrationStatus status = calibration.status;
    status.report = calibration.report;
    return status;
}

static EncoderCalibrationAxisResult parse_axis_result(const uint8_t *buf) {
    return (EncoderCalibrationAxisResult){
        .nsin_vpp = read_i16_le(buf + 2u),
        .nsin_offset = read_i16_le(buf + 4u),
        .ncos_vpp = read_i16_le(buf + 6u),
        .ncos_offset = read_i16_le(buf + 8u),
        .msin_vpp = read_i16_le(buf + 10u),
        .msin_offset = read_i16_le(buf + 12u),
        .mcos_vpp = read_i16_le(buf + 14u),
        .mcos_offset = read_i16_le(buf + 16u),
        .err = read_i16_le(buf + 18u),
        .valid = 1u,
        .reserved = 0u,
    };
}

static void receive(uint8_t byte) {
    if (!calibration.waiting)
        return;
    if (!calibration.used && byte != 0x76u)
        return;
    calibration.response[calibration.used++] = byte;
    const unsigned size = calibration.operation == 0x0au                                       ? 9u
                          : (calibration.operation == 0x02u || calibration.operation == 0x04u) ? 22u
                                                                                               : 5u;
    if (calibration.used != size)
        return;
    uint8_t checksum = 0;
    for (unsigned i = 0; i < size; ++i)
        checksum ^= calibration.response[i];
    if (checksum) {
        if (calibration.result_pending)
            advance_result_query();
        else
            fail(CAL_REASON_ENCODER_CHECKSUM);
        return;
    }
    if (calibration.response[1] != calibration.operation) {
        if (calibration.result_pending)
            advance_result_query();
        else
            fail(CAL_ENCODER_INVALID_REPLY);
        return;
    }
    calibration.waiting = false;
    if (calibration.operation == 0x02u || calibration.operation == 0x04u) {
        if (calibration.operation == 0x02u) {
            calibration.report.motor = parse_axis_result(calibration.response);
            calibration.report.flags |= ENCODER_CAL_REPORT_MOTOR_RESULT;
        } else {
            calibration.report.output = parse_axis_result(calibration.response);
            calibration.report.flags |= ENCODER_CAL_REPORT_OUTPUT_RESULT;
        }
        advance_result_query();
        return;
    }
    const uint8_t stage = calibration.response[2];
    if (calibration.operation == 0x0au) {
        calibration.report.motor_fault_sts = calibration.response[2];
        calibration.report.motor_fault_val = read_u16_le(calibration.response + 3u);
        calibration.report.output_fault_sts = calibration.response[5];
        calibration.report.output_fault_val = read_u16_le(calibration.response + 6u);
        calibration.report.flags |= ENCODER_CAL_REPORT_FAULT;
        const bool output = calibration.status.stage == 0x36u;
        const uint8_t error = calibration.response[output ? 5u : 2u];
        fail(error >= 0xe1u && error <= 0xe7u ? (uint8_t)(CAL_REASON_GW_E1 + (error - 0xe1u))
                                              : CAL_ENCODER_INVALID_REPLY);
        return;
    }
    if (stage == 0x11u) {
        calibration.status.stage = stage;
        calibration.status.progress = 990u;
        calibration.result_pending = true;
        calibration.operation = calibration.target == 2u ? 0x04u : 0x02u;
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
        fail(CAL_ENCODER_INVALID_REPLY);
    }
}

static void calibration_service(uint8_t instance, uint32_t now_us) {
    if (!calibration.status.active)
        return;
    const uint32_t timeout_us = calibration.target == 0u ? gw_both_us : gw_single_us;
    if (now_us - calibration.started_us >= timeout_us) {
        if (calibration.result_pending)
            finish_success();
        else
            fail(CAL_ENCODER_FLOW_TIMEOUT);
        return;
    }
    uart_service(instance, now_us);
    if (uart_failed(instance)) {
        if (calibration.result_pending)
            finish_success();
        else
            fail(CAL_REASON_ENCODER_COMM_LOST);
        return;
    }
    uint8_t bytes[24];
    const size_t received = uart_read(instance, bytes, sizeof(bytes));
    for (size_t i = 0; i < received && calibration.status.active; ++i)
        receive(bytes[i]);
    if (!calibration.status.active)
        return;
    if (calibration.waiting) {
        if (now_us - calibration.sent_us > gw_query_us) {
            if (calibration.result_pending) {
                advance_result_query();
            } else if (calibration.operation == 0u) {
                calibration.waiting = false;
            } else {
                fail(CAL_REASON_ENCODER_QUERY_TIMEOUT);
            }
        }
        return;
    }
    const bool immediate = calibration.operation == 0x0au || calibration.operation == 0x02u ||
                           calibration.operation == 0x04u;
    if (uart_busy(instance) ||
        (calibration.started && !immediate && now_us - calibration.sent_us < 1000000u))
        return;
    const uint8_t operation = !calibration.started ? 0u : immediate ? calibration.operation : 1u;
    uint8_t request[5] = {0x76u, operation, 0u, operation ? 0u : calibration.target, 0u};
    for (unsigned i = 0; i < 4u; ++i)
        request[4] ^= request[i];
    if (!uart_submit(instance, request, sizeof(request), now_us, gw_tx_us)) {
        if (calibration.result_pending)
            finish_success();
        else
            fail(CAL_REASON_ENCODER_COMM_LOST);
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
    return ((status & 0x01u) ? ENCODER_GW_OVERVELOCITY : 0u) |
           ((status & 0x04u) ? ENCODER_GW_AIRGAP : 0u) |
           ((status & 0x10u) ? ENCODER_GW_OVERTEMPERATURE : 0u);
}

const EncoderDriver encoder_driver_gw = {.vendor = "gw",
                                         .dual_axis = true,
                                         .status_errors = status_errors,
                                         .calibration_start = calibration_start,
                                         .calibration_service = calibration_service,
                                         .calibration_cancel = calibration_cancel,
                                         .calibration_status = calibration_status,
                                         .set_calibration_limits = set_calibration_limits};
