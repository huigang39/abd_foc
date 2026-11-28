#ifndef SCHEDULER_H
#define SCHEDULER_H
#include <stdbool.h>
#include <stdint.h>

typedef enum {
    TASK_COMMUNICATION,
    TASK_DIAGNOSTICS,
    TASK_CALIBRATION,
    TASK_CONTROL,
    TASK_COUNT
} TaskId;
typedef struct {
    uint32_t period_us, released_us, executed_us, elapsed_us, runs, skipped;
} TaskClock;
typedef struct {
    TaskClock tasks[TASK_COUNT];
} TaskScheduler;

bool scheduler_init(TaskScheduler *scheduler, const uint32_t periods[TASK_COUNT], uint32_t now_us);
uint32_t scheduler_poll(TaskScheduler *scheduler, uint32_t now_us);
#endif
