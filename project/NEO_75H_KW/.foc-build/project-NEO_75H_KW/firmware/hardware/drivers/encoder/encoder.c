#include "encoder.h"

#include "uart.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

#define ENCODER_TAU 6.28318530717958647692f
#define ENCODER_TIME_HALF UINT32_C(0x80000000)

_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "encoder snapshot publication must be lock-free");

__attribute__((weak)) const EncoderDriver encoder_driver = {0};

static bool interval_valid(uint32_t value)
{
    return value > 0u && value < ENCODER_TIME_HALF;
}

static bool includes(uint8_t start, uint8_t index)
{
    return index >= start && index < (unsigned)start + 3u;
}

static bool config_valid(const EncoderConfig *c)
{
    if (c != NULL && c->output_offset != 0u && !encoder_driver.dual_axis) return false;
    if (c == NULL || c->frame_bytes < 9u || c->frame_bytes > ENCODER_MAX_FRAME_BYTES ||
        c->motor_offset == 0u || c->output_offset == 0u ||
        (unsigned)c->motor_offset + 3u >= c->frame_bytes ||
        (unsigned)c->output_offset + 3u >= c->frame_bytes ||
        includes(c->motor_offset, c->output_offset) || includes(c->output_offset, c->motor_offset) ||
        c->status_offset == 0u || c->status_offset >= c->frame_bytes - 1u ||
        includes(c->motor_offset, c->status_offset) || includes(c->output_offset, c->status_offset) ||
        c->checksum_start >= c->frame_bytes - 1u || (c->status_expected & (uint8_t)~c->status_mask) != 0u ||
        c->motor_counts_per_rev == 0u || c->motor_counts_per_rev > UINT32_C(0x1000000) ||
        c->output_counts_per_rev == 0u || c->output_counts_per_rev > UINT32_C(0x1000000) ||
        !isfinite(c->motor_scale_rad) || c->motor_scale_rad == 0.0f ||
        !isfinite(c->output_scale_rad) || c->output_scale_rad == 0.0f ||
        !isfinite(c->motor_offset_rad) || !isfinite(c->output_offset_rad) ||
        !interval_valid(c->request_period_us) || !interval_valid(c->response_timeout_us) ||
        !interval_valid(c->motor_fresh_timeout_us) || !interval_valid(c->output_fresh_timeout_us) || c->startup_delay_us >= ENCODER_TIME_HALF) return false;
    return isfinite((float)(c->motor_counts_per_rev - 1u) * c->motor_scale_rad + c->motor_offset_rad) &&
        isfinite((float)(c->output_counts_per_rev - 1u) * c->output_scale_rad + c->output_offset_rad);
}

bool encoder_init(EncoderState *s, const EncoderConfig *config, uint32_t now_us)
{
    if (s == NULL) return false;
    EncoderConfig requested = {0};
    if (config != NULL) requested = *config;
    memset(s, 0, sizeof(*s));
    atomic_init(&s->published_index, 0u);
    atomic_init(&s->pending_errors, 0u);
    if (!config_valid(&requested)) return false;
    s->config = requested;
    s->boot_us = now_us;
    s->configured = true;
    return true;
}

static void publish(EncoderState *s, EncoderSnapshot value)
{
    const unsigned index = atomic_load_explicit(&s->published_index, memory_order_relaxed) ^ 1u;
    s->published[index] = value;
    atomic_store_explicit(&s->published_index, index, memory_order_release);
}

static void invalidate(EncoderState *s, uint32_t error)
{
    if (s == NULL || !s->configured) return;
    EncoderSnapshot value = s->published[atomic_load_explicit(&s->published_index, memory_order_relaxed)];
    value.motor_valid = value.output_valid = false;
    value.motor_errors = value.output_errors = error;
    publish(s, value);
    atomic_fetch_or_explicit(&s->pending_errors, error, memory_order_release);
}

static void receive_error(EncoderState *s)
{
    invalidate(s, ENCODER_CHECKSUM);
    s->response_invalid = true;
}

void encoder_transport_error(EncoderState *s)
{
    if (s == NULL || !s->configured) return;
    invalidate(s, s->response_invalid ? ENCODER_CHECKSUM : ENCODER_TIMEOUT);
    s->waiting = false;
    s->used = 0u;
}

EncoderSnapshot encoder_snapshot(const EncoderState *s, uint32_t now_us)
{
    if (s == NULL || !s->configured) return (EncoderSnapshot){0};
    EncoderSnapshot value = s->published[atomic_load_explicit(&s->published_index, memory_order_acquire)];

    const uint32_t age = now_us - value.sample_us;
    if (age > s->config.motor_fresh_timeout_us || age >= ENCODER_TIME_HALF) {
        value.motor_valid = false;
        if (!value.motor_errors) value.motor_errors = ENCODER_TIMEOUT;
    }
    if (age > s->config.output_fresh_timeout_us || age >= ENCODER_TIME_HALF) {
        value.output_valid = false;
        if (!value.output_errors) value.output_errors = ENCODER_TIMEOUT;
    }
    return value;
}

bool encoder_poll(EncoderState *s, uint32_t now_us, uint8_t *request)
{
    if (s == NULL || !s->configured || request == NULL) return false;
    if (!s->started) {
        const uint32_t age = now_us - s->boot_us;
        if (age >= ENCODER_TIME_HALF || age < s->config.startup_delay_us) return false;
        s->started = true;
    }
    if (s->waiting) {
        const uint32_t age = now_us - s->request_us;
        if (age <= s->config.response_timeout_us && age < ENCODER_TIME_HALF) return false;
        encoder_transport_error(s);
    }
    if (s->requested) {
        const uint32_t age = now_us - s->request_us;
        if (age >= ENCODER_TIME_HALF) { encoder_transport_error(s); return false; }
        if (age < s->config.request_period_us) return false;
    }
    s->request_us = now_us;
    s->requested = s->waiting = true;
    s->response_invalid = false;
    s->used = 0u;
    *request = s->config.request_byte;
    return true;
}

static uint32_t read_le24(const uint8_t *bytes)
{
    return (uint32_t)bytes[0] | ((uint32_t)bytes[1] << 8) | ((uint32_t)bytes[2] << 16);
}

static float angle(uint32_t count, float scale, float offset)
{
    const float phase = fmodf((float)count * scale + offset, ENCODER_TAU);
    return phase < 0.0f ? phase + ENCODER_TAU : phase;
}

void encoder_receive(EncoderState *s, uint8_t byte, uint32_t now_us)
{
    if (s == NULL || !s->configured || !s->waiting) return;
    const uint32_t age = now_us - s->request_us;
    if (age > s->config.response_timeout_us || age >= ENCODER_TIME_HALF) {
        encoder_transport_error(s);
        return;
    }
    s->frame[s->used++] = byte;
    if (s->used < s->config.frame_bytes) return;
    uint8_t checksum = 0u;
    for (unsigned i = s->config.checksum_start; i < s->config.frame_bytes; ++i) checksum ^= s->frame[i];
    if (s->frame[0] != s->config.header_byte || checksum != 0u) {
        receive_error(s);
        --s->used;
        memmove(s->frame, s->frame + 1, s->used);
        return;
    }
    const uint32_t motor = read_le24(s->frame + s->config.motor_offset);
    const uint32_t output = read_le24(s->frame + s->config.output_offset);
    if ((s->frame[s->config.status_offset] & s->config.status_mask) != s->config.status_expected ||
        motor >= s->config.motor_counts_per_rev || output >= s->config.output_counts_per_rev) {
        receive_error(s);
        s->waiting = false;
        s->used = 0u;
        return;
    }
    const unsigned index = atomic_load_explicit(&s->published_index, memory_order_relaxed);
    EncoderSnapshot value = {
        .motor_angle_rad = angle(motor, s->config.motor_scale_rad, s->config.motor_offset_rad),
        .output_angle_rad = angle(output, s->config.output_scale_rad, s->config.output_offset_rad),
        .motor_count = motor, .output_count = output,
        .sample_us = s->request_us, .received_us = now_us,
        .sequence = s->published[index].sequence + 1u,
        .motor_valid = true, .output_valid = true,
    };
    if (!isfinite(value.motor_angle_rad) || !isfinite(value.output_angle_rad)) {
        receive_error(s);
        s->waiting = false;
        s->used = 0u;
        return;
    }
    publish(s, value);
    s->waiting = false;
    s->used = 0u;
}

static EncoderState cell;
static uint8_t uart_instance;
static bool uart_ready;

bool encoder_start(const EncoderConfig *config, const UartConfig *uart,
    uint32_t kernel_hz, uint32_t now_us)
{
    uart_ready = false;
    if (!encoder_init(&cell, config, now_us) || uart == NULL || uart->baud == 0u ||
        !uart_start(uart, kernel_hz))
        return false;
    uart_instance = uart->instance;
    uart_ready = true;
    return true;
}

void encoder_service(uint32_t now_us)
{
    if (!uart_ready) return;
    uint8_t bytes[16u];
    for (;;) {
        if (uart_failed(uart_instance)) {
            receive_error(&cell);
            cell.waiting = false;
            cell.used = 0u;
            uart_recover(uart_instance);
            return;
        }
        const size_t received = uart_read(uart_instance, bytes, sizeof bytes);
        for (size_t index = 0; index < received; ++index) encoder_receive(&cell, bytes[index], now_us);
        if (received < sizeof bytes) break;
    }
    if (uart_failed(uart_instance)) {
        receive_error(&cell);
        cell.waiting = false;
        cell.used = 0u;
        uart_recover(uart_instance);
        return;
    }
    uart_service(uart_instance);
    if (uart_busy(uart_instance)) return;
    uint8_t request;
    if (encoder_poll(&cell, now_us, &request)) {
        if (!uart_send(uart_instance, &request, 1u)) encoder_transport_error(&cell);
        uart_service(uart_instance);
    }
}

EncoderSnapshot encoder_sample(uint32_t now_us)
{
    if (!uart_ready) return (EncoderSnapshot){0};
    EncoderSnapshot snapshot = encoder_snapshot(&cell, now_us);

    const uint32_t pending = atomic_exchange_explicit(&cell.pending_errors, 0u, memory_order_acquire);
    snapshot.motor_errors |= pending;
    snapshot.output_errors |= pending;
    if (uart_failed(uart_instance)) {
        snapshot.motor_valid = snapshot.output_valid = false;
        snapshot.motor_errors |= ENCODER_CHECKSUM;
        snapshot.output_errors |= ENCODER_CHECKSUM;
    }
    return snapshot;
}
