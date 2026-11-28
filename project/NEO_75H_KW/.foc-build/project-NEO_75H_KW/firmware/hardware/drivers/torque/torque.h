#ifndef TORQUE_H
#define TORQUE_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "checksum.h"
#include "math_util.h"
#include "uart.h"

typedef enum { TORQUE_NONE = 0, TORQUE_LD = 1, TORQUE_SMH, TORQUE_KW, TORQUE_XH } TorqueModel;
typedef enum { TORQUE_WAIT, TORQUE_SAMPLE, TORQUE_DIAGNOSTIC, TORQUE_ERROR } TorqueEvent;
typedef struct {
    float torque_nm;
    uint32_t error;
    uint8_t status;
} TorqueResult;
typedef struct {
    TorqueModel model;
    uint8_t frame[17];
    size_t count;
} TorqueParser;


typedef struct {
    TorqueModel model;
    bool smh_mode;
    bool (*accepted)(const uint8_t *frame, size_t count);
    size_t (*frame_size)(const uint8_t *frame);
    bool (*valid)(const uint8_t *frame, size_t size);
    TorqueEvent (*extract)(const uint8_t *frame, size_t size, TorqueResult *out);
    const uint8_t *start_command;
    uint8_t start_size;
} TorqueDriver;
extern const TorqueDriver torque_driver;

typedef struct {
    TorqueModel model;
    uint32_t startup_delay_us, retry_us, fresh_us;
} TorqueConfig;

typedef bool (*TorqueSend)(void *context, const uint8_t *data, size_t size);
typedef struct {
    TorqueConfig config;
    TorqueParser parser;
    uint32_t started_us, last_start_us, last_sample_us, last_query_us;
    uint32_t frames, errors, retries, error;
    float torque_nm;
    uint8_t diagnostic_status;
    bool configured, have_sample, startup_ready, start_pending, upload_fault, stop_pending;
    bool query_pending, query_sent, diagnostic_valid;
} TorqueState;

bool torque_init(TorqueState *state, const TorqueConfig *config, uint32_t now_us);

void torque_receive(TorqueState *state, const uint8_t *data, size_t size, uint32_t now_us);
void torque_poll(TorqueState *state, uint32_t now_us, TorqueSend send, void *context);

void torque_transport_error(TorqueState *state);

typedef struct {
    bool enabled;
    TorqueConfig sensor;
    UartConfig uart;
} TorqueUartConfig;
extern const TorqueUartConfig torque_uart_config;

bool torque_start(const TorqueUartConfig *config, uint32_t kernel_hz, uint32_t now_us);
void torque_service(uint32_t now_us);

typedef struct {
    float torque_nm;
    uint32_t sample_us, error;
    uint8_t diagnostic_status;
    bool valid, diagnostic_valid, upload_fault;
} TorqueSnapshot;
TorqueSnapshot torque_snapshot(const TorqueState *state, uint32_t now_us);
TorqueSnapshot torque_sample(uint32_t now_us);
#endif
