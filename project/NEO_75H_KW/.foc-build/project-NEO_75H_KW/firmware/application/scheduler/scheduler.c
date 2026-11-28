#include "scheduler.h"
#include <stddef.h>
#include <string.h>

bool scheduler_init(TaskScheduler *s, const uint32_t periods[TASK_COUNT], uint32_t now) {
    if (!s || !periods)
        return false;
    memset(s, 0, sizeof(*s));
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        if (!periods[i] || periods[i] >= 0x80000000u)
            return false;
        s->tasks[i] = (TaskClock){.period_us = periods[i], .released_us = now, .executed_us = now};
    }
    return true;
}
uint32_t scheduler_poll(TaskScheduler *s, uint32_t now) {
    if (!s)
        return 0;
    uint32_t ready = 0;
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        TaskClock *clock = &s->tasks[i];
        const uint32_t age = now - clock->released_us;
        if (!clock->period_us || age < clock->period_us)
            continue;
        const uint32_t releases = age / clock->period_us;
        clock->released_us += releases * clock->period_us;
        clock->elapsed_us = now - clock->executed_us;
        clock->executed_us = now;
        clock->skipped += releases - 1u;
        ++clock->runs;
        ready |= 1u << i;
    }
    return ready;
}
