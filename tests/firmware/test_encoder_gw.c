#include "encoder.h"
#include <assert.h>
#include <string.h>

static uint8_t response[9], operation;
static size_t queued;
static bool link_error;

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

bool uart_submit(uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us,
                 uint32_t timeout_us) {
    (void)instance;
    (void)now_us;
    (void)timeout_us;
    assert(size == 5u && bytes[0] == 0x76u);
    operation = bytes[1];
    return true;
}

static void start(uint8_t target) {
    assert(encoder_driver.calibration_start(target, 0u));
    encoder_driver.calibration_service(0, 0u);
    assert(operation == 0u);
}

static void reply(uint8_t motor, uint8_t output, bool valid) {
    queued = operation == 0x0au ? 9u : 5u;
    memset(response, 0, sizeof(response));
    response[0] = 0x76u;
    response[1] = operation;
    response[2] = motor;
    if (queued == 9u) response[5] = output;
    for (size_t i = 0; i < queued - 1u; ++i) response[queued - 1u] ^= response[i];
    if (!valid) response[queued - 1u] ^= 1u;
    encoder_driver.calibration_service(0, 500u);
}

static void failure(uint8_t code) {
    const EncoderCalibrationStatus status = encoder_driver.calibration_status();
    assert(!status.active && status.failed && !status.completed && status.error == code);
}

int main(void) {
    // Both detail bytes must be decoded only after the matching status and checksum.
    for (uint8_t code = 0xe1; code <= 0xe7; ++code) {
        start(1u);
        reply(0x3fu, 0u, true);
        assert(operation == 0x0au);
        reply(code, 0u, true);
        failure(code);
        start(2u);
        reply(0x36u, 0u, true);
        assert(operation == 0x0au);
        reply(0u, code, true);
        failure(code);
    }
    start(0u);
    reply(0x36u, 0u, true);
    reply(0xe7u, 0u, true);
    failure(0xf3u);
    assert(encoder_driver.calibration_status().stage == 0x36u);
    start(1u);
    reply(0x3fu, 0u, true);
    reply(0u, 0xe7u, true);
    failure(0xf3u);
    assert(encoder_driver.calibration_status().stage == 0x3fu);
    for (uint8_t axis = 1u; axis <= 2u; ++axis) {
        const uint8_t stage = axis == 1u ? 0x3fu : 0x36u;
        for (unsigned detail = 0; detail <= 255u; ++detail) {
            start(0u);
            reply(stage, 0u, true);
            assert(encoder_driver.calibration_status().active && operation == 0x0au);
            reply(axis == 1u ? detail : 0xe1u, axis == 2u ? detail : 0xe2u, true);
            failure(detail >= 0xe1u && detail <= 0xe7u ? detail : 0xf3u);
            assert(encoder_driver.calibration_status().stage == stage);
        }
    }
    // A valid checksum does not turn the wrong command into a status.
    start(1u);
    operation = 1;
    reply(0x11u, 0u, true);
    failure(0xf3u);
    start(1u);
    reply(0x3fu, 0u, true);
    reply(0xe7u, 0u, false);
    failure(0xf2u);
    start(2u);
    reply(0x88u, 0u, true);
    failure(0xf3u);
    start(1u);
    link_error = true;
    encoder_driver.calibration_service(0u, 1u);
    failure(0xf1u);
    link_error = false;
    start(1u);
    reply(0x3fu, 0u, true);
    encoder_driver.calibration_service(0u, 1000501u);
    failure(0xf0u);
    start(1u);
    encoder_driver.calibration_service(0u, 180000000u);
    failure(0xf7u);
    start(0u);
    encoder_driver.calibration_service(0u, 360000000u);
    failure(0xf7u);
    return 0;
}
