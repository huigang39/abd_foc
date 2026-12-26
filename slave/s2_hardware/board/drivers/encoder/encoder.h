#ifndef ENCODER_H
#define ENCODER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdatomic.h>

#include "uart.h"
#include "../driver_statistics.h"

#define ENCODER_MAX_FRAME_BYTES 32u

enum {
    ENCODER_TIMEOUT = 1u,
    ENCODER_CHECKSUM = 2u,
    ENCODER_GW_OVERVELOCITY = 4u,
    ENCODER_GW_AIRGAP = 8u,
    ENCODER_GW_OVERTEMPERATURE = 16u
};

typedef enum {
    ENCODER_MODEL_NONE = 0,
    ENCODER_MODEL_GW = 1,
    ENCODER_MODEL_JG = 2
} EncoderModel;

typedef struct {
    uint8_t model;
    uint8_t request_byte, header_byte, frame_bytes, header_offset;
    uint8_t motor_offset, output_offset;
    uint8_t status_offset, status_mask, status_expected, checksum_start;
    uint32_t motor_counts_per_rev, output_counts_per_rev;
    float motor_scale_rad, output_scale_rad, motor_offset_rad, output_offset_rad;
    uint32_t request_period_us, response_timeout_us, motor_fresh_timeout_us,
        output_fresh_timeout_us, startup_delay_us, checksum_failure_us;
    uint32_t calibration_query_us, calibration_tx_us, calibration_single_us, calibration_both_us;
} EncoderConfig;

typedef struct {
    bool active, completed, failed;
    uint8_t stage, error;
    uint16_t progress;
    EncoderCalibrationReport report;
} EncoderCalibrationStatus;

typedef struct {
    float motor_angle_rad, output_angle_rad;
    uint32_t motor_count, output_count, sample_us, received_us, sequence;
    uint32_t motor_errors, output_errors, checksum_started_us;
    uint8_t device_status;
    bool motor_valid, output_valid, checksum_failing, received;
} EncoderSnapshot;

typedef struct {
    const char *vendor;
    bool dual_axis;
    uint32_t (*status_errors)(const EncoderConfig *config, uint8_t status);
    bool (*calibration_start)(uint8_t target, uint32_t now_us);
    void (*calibration_service)(uint8_t uart_instance, uint32_t now_us);
    void (*calibration_cancel)(void);
    EncoderCalibrationStatus (*calibration_status)(void);
    void (*set_calibration_limits)(uint32_t query_us,
                                   uint32_t tx_us,
                                   uint32_t single_us,
                                   uint32_t both_us);
} EncoderDriver;

typedef struct {
    EncoderConfig config;
    const EncoderDriver *driver;
    EncoderSnapshot published[2];
    DriverStatistics statistics;
    atomic_uint published_index, pending_errors;
    uint32_t boot_us, request_us;
    uint8_t frame[ENCODER_MAX_FRAME_BYTES], used;
    bool configured, started, waiting, requested, response_invalid, timeout_active;
} EncoderState;

bool encoder_init(EncoderState *state, const EncoderConfig *config, uint32_t now_us);

bool encoder_poll(EncoderState *state, uint32_t now_us, uint8_t *request);
void encoder_receive(EncoderState *state, uint8_t byte, uint32_t now_us);

void encoder_transport_error(EncoderState *state);
EncoderSnapshot encoder_snapshot(const EncoderState *state, uint32_t now_us);

extern const EncoderDriver encoder_driver_gw, encoder_driver_jg, encoder_driver_none;
extern const EncoderDriver *const encoder_drivers[];
extern const size_t encoder_driver_count;

bool encoder_start(const EncoderConfig *config,
                   const UartConfig *uart,
                   uint32_t kernel_hz,
                   uint32_t now_us);
void encoder_service(uint32_t now_us);
void encoder_control_step(uint32_t now_us);
void encoder_resume(uint32_t now_us);
EncoderSnapshot encoder_sample(uint32_t now_us);
DriverStatistics encoder_statistics(uint32_t now_us);
bool encoder_calibration_start(uint8_t target, uint32_t now_us);
void encoder_calibration_cancel(void);
EncoderCalibrationStatus encoder_calibration_status(void);

#endif
