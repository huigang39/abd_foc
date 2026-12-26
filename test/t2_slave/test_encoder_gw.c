#include "encoder.h"
#include "fault_bits.h"
#include <assert.h>
#include <string.h>

static uint8_t response[24], operation;
static size_t queued;
static bool link_error;

static void write_i16_le(uint8_t *dst, int16_t value) {
    const uint16_t raw = (uint16_t)value;
    dst[0] = (uint8_t)(raw & 0xffu);
    dst[1] = (uint8_t)(raw >> 8);
}

static void write_u16_le(uint8_t *dst, uint16_t value) {
    dst[0] = (uint8_t)(value & 0xffu);
    dst[1] = (uint8_t)(value >> 8);
}

void uart_service(uint8_t instance, uint32_t now_us) {
    (void)instance;
    (void)now_us;
}

bool uart_failed(uint8_t instance) {
    (void)instance;
    return link_error;
}

bool uart_busy(uint8_t instance) {
    (void)instance;
    return false;
}

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity) {
    (void)instance;
    assert(queued <= capacity);
    const size_t size = queued;
    memcpy(bytes, response, size);
    queued = 0;
    return size;
}

bool uart_submit(
    uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us, uint32_t timeout_us) {
    (void)instance;
    (void)now_us;
    (void)timeout_us;
    assert(size == 5u && bytes[0] == 0x76u);
    operation = bytes[1];
    return true;
}

static void start(uint8_t target) {
    assert(encoder_driver_gw.calibration_start(target, 0u));
    encoder_driver_gw.calibration_service(0, 0u);
    assert(operation == 0u);
}

static void reply_at(uint8_t motor, uint8_t output, bool valid, uint32_t now_us) {
    queued = operation == 0x0au ? 9u : 5u;
    memset(response, 0, sizeof(response));
    response[0] = 0x76u;
    response[1] = operation;
    response[2] = motor;
    if (queued == 9u)
        response[5] = output;
    for (size_t i = 0; i < queued - 1u; ++i)
        response[queued - 1u] ^= response[i];
    if (!valid)
        response[queued - 1u] ^= 1u;
    encoder_driver_gw.calibration_service(0, now_us);
}

static void reply(uint8_t motor, uint8_t output, bool valid) {
    reply_at(motor, output, valid, 500u);
}

static void reply_fault_detail(uint8_t motor_sts,
                               uint16_t motor_val,
                               uint8_t output_sts,
                               uint16_t output_val,
                               uint32_t now_us) {
    queued = 9u;
    memset(response, 0, sizeof(response));
    response[0] = 0x76u;
    response[1] = 0x0au;
    response[2] = motor_sts;
    write_u16_le(response + 3u, motor_val);
    response[5] = output_sts;
    write_u16_le(response + 6u, output_val);
    for (size_t i = 0; i < 8u; ++i)
        response[8] ^= response[i];
    encoder_driver_gw.calibration_service(0, now_us);
}

static void reply_cal_result(uint8_t op,
                             int16_t nsin_vpp,
                             int16_t nsin_off,
                             int16_t ncos_vpp,
                             int16_t ncos_off,
                             int16_t msin_vpp,
                             int16_t msin_off,
                             int16_t mcos_vpp,
                             int16_t mcos_off,
                             int16_t err,
                             uint32_t now_us) {
    assert(operation == op);
    queued = 22u;
    memset(response, 0, sizeof(response));
    response[0] = 0x76u;
    response[1] = op;
    write_i16_le(response + 2u, nsin_vpp);
    write_i16_le(response + 4u, nsin_off);
    write_i16_le(response + 6u, ncos_vpp);
    write_i16_le(response + 8u, ncos_off);
    write_i16_le(response + 10u, msin_vpp);
    write_i16_le(response + 12u, msin_off);
    write_i16_le(response + 14u, mcos_vpp);
    write_i16_le(response + 16u, mcos_off);
    write_i16_le(response + 18u, err);
    response[20] = 0x00u;
    for (size_t i = 0; i < 21u; ++i)
        response[21] ^= response[i];
    encoder_driver_gw.calibration_service(0, now_us);
}

static void failure(uint8_t code) {
    const EncoderCalibrationStatus status = encoder_driver_gw.calibration_status();
    assert(!status.active && status.failed && !status.completed && status.error == code);
}

int main(void) {
    for (uint8_t code = 0xe1; code <= 0xe7; ++code) {
        const uint8_t reason = (uint8_t)(CAL_REASON_GW_E1 + (code - 0xe1u));
        start(1u);
        reply(0x3fu, 0u, true);
        assert(operation == 0x0au);
        reply(code, 0u, true);
        failure(reason);
        start(2u);
        reply(0x36u, 0u, true);
        assert(operation == 0x0au);
        reply(0u, code, true);
        failure(reason);
    }
    start(0u);
    reply(0x36u, 0u, true);
    reply(0xe7u, 0u, true);
    failure(CAL_ENCODER_INVALID_REPLY);
    assert(encoder_driver_gw.calibration_status().stage == 0x36u);
    start(1u);
    reply(0x3fu, 0u, true);
    reply(0u, 0xe7u, true);
    failure(CAL_ENCODER_INVALID_REPLY);
    assert(encoder_driver_gw.calibration_status().stage == 0x3fu);
    for (uint8_t axis = 1u; axis <= 2u; ++axis) {
        const uint8_t stage = axis == 1u ? 0x3fu : 0x36u;
        for (unsigned detail = 0; detail <= 255u; ++detail) {
            start(0u);
            reply(stage, 0u, true);
            assert(encoder_driver_gw.calibration_status().active && operation == 0x0au);
            reply(axis == 1u ? detail : 0xe1u, axis == 2u ? detail : 0xe2u, true);
            failure(detail >= 0xe1u && detail <= 0xe7u
                        ? (uint8_t)(CAL_REASON_GW_E1 + (detail - 0xe1u))
                        : CAL_ENCODER_INVALID_REPLY);
            assert(encoder_driver_gw.calibration_status().stage == stage);
        }
    }
    start(1u);
    operation = 1;
    reply(0x11u, 0u, true);
    failure(CAL_ENCODER_INVALID_REPLY);
    start(1u);
    reply(0x3fu, 0u, true);
    reply(0xe7u, 0u, false);
    failure(CAL_REASON_ENCODER_CHECKSUM);
    start(2u);
    reply_at(0x00u, 0u, true, 500u);
    assert(encoder_driver_gw.calibration_status().active);
    assert(encoder_driver_gw.calibration_status().stage == 0u);
    assert(encoder_driver_gw.calibration_status().progress == 0u);
    encoder_driver_gw.calibration_service(0, 999999u);
    assert(operation == 0u);
    encoder_driver_gw.calibration_service(0, 1000000u);
    assert(operation == 1u);
    reply_at(0x01u, 0u, true, 1000500u);
    assert(encoder_driver_gw.calibration_status().stage == 9u);
    assert(encoder_driver_gw.calibration_status().progress == 100u);
    encoder_driver_gw.calibration_service(0, 2000000u);
    reply_at(0x03u, 0u, true, 2000500u);
    assert(encoder_driver_gw.calibration_status().stage == 11u);
    assert(encoder_driver_gw.calibration_status().progress == 300u);
    encoder_driver_gw.calibration_service(0, 3000000u);
    reply_at(0x0cu, 0u, true, 3000500u);
    assert(encoder_driver_gw.calibration_status().stage == 12u);
    assert(encoder_driver_gw.calibration_status().progress == 400u);
    encoder_driver_gw.calibration_service(0, 4000000u);
    reply_at(0x11u, 0u, true, 4000500u);
    assert(encoder_driver_gw.calibration_status().active && operation == 0x04u);
    reply_cal_result(0x04u, 8100, 28, 8050, -20, 7950, 14, 8000, -10, 61, 4001000u);
    assert(!encoder_driver_gw.calibration_status().active &&
           encoder_driver_gw.calibration_status().completed &&
           encoder_driver_gw.calibration_status().stage == 0x11u &&
           encoder_driver_gw.calibration_status().progress == 1000u);
    {
        const EncoderCalibrationReport rep = encoder_driver_gw.calibration_status().report;
        assert(rep.sequence != 0u);
        assert((rep.flags & ENCODER_CAL_REPORT_COMPLETED) != 0u);
        assert((rep.flags & ENCODER_CAL_REPORT_OUTPUT_RESULT) != 0u);
        assert(rep.output.valid == 1u && rep.output.nsin_vpp == 8100 &&
               rep.output.nsin_offset == 28 && rep.output.err == 61);
    }

    start(0u);
    reply_at(0x11u, 0u, true, 500u);
    assert(encoder_driver_gw.calibration_status().active && operation == 0x02u);
    reply_cal_result(0x02u, 9000, 12, 8950, -8, 8800, 6, 8850, -4, -35, 1000u);
    assert(encoder_driver_gw.calibration_status().active && operation == 0x04u);
    reply_cal_result(0x04u, 8200, 22, 8150, -15, 8050, 10, 8100, -5, 42, 1500u);
    assert(!encoder_driver_gw.calibration_status().active &&
           encoder_driver_gw.calibration_status().completed);
    {
        const EncoderCalibrationReport rep = encoder_driver_gw.calibration_status().report;
        assert((rep.flags & ENCODER_CAL_REPORT_MOTOR_RESULT) != 0u);
        assert((rep.flags & ENCODER_CAL_REPORT_OUTPUT_RESULT) != 0u);
        assert(rep.motor.nsin_vpp == 9000 && rep.motor.err == -35);
        assert(rep.output.nsin_vpp == 8200 && rep.output.err == 42);
    }

    start(1u);
    reply_at(0x11u, 0u, true, 500u);
    assert(encoder_driver_gw.calibration_status().active && operation == 0x02u);
    encoder_driver_gw.calibration_service(0u, 1000501u);
    assert(!encoder_driver_gw.calibration_status().active &&
           encoder_driver_gw.calibration_status().completed &&
           !encoder_driver_gw.calibration_status().failed);

    start(0u);
    reply(0x3fu, 0u, true);
    assert(operation == 0x0au);
    reply_fault_detail(0xe1u, 2600u, 0xe3u, 45u, 1000u);
    failure(CAL_REASON_GW_E1);
    {
        const EncoderCalibrationReport rep = encoder_driver_gw.calibration_status().report;
        assert((rep.flags & ENCODER_CAL_REPORT_FAULT) != 0u);
        assert(rep.motor_fault_sts == 0xe1u && rep.motor_fault_val == 2600u);
        assert(rep.output_fault_sts == 0xe3u && rep.output_fault_val == 45u);
    }
    start(2u);
    reply(0x88u, 0u, true);
    failure(CAL_ENCODER_INVALID_REPLY);
    start(1u);
    link_error = true;
    encoder_driver_gw.calibration_service(0u, 1u);
    failure(CAL_REASON_ENCODER_COMM_LOST);
    link_error = false;
    start(1u);
    reply(0x3fu, 0u, true);
    encoder_driver_gw.calibration_service(0u, 1000501u);
    failure(CAL_REASON_ENCODER_QUERY_TIMEOUT);
    start(1u);
    encoder_driver_gw.calibration_service(0u, 180000000u);
    failure(CAL_ENCODER_FLOW_TIMEOUT);
    start(0u);
    encoder_driver_gw.calibration_service(0u, 360000000u);
    failure(CAL_ENCODER_FLOW_TIMEOUT);
    return 0;
}
