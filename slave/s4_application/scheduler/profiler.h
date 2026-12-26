#ifndef PROFILER_H
#define PROFILER_H

#include <stdbool.h>
#include <stdint.h>

enum {
    PROFILER_MODULE_COUNT = 16u
};

typedef enum {
    PROFILER_DOMAIN_ISR = 0u,
    PROFILER_DOMAIN_BACKGROUND = 1u
} ProfilerDomain;

typedef enum {
    PROFILER_ISR_SAMPLE = 0u,
    PROFILER_ISR_FEEDBACK = 1u,
    PROFILER_ISR_OBSERVER = 2u,
    PROFILER_ISR_FRICTION = 3u,
    PROFILER_ISR_CURRENT = 4u,
    PROFILER_ISR_MODULATION = 5u,
    PROFILER_ISR_APPLY = 6u,
    PROFILER_ISR_TOTAL = 7u,
    PROFILER_TASK_DIAGNOSTICS = 8u,
    PROFILER_TASK_CONTROL = 9u,
    PROFILER_TASK_COMMUNICATION = 10u,
    PROFILER_TASK_CALIBRATION = 11u,
    PROFILER_TASK_TEMPERATURE = 12u,
    PROFILER_TASK_SOUND = 13u,
    PROFILER_TASK_SDO = 14u,
    PROFILER_TASK_FEEDBACK = 15u
} ProfilerModule;

typedef struct {
    uint32_t calls;
    uint32_t latest_ticks;
    uint32_t min_ticks;
    uint32_t max_ticks;
    uint64_t total_ticks;
    uint32_t overruns;
    uint16_t budget_us;
    uint8_t module_id;
    uint8_t domain;
} ProfilerRecord;

typedef struct {
    uint32_t started_ticks;
    uint32_t isr_ticks;
} ProfilerSpan;

#include "composition/profiler_hooks.inc"

#endif
