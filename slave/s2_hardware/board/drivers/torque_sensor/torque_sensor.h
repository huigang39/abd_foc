#ifndef TORQUE_SENSOR_H
#define TORQUE_SENSOR_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "checksum.h"
#include "byte_order.h"
#include "uart.h"
#include "../driver_statistics.h"

static inline bool torque_sensor_modbus_crc_valid(const uint8_t *frame, size_t size) {
    return size >= 2u &&
           checksum_crc16_modbus(frame, size - 2u) == byte_order_read_u16_le(frame + size - 2u);
}

typedef enum {
    TORQUE_SENSOR_NONE = 0,
    TORQUE_SENSOR_LD = 1,
    TORQUE_SENSOR_SMH,
    TORQUE_SENSOR_KW
} TorqueSensorModel;

typedef enum {
    TORQUE_SENSOR_WAIT,
    TORQUE_SENSOR_SAMPLE,
    TORQUE_SENSOR_DIAGNOSTIC,
    TORQUE_SENSOR_ERROR
} TorqueSensorEvent;

enum {
    TORQUE_SENSOR_TIMEOUT = 1u,
    TORQUE_SENSOR_CHECKSUM = 2u,
    TORQUE_SENSOR_TRANSPORT = 4u,
    TORQUE_SENSOR_INVALID_DATA = 8u,
    TORQUE_SENSOR_DEVICE_FAULT_FLAG = 0x100u
};

typedef struct {
    float torque_nm;
    uint32_t error;
    uint8_t status;
    bool data_frame;
} TorqueSensorResult;

typedef struct {
    TorqueSensorModel model;
    uint8_t frame[17];
    size_t count;
} TorqueSensorParser;

typedef struct {
    TorqueSensorModel model;
    bool smh_mode;
    uint32_t sample_period_us;
    bool (*accepted)(const uint8_t *frame, size_t count);
    size_t (*frame_size)(const uint8_t *frame);
    bool (*valid)(const uint8_t *frame, size_t size);
    TorqueSensorEvent (*extract)(const uint8_t *frame, size_t size, TorqueSensorResult *out);
    const uint8_t *start_command;
    uint8_t start_size;
} TorqueSensorDriver;

extern const TorqueSensorDriver torque_sensor_driver_ld, torque_sensor_driver_smh;
extern const TorqueSensorDriver torque_sensor_driver_kw;
extern const TorqueSensorDriver *const torque_sensor_drivers[];
extern const size_t torque_sensor_driver_count;

typedef struct {
    TorqueSensorModel model;
    uint32_t startup_delay_us, retry_us, fresh_us, checksum_failure_us;
} TorqueSensorConfig;

typedef bool (*TorqueSensorSend)(void *context, const uint8_t *data, size_t size);

typedef struct {
    TorqueSensorConfig config;
    const TorqueSensorDriver *driver;
    TorqueSensorParser parser;
    DriverStatistics statistics;
    uint32_t started_us, last_start_us, last_sample_us, last_query_us;
    uint32_t frames, errors, retries, error, pending_errors;
    uint32_t checksum_started_us, checksum_errors;
    uint32_t frame_deadline_us, frame_credit;
    float torque_nm;
    uint8_t diagnostic_status;
    bool configured, have_sample, received, startup_ready, start_pending, upload_fault,
        stop_pending;
    bool query_pending, query_sent, diagnostic_valid, timeout_active, cadence_locked;
} TorqueSensorState;

bool torque_sensor_init(TorqueSensorState *state,
                        const TorqueSensorConfig *config,
                        uint32_t now_us);

void torque_sensor_receive(TorqueSensorState *state,
                           const uint8_t *data,
                           size_t size,
                           uint32_t now_us);
void torque_sensor_poll(TorqueSensorState *state,
                        uint32_t now_us,
                        TorqueSensorSend send,
                        void *context);

void torque_sensor_transport_error(TorqueSensorState *state, uint32_t now_us);

typedef struct {
    bool enabled;
    TorqueSensorConfig sensor;
    UartConfig uart;
} TorqueSensorUartConfig;

extern const TorqueSensorUartConfig torque_sensor_uart_config;

bool torque_sensor_start(const TorqueSensorUartConfig *config, uint32_t kernel_hz, uint32_t now_us);
void torque_sensor_service(uint32_t now_us);
void torque_sensor_resume(uint32_t now_us);

typedef struct {
    float torque_nm;
    uint32_t sample_us, sequence, error, events, checksum_started_us, checksum_errors;
    uint8_t diagnostic_status;
    bool valid, received, startup_ready, diagnostic_valid, upload_fault;
} TorqueSensorSnapshot;

TorqueSensorSnapshot torque_sensor_snapshot(const TorqueSensorState *state, uint32_t now_us);
TorqueSensorSnapshot torque_sensor_sample_and_take_errors(uint32_t now_us, uint32_t *errors);
DriverStatistics torque_sensor_statistics(uint32_t now_us);

#endif
