#include "encoder.h"
#include <assert.h>
#include <math.h>
#include <stddef.h>
#include <string.h>

const EncoderDriver *const encoder_drivers[] = {
    [ENCODER_MODEL_NONE] = 0,
    [ENCODER_MODEL_GW] = &encoder_driver_gw,
    [ENCODER_MODEL_JG] = &encoder_driver_jg,
};
const size_t encoder_driver_count = sizeof(encoder_drivers) / sizeof(encoder_drivers[0]);

static bool uart_started;
static uint8_t active_instance;

bool uart_start(const UartConfig *config, uint32_t kernel_hz) {
    (void)kernel_hz;
    if (!config || config->baud == 0u)
        return false;
    active_instance = config->instance;
    uart_started = true;
    return true;
}

bool uart_set_receiver(uint8_t instance, UartReceiver receiver, void *context) {
    (void)receiver;
    (void)context;
    return uart_started && instance == active_instance;
}

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us) {
    (void)instance;
    (void)bytes;
    (void)size;
    (void)now_us;
    return true;
}

bool uart_submit(
    uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us, uint32_t timeout_us) {
    (void)instance;
    (void)bytes;
    (void)size;
    (void)now_us;
    (void)timeout_us;
    return true;
}

void uart_service(uint8_t instance, uint32_t now_us) {
    (void)instance;
    (void)now_us;
}

size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity) {
    (void)instance;
    (void)bytes;
    (void)capacity;
    return 0u;
}

size_t uart_read_timed(uint8_t instance, uint8_t *bytes, uint32_t *times_us, size_t capacity) {
    (void)instance;
    (void)bytes;
    (void)times_us;
    (void)capacity;
    return 0u;
}

bool uart_busy(uint8_t instance) {
    (void)instance;
    return false;
}

bool uart_failed(uint8_t instance) {
    (void)instance;
    return false;
}

void uart_cancel(uint8_t instance) {
    (void)instance;
}

void uart_recover(uint8_t instance) {
    (void)instance;
}

static EncoderConfig base_config(uint8_t model, uint8_t output_offset) {
    return (EncoderConfig){
        .model = model,
        .request_byte = 0x3bu,
        .header_byte = 0x3bu,
        .frame_bytes = 9u,
        .header_offset = 0u,
        .motor_offset = 1u,
        .output_offset = output_offset,
        .status_offset = 7u,
        .status_mask = 0u,
        .status_expected = 0u,
        .checksum_start = 0u,
        .motor_counts_per_rev = 131072u,
        .output_counts_per_rev = output_offset ? 524288u : 0u,
        .motor_scale_rad = 4.79368996e-5f,
        .output_scale_rad = output_offset ? 1.19842249e-5f : 0.0f,
        .request_period_us = 50u,
        .response_timeout_us = 250u,
        .motor_fresh_timeout_us = 250u,
        .output_fresh_timeout_us = 250u,
        .startup_delay_us = 0u,
        .checksum_failure_us = 0u,
    };
}

int main(void) {
    EncoderState state;
    const EncoderConfig gw_dual = base_config(ENCODER_MODEL_GW, 4u);
    assert(encoder_init(&state, &gw_dual, 0u));
    assert(state.driver == &encoder_driver_gw);

    uint8_t req = 0u;
    assert(encoder_poll(&state, 100u, &req) && req == 0x3bu);
    uint8_t frame[9] = {0x3bu, 0x01u, 0x00u, 0x00u, 0x02u, 0x00u, 0x00u, 0x05u, 0x00u};
    for (unsigned i = 0; i < 8u; ++i)
        frame[8] ^= frame[i];
    for (unsigned i = 0; i < 9u; ++i)
        encoder_receive(&state, frame[i], 120u);
    const EncoderSnapshot snap = encoder_snapshot(&state, 120u);
    assert(snap.motor_valid && snap.output_valid);
    assert(snap.motor_count == 1u && snap.output_count == 2u);
    assert((snap.motor_errors & (ENCODER_GW_OVERVELOCITY | ENCODER_GW_AIRGAP)) ==
           (ENCODER_GW_OVERVELOCITY | ENCODER_GW_AIRGAP));

    const EncoderConfig jg_dual = base_config(ENCODER_MODEL_JG, 4u);
    assert(!encoder_init(&state, &jg_dual, 0u));

    const EncoderConfig jg_single = base_config(ENCODER_MODEL_JG, 0u);
    assert(encoder_init(&state, &jg_single, 0u));
    assert(state.driver == &encoder_driver_jg);

    const EncoderConfig invalid_model = base_config(99u, 0u);
    assert(!encoder_init(&state, &invalid_model, 0u));

    const UartConfig uart = {.instance = 2u, .baud = 6250000u};
    assert(encoder_start(&gw_dual, &uart, 100000000u, 0u));
    assert(((encoder_statistics(0u).flags >> 8) & 0xffu) == 1u);

    assert(encoder_start(&jg_single, &uart, 100000000u, 0u));
    assert(((encoder_statistics(0u).flags >> 8) & 0xffu) == 2u);

    EncoderConfig gw_9a = base_config(ENCODER_MODEL_GW, 3u);
    gw_9a.request_byte = 0x9au;
    gw_9a.header_byte = 0x9au;
    gw_9a.frame_bytes = 10u;
    gw_9a.motor_offset = 1u;
    gw_9a.output_offset = 3u;
    gw_9a.status_offset = 8u;
    gw_9a.request_period_us = 64u;
    gw_9a.response_timeout_us = 500u;
    gw_9a.motor_fresh_timeout_us = 500u;
    gw_9a.output_fresh_timeout_us = 500u;
    assert(encoder_init(&state, &gw_9a, 0u));
    assert(encoder_poll(&state, 100u, &req) && req == 0x9au);
    uint8_t frame_9a[10] = {
        0x9au,
        0x45u,
        0x23u,
        0x19u,
        0x78u,
        0x56u,
        0x34u,
        0x12u,
        0x10u,
        0x00u,
    };
    for (unsigned i = 0; i < 9u; ++i)
        frame_9a[9] ^= frame_9a[i];
    for (unsigned i = 0; i < 10u; ++i)
        encoder_receive(&state, frame_9a[i], 140u);
    const EncoderSnapshot snap_9a = encoder_snapshot(&state, 140u);
    assert(snap_9a.motor_valid && snap_9a.output_valid);
    assert(snap_9a.motor_count == 0x12345u);
    assert(snap_9a.output_count == 0x56789u);
    assert(snap_9a.device_status == 0x10u);
    assert(snap_9a.motor_errors == 0u && snap_9a.output_errors == 0u);

    assert(encoder_poll(&state, 200u, &req) && req == 0x9au);
    uint8_t bad_motor_9a[10] = {
        0x9au,
        0x45u,
        0x23u,
        0x29u,
        0x78u,
        0x56u,
        0x00u,
        0x00u,
        0x00u,
        0x00u,
    };
    for (unsigned i = 0; i < 9u; ++i)
        bad_motor_9a[9] ^= bad_motor_9a[i];
    for (unsigned i = 0; i < 10u; ++i)
        encoder_receive(&state, bad_motor_9a[i], 240u);
    assert(encoder_snapshot(&state, 240u).sequence == snap_9a.sequence);

    assert(encoder_poll(&state, 300u, &req) && req == 0x9au);
    uint8_t bad_output_9a[10] = {
        0x9au,
        0x00u,
        0x00u,
        0x00u,
        0x00u,
        0x80u,
        0x00u,
        0x00u,
        0x00u,
        0x00u,
    };
    for (unsigned i = 0; i < 9u; ++i)
        bad_output_9a[9] ^= bad_output_9a[i];
    for (unsigned i = 0; i < 10u; ++i)
        encoder_receive(&state, bad_output_9a[i], 340u);
    assert(encoder_snapshot(&state, 340u).sequence == snap_9a.sequence);

    EncoderConfig bad_overlap = gw_9a;
    bad_overlap.request_byte = 0x1au;
    bad_overlap.header_byte = 0x1au;
    assert(!encoder_init(&state, &bad_overlap, 0u));

    EncoderConfig bad_bits = gw_9a;
    bad_bits.output_counts_per_rev = UINT32_C(0x200000);
    assert(!encoder_init(&state, &bad_bits, 0u));

    EncoderConfig gw_1b = base_config(ENCODER_MODEL_GW, 0u);
    gw_1b.request_byte = 0x1bu;
    gw_1b.header_byte = 0x1bu;
    gw_1b.frame_bytes = 8u;
    gw_1b.motor_offset = 1u;
    gw_1b.status_offset = 6u;
    assert(encoder_init(&state, &gw_1b, 0u));
    assert(encoder_poll(&state, 100u, &req) && req == 0x1bu);
    uint8_t frame_1b[8] = {
        0x1bu,
        0x45u,
        0x23u,
        0x01u,
        0x00u,
        0x00u,
        0x00u,
        0x00u,
    };
    for (unsigned i = 0; i < 7u; ++i)
        frame_1b[7] ^= frame_1b[i];
    for (unsigned i = 0; i < 8u; ++i)
        encoder_receive(&state, frame_1b[i], 130u);
    const EncoderSnapshot snap_1b = encoder_snapshot(&state, 130u);
    assert(snap_1b.motor_valid && !snap_1b.output_valid);
    assert(snap_1b.motor_count == 0x12345u);

    const float extreme_offsets[] = {-1.0e-8f, 6.283185307f, 1.0e12f, -1.0e12f, 1.0e20f, -1.0e20f};
    for (unsigned k = 0; k < sizeof(extreme_offsets) / sizeof(*extreme_offsets); ++k) {
        EncoderConfig ext = gw_1b;
        ext.motor_offset_rad = extreme_offsets[k];
        assert(encoder_init(&state, &ext, 0u));
        assert(encoder_poll(&state, 100u, &req));
        uint8_t zero_frame[8] = {0x1bu, 0u, 0u, 0u, 0u, 0u, 0u, 0x1bu};
        for (unsigned i = 0; i < 8u; ++i)
            encoder_receive(&state, zero_frame[i], 120u);
        const EncoderSnapshot s = encoder_snapshot(&state, 120u);
        assert(s.motor_valid && isfinite(s.motor_angle_rad));
        assert(s.motor_angle_rad >= 0.0f && s.motor_angle_rad < 6.28318530717958647692f);
    }
    return 0;
}
