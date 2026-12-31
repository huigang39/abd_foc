#include "torque_sensor.h"
#include <assert.h>
#include <math.h>
#include <string.h>

const TorqueSensorDriver *const torque_sensor_drivers[] = {
    [TORQUE_SENSOR_NONE] = 0,
    [TORQUE_SENSOR_LD] = &torque_sensor_driver_ld,
    [TORQUE_SENSOR_SMH] = &torque_sensor_driver_smh,
    [TORQUE_SENSOR_KW] = &torque_sensor_driver_kw,
};
const size_t torque_sensor_driver_count =
    sizeof(torque_sensor_drivers) / sizeof(torque_sensor_drivers[0]);

static uint8_t rx_buffer[256];
static uint32_t rx_times[256];
static size_t rx_head, rx_tail;
static bool uart_error_flag;
static unsigned uart_send_count, uart_recover_count;

bool uart_start(const UartConfig *config, uint32_t kernel_hz) {
    (void)config;
    (void)kernel_hz;
    rx_head = rx_tail = 0u;
    uart_error_flag = false;
    uart_send_count = 0u;
    uart_recover_count = 0u;
    return true;
}

void uart_service(uint8_t instance, uint32_t now_us) {
    (void)instance;
    (void)now_us;
}

bool uart_failed(uint8_t instance) {
    (void)instance;
    return uart_error_flag;
}

void uart_recover(uint8_t instance) {
    (void)instance;
    rx_head = rx_tail = 0u;
    uart_error_flag = false;
    ++uart_recover_count;
}

size_t uart_read_timed(uint8_t instance, uint8_t *bytes, uint32_t *received_us, size_t capacity) {
    (void)instance;
    if (uart_error_flag || !bytes)
        return 0u;
    size_t count = 0u;
    while (rx_tail != rx_head && count < capacity) {
        bytes[count] = rx_buffer[rx_tail];
        if (received_us)
            received_us[count] = rx_times[rx_tail];
        rx_tail = (rx_tail + 1u) % sizeof(rx_buffer);
        ++count;
    }
    return count;
}

bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size, uint32_t now_us) {
    (void)instance;
    (void)bytes;
    (void)size;
    (void)now_us;
    if (uart_error_flag)
        return false;
    ++uart_send_count;
    return true;
}

static void queue_bytes(const uint8_t *bytes, size_t size, uint32_t now_us) {
    for (size_t i = 0u; i < size; ++i) {
        rx_buffer[rx_head] = bytes[i];
        rx_times[rx_head] = now_us;
        rx_head = (rx_head + 1u) % sizeof(rx_buffer);
    }
}

static void build_ld_frame(float torque_nm, uint8_t out[14]) {
    out[0] = 0x55u;
    out[1] = 0xaau;
    out[2] = 0x01u;
    out[3] = 0x00u;
    out[4] = 0x06u;
    out[5] = 0x51u;
    out[6] = 0x09u;
    memcpy(out + 7, &torque_nm, sizeof(float));
    out[11] = checksum_xor8(out + 3, 8u);
    out[12] = 0xccu;
    out[13] = 0x33u;
}

static void build_smh_frame(uint8_t status, float torque_nm, uint8_t out[6]) {
    const int32_t raw = (int32_t)lroundf(torque_nm * 100.0f);
    const uint32_t encoded = (uint32_t)raw & 0xffffffu;
    out[0] = 0x8au;
    out[1] = status;
    out[2] = (uint8_t)(encoded & 0xffu);
    out[3] = (uint8_t)((encoded >> 8) & 0xffu);
    out[4] = (uint8_t)((encoded >> 16) & 0xffu);
    out[5] = checksum_xor8(out, 5u);
}

typedef struct {
    unsigned count;
    size_t last_size;
} SendTracker;

static bool record_send(void *context, const uint8_t *data, size_t size) {
    (void)data;
    SendTracker *tracker = (SendTracker *)context;
    ++tracker->count;
    tracker->last_size = size;
    return true;
}

static void test_startup_sync_ignores_glitches_and_ack(void) {
    TorqueSensorState state;
    const TorqueSensorConfig cfg = {.model = TORQUE_SENSOR_LD,
                                    .startup_delay_us = 500000u,
                                    .retry_us = 50000u,
                                    .fresh_us = 5000u,
                                    .checksum_failure_us = 0u};
    assert(torque_sensor_init(&state, &cfg, 1000u));
    SendTracker tx = {0};

    torque_sensor_poll(&state, 2000u, record_send, &tx);
    assert(tx.count == 0u);
    torque_sensor_transport_error(&state, 2500u);
    TorqueSensorSnapshot snap = torque_sensor_snapshot(&state, 2500u);
    assert(snap.error == 0u && snap.events == 0u && !snap.valid);
    assert(state.statistics.uart_errors == 0u);

    torque_sensor_poll(&state, 3000u, record_send, &tx);
    assert(tx.count == 1u && tx.last_size == 11u);

    for (uint32_t t = 53000u; t <= 203000u; t += 50000u)
        torque_sensor_poll(&state, t, record_send, &tx);
    assert(tx.count == 5u && state.retries == 0u);
    assert(state.statistics.missing_responses == 0u);
    assert(torque_sensor_snapshot(&state, 203000u).error == 0u);

    static const uint8_t ld_ack[11] = {
        0x55u, 0xaau, 0x01u, 0x00u, 0x03u, 0x51u, 0x09u, 0x01u, 0x5au, 0xccu, 0x33u};
    uint8_t data_frame[14];
    build_ld_frame(-6.75f, data_frame);
    torque_sensor_receive(&state, ld_ack, sizeof(ld_ack), 204000u);
    torque_sensor_receive(&state, data_frame, sizeof(data_frame), 205000u);

    snap = torque_sensor_snapshot(&state, 205000u);
    assert(snap.valid && snap.received && snap.startup_ready);
    assert(snap.error == 0u && snap.events == 0u);
    assert(fabsf(snap.torque_nm - (-6.75f)) < 1e-5f);
    assert(state.statistics.checksum_failures == 0u);
    assert(state.statistics.valid_frames == 1u);

    uint8_t bad_frame[14];
    memcpy(bad_frame, data_frame, sizeof(bad_frame));
    bad_frame[11] ^= 0xffu;
    torque_sensor_receive(&state, bad_frame, sizeof(bad_frame), 206000u);
    snap = torque_sensor_snapshot(&state, 206000u);
    assert((snap.error & TORQUE_SENSOR_CHECKSUM) != 0u);
    assert((snap.events & TORQUE_SENSOR_CHECKSUM) != 0u);
    assert(!snap.valid && state.statistics.checksum_failures == 1u);
}

static void test_startup_timeout_and_post_startup_checksum_fault(void) {
    TorqueSensorState state;
    const TorqueSensorConfig cfg = {.model = TORQUE_SENSOR_LD,
                                    .startup_delay_us = 500000u,
                                    .retry_us = 50000u,
                                    .fresh_us = 5000u,
                                    .checksum_failure_us = 0u};
    assert(torque_sensor_init(&state, &cfg, 0u));
    SendTracker tx = {0};

    torque_sensor_poll(&state, 500000u, record_send, &tx);
    assert(state.startup_ready);
    assert(torque_sensor_snapshot(&state, 505000u).error == 0u);
    assert((torque_sensor_snapshot(&state, 505001u).error & TORQUE_SENSOR_TIMEOUT) != 0u);

    torque_sensor_transport_error(&state, 501000u);
    assert((torque_sensor_snapshot(&state, 501000u).error & TORQUE_SENSOR_TRANSPORT) != 0u);
    assert(state.statistics.uart_errors == 1u);
}

static void test_smh_device_fault_not_suppressed_during_startup(void) {
    TorqueSensorState state;
    const TorqueSensorConfig cfg = {.model = TORQUE_SENSOR_SMH,
                                    .startup_delay_us = 500000u,
                                    .retry_us = 50000u,
                                    .fresh_us = 5000u,
                                    .checksum_failure_us = 0u};
    assert(torque_sensor_init(&state, &cfg, 0u));
    uint8_t fault_frame[6];
    build_smh_frame(0x04u, 0.0f, fault_frame);
    torque_sensor_receive(&state, fault_frame, sizeof(fault_frame), 10000u);
    const TorqueSensorSnapshot snap = torque_sensor_snapshot(&state, 10000u);
    assert((snap.error & 0x100u) != 0u && snap.upload_fault && !snap.valid);
}

static void test_service_and_resume_resync(void) {
    const TorqueSensorUartConfig cfg = {
        .enabled = true,
        .sensor = {.model = TORQUE_SENSOR_LD,
                   .startup_delay_us = 500000u,
                   .retry_us = 50000u,
                   .fresh_us = 5000u,
                   .checksum_failure_us = 0u},
        .uart = {.instance = 3u, .baud = 256000u, .rs485 = true},
    };
    assert(torque_sensor_start(&cfg, 100000000u, 1000u));
    torque_sensor_resume(1000u);

    uint32_t errs = 0u;
    uart_error_flag = true;
    (void)torque_sensor_sample_and_take_errors(1500u, &errs);
    assert(errs == 0u);
    torque_sensor_service(2000u);
    assert(!uart_error_flag && uart_recover_count >= 2u);
    (void)torque_sensor_sample_and_take_errors(2000u, &errs);
    assert(errs == 0u);

    uint8_t frame[14];
    build_ld_frame(12.5f, frame);
    queue_bytes(frame + 6, 8u, 2500u);
    queue_bytes(frame, sizeof(frame), 3000u);
    torque_sensor_service(3000u);
    TorqueSensorSnapshot sample = torque_sensor_sample_and_take_errors(3000u, &errs);
    assert(errs == 0u);
    assert(sample.valid && fabsf(sample.torque_nm - 12.5f) < 1e-5f);

    torque_sensor_resume(100000u);
    uart_error_flag = true;
    (void)torque_sensor_sample_and_take_errors(100500u, &errs);
    assert(errs == 0u);
    torque_sensor_service(101000u);
    (void)torque_sensor_sample_and_take_errors(101000u, &errs);
    assert(errs == 0u);
    queue_bytes(frame + 4, 10u, 101500u);
    queue_bytes(frame, sizeof(frame), 102000u);
    torque_sensor_service(102000u);
    sample = torque_sensor_sample_and_take_errors(102000u, &errs);
    assert(errs == 0u);
    assert(sample.valid && fabsf(sample.torque_nm - 12.5f) < 1e-5f);

    uart_error_flag = true;
    (void)torque_sensor_sample_and_take_errors(102500u, &errs);
    assert((errs & TORQUE_SENSOR_TRANSPORT) != 0u);
    torque_sensor_service(103000u);
    (void)torque_sensor_sample_and_take_errors(103000u, &errs);
    assert((errs & TORQUE_SENSOR_TRANSPORT) != 0u);
}

int main(void) {
    test_startup_sync_ignores_glitches_and_ack();
    test_startup_timeout_and_post_startup_checksum_fault();
    test_smh_device_fault_not_suppressed_during_startup();
    test_service_and_resume_resync();
    return 0;
}
