#include "scheduler.h"
#include <stddef.h>
#include <string.h>

bool scheduler_init(TaskScheduler *scheduler,
                    const uint32_t periods[TASK_COUNT],
                    const uint8_t priorities[TASK_COUNT],
                    uint32_t now) {
    if (!scheduler || !periods || !priorities)
        return false;
    memset(scheduler, 0, sizeof(*scheduler));
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        if (!periods[i] || periods[i] >= 0x80000000u || !priorities[i] || priorities[i] > 15u)
            return false;
        scheduler->tasks[i] =
            (TaskClock){.period_us = periods[i], .released_us = now, .executed_us = now};
        unsigned place = i;
        while (place && priorities[scheduler->order[place - 1u]] > priorities[i]) {
            scheduler->order[place] = scheduler->order[place - 1u];
            --place;
        }
        scheduler->order[place] = (uint8_t)i;
    }
    return true;
}

uint32_t scheduler_poll(TaskScheduler *scheduler, uint32_t now) {
    if (!scheduler)
        return 0;
    uint32_t ready = 0;
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        TaskClock *clock = &scheduler->tasks[i];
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
