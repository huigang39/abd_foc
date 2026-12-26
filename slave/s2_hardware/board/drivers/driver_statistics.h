#ifndef DRIVER_STATISTICS_H
#define DRIVER_STATISTICS_H

#include <stdint.h>

typedef struct {
    uint32_t valid_frames, checksum_failures, timeout_events, missing_responses;
    uint32_t uart_errors, last_valid_age_us, flags, device_status;
} DriverStatistics;

_Static_assert(sizeof(DriverStatistics) == 32, "driver statistics wire size");

enum {
    DRIVER_PRESENT = 1,
    DRIVER_VALID = 2,
    DRIVER_RECEIVED = 4,
    DRIVER_RESPONSE_COUNT = 8,
    DRIVER_DEVICE_STATUS = 16,
    DRIVER_STATUS_RECEIVED = 32,
    DRIVER_ESTIMATED_LOSS = 64
};

static inline void driver_count(uint32_t *count) {
    if (*count != UINT32_MAX)
        ++*count;
}

static inline void driver_count_add(uint32_t *count, uint32_t amount) {
    *count = amount > UINT32_MAX - *count ? UINT32_MAX : *count + amount;
}

enum {
    ENCODER_CAL_REPORT_FAULT = 1u,
    ENCODER_CAL_REPORT_MOTOR_RESULT = 2u,
    ENCODER_CAL_REPORT_OUTPUT_RESULT = 4u,
    ENCODER_CAL_REPORT_COMPLETED = 8u,
    ENCODER_CAL_REPORT_FAILED = 16u
};

typedef struct {
    int16_t nsin_vpp, nsin_offset;
    int16_t ncos_vpp, ncos_offset;
    int16_t msin_vpp, msin_offset;
    int16_t mcos_vpp, mcos_offset;
    int16_t err;
    uint8_t valid;
    uint8_t reserved;
} EncoderCalibrationAxisResult;

typedef struct {
    uint32_t sequence;
    uint8_t target, stage, error, flags;
    uint8_t motor_fault_sts, output_fault_sts;
    uint16_t motor_fault_val, output_fault_val;
    uint32_t motor_counts_per_rev, output_counts_per_rev;
    EncoderCalibrationAxisResult motor, output;
} EncoderCalibrationReport;

#endif
