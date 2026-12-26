#ifndef EVENT_LOG_H
#define EVENT_LOG_H

#include <stdbool.h>
#include <stdint.h>

enum {
    EVENT_LOG_CAPACITY = 64u
};

typedef enum {
    EVENT_DOMAIN_ISR = 0u,
    EVENT_DOMAIN_FOREGROUND = 1u
} EventLogDomain;

typedef enum {
    EVENT_LEVEL_INFO = 0u,
    EVENT_LEVEL_WARN = 1u,
    EVENT_LEVEL_ERROR = 2u
} EventLogLevel;

typedef enum {
    EVENT_KIND_BOOT = 1u,
    EVENT_KIND_RESET = 2u,
    EVENT_KIND_FAULT_SET = 3u,
    EVENT_KIND_FAULT_CLEAR = 4u,
    EVENT_KIND_WARNING_SET = 5u,
    EVENT_KIND_WARNING_CLEAR = 6u,
    EVENT_KIND_ENABLE_CHANGE = 7u,
    EVENT_KIND_COMM_SOURCE = 8u,
    EVENT_KIND_STORAGE_RESULT = 9u,
    EVENT_KIND_TIMING_OVERRUN = 10u,
    EVENT_KIND_ISR_FAULT = 11u
} EventLogKind;

typedef enum {
    EVENT_COMM_NONE = 0u,
    EVENT_COMM_JLINK = 1u,
    EVENT_COMM_ETHERCAT = 2u,
    EVENT_COMM_CANFD = 3u,
    EVENT_COMM_SHARED_MEMORY = 4u
} EventCommSource;

typedef enum {
    EVENT_STORE_SDO = 1u,
    EVENT_STORE_CALIBRATION = 2u,
    EVENT_STORE_FAULT_LOG = 3u
} EventStoreKind;

typedef struct {
    uint32_t sequence;
    uint32_t timestamp_us;
    uint32_t meta;
    uint32_t code;
    uint32_t detail;
} EventLogEntry;

typedef struct {
    uint32_t count;
    uint32_t dropped;
    uint32_t latest_sequence;
} EventLogSummary;

#include "composition/event_log_hooks.inc"

#endif
