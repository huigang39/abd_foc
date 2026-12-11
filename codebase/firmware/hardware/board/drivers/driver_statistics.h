#ifndef ABD_HARDWARE_BOARD_DRIVERS_DRIVER_STATISTICS_H
#define ABD_HARDWARE_BOARD_DRIVERS_DRIVER_STATISTICS_H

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

#endif
