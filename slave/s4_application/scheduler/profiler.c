#include "profiler.h"
#include "platform.h"
#include <string.h>

typedef struct {
    uint32_t calls;
    uint32_t latest_ticks;
    uint32_t min_ticks;
    uint32_t max_ticks;
    uint64_t total_ticks;
    uint32_t overruns;
    uint32_t budget_ticks;
    uint16_t budget_us;
    uint8_t domain;
} ProfilerSlot;

static ProfilerSlot profiler_slots[PROFILER_MODULE_COUNT];
static volatile uint32_t profiler_isr_ticks;
static volatile bool profiler_enabled = true;
static uint32_t profiler_hz;
static uint32_t profiler_gen;

static uint32_t us_to_ticks(uint32_t budget_us, uint32_t counter_hz) {
    if (!budget_us || !counter_hz)
        return 0u;
    const uint64_t ticks = ((uint64_t)budget_us * (uint64_t)counter_hz) / 1000000u;
    if (!ticks)
        return 1u;
    return ticks >= 0x80000000u ? 0x7fffffffu : (uint32_t)ticks;
}

static void configure_slot(unsigned index, uint8_t domain, uint32_t budget_us) {
    if (index >= PROFILER_MODULE_COUNT)
        return;
    const uint16_t clamped_us = budget_us > UINT16_MAX ? UINT16_MAX : (uint16_t)budget_us;
    profiler_slots[index].domain = domain;
    profiler_slots[index].budget_us = clamped_us;
    profiler_slots[index].budget_ticks = us_to_ticks(budget_us, profiler_hz);
}

static void clear_counters(void) {
    for (unsigned i = 0u; i < PROFILER_MODULE_COUNT; ++i) {
        profiler_slots[i].calls = 0u;
        profiler_slots[i].latest_ticks = 0u;
        profiler_slots[i].min_ticks = 0u;
        profiler_slots[i].max_ticks = 0u;
        profiler_slots[i].total_ticks = 0u;
        profiler_slots[i].overruns = 0u;
    }
}

bool profiler_is_enabled(void) {
    return profiler_enabled;
}

void profiler_set_enabled(bool enabled) {
    const uint32_t key = platform_irq_save();
    if (enabled && !profiler_enabled) {
        clear_counters();
        ++profiler_gen;
        if (!profiler_gen)
            profiler_gen = 1u;
    }
    profiler_enabled = enabled;
    platform_irq_restore(key);
}

void profiler_init(uint32_t counter_hz,
                   uint32_t isr_budget_us,
                   const uint32_t *task_periods_us,
                   unsigned task_count) {
    const uint32_t key = platform_irq_save();
    profiler_enabled = true;
    profiler_hz = counter_hz ? counter_hz : platform_counter_hz();
    profiler_isr_ticks = 0u;
    clear_counters();
    for (unsigned i = 0u; i <= (unsigned)PROFILER_ISR_TOTAL; ++i)
        configure_slot(i, (uint8_t)PROFILER_DOMAIN_ISR, isr_budget_us);
    const uint32_t comm_budget = (task_periods_us && task_count > 0u) ? task_periods_us[0] : 0u;
    for (unsigned i = 0u; i < 6u; ++i) {
        const uint32_t period = (task_periods_us && i < task_count) ? task_periods_us[i] : 0u;
        unsigned slot = (unsigned)PROFILER_TASK_COMMUNICATION;
        if (i == 0u)
            slot = (unsigned)PROFILER_TASK_COMMUNICATION;
        else if (i == 1u)
            slot = (unsigned)PROFILER_TASK_DIAGNOSTICS;
        else if (i == 2u)
            slot = (unsigned)PROFILER_TASK_CONTROL;
        else if (i == 3u)
            slot = (unsigned)PROFILER_TASK_CALIBRATION;
        else if (i == 4u)
            slot = (unsigned)PROFILER_TASK_TEMPERATURE;
        else
            slot = (unsigned)PROFILER_TASK_SOUND;
        configure_slot(slot, (uint8_t)PROFILER_DOMAIN_BACKGROUND, period);
    }
    configure_slot((unsigned)PROFILER_TASK_SDO, (uint8_t)PROFILER_DOMAIN_BACKGROUND, comm_budget);
    configure_slot(
        (unsigned)PROFILER_TASK_FEEDBACK, (uint8_t)PROFILER_DOMAIN_BACKGROUND, comm_budget);
    ++profiler_gen;
    if (!profiler_gen)
        profiler_gen = 1u;
    platform_irq_restore(key);
}

void profiler_reset(void) {
    const uint32_t key = platform_irq_save();
    clear_counters();
    ++profiler_gen;
    if (!profiler_gen)
        profiler_gen = 1u;
    platform_irq_restore(key);
}

uint32_t profiler_counter_hz(void) {
    return profiler_hz ? profiler_hz : platform_counter_hz();
}

uint32_t profiler_generation(void) {
    return profiler_gen;
}

PLATFORM_RAMFUNC static void record_sample(unsigned index, uint32_t elapsed_ticks) {
    if (index >= PROFILER_MODULE_COUNT || elapsed_ticks >= 0x80000000u)
        return;
    ProfilerSlot *slot = &profiler_slots[index];
    const uint32_t prev_calls = slot->calls;
    slot->latest_ticks = elapsed_ticks;
    if (!prev_calls || elapsed_ticks < slot->min_ticks)
        slot->min_ticks = elapsed_ticks;
    if (elapsed_ticks > slot->max_ticks)
        slot->max_ticks = elapsed_ticks;
    const uint64_t next_total = slot->total_ticks + elapsed_ticks;
    slot->total_ticks = next_total < elapsed_ticks ? UINT64_MAX : next_total;
    if (prev_calls != UINT32_MAX)
        slot->calls = prev_calls + 1u;
    const uint32_t budget = slot->budget_ticks;
    if (budget && elapsed_ticks > budget && slot->overruns != UINT32_MAX)
        ++slot->overruns;
}

PLATFORM_RAMFUNC uint32_t profiler_isr_begin(void) {
    return profiler_enabled ? platform_counter_read() : 0u;
}

PLATFORM_RAMFUNC void profiler_isr_end(ProfilerModule module, uint32_t started_ticks) {
    if (!profiler_enabled)
        return;
    record_sample((unsigned)module, platform_counter_read() - started_ticks);
}

PLATFORM_RAMFUNC void profiler_note_isr_ticks(uint32_t elapsed_ticks) {
    if (profiler_enabled && elapsed_ticks < 0x80000000u)
        profiler_isr_ticks += elapsed_ticks;
}

ProfilerSpan profiler_task_begin(void) {
    if (!profiler_enabled)
        return (ProfilerSpan){0};
    const uint32_t key = platform_irq_save();
    const ProfilerSpan span = {.started_ticks = platform_counter_read(),
                               .isr_ticks = profiler_isr_ticks};
    platform_irq_restore(key);
    return span;
}

void profiler_task_end(ProfilerModule module, ProfilerSpan span) {
    if (!profiler_enabled)
        return;
    const uint32_t key = platform_irq_save();
    const uint32_t now_ticks = platform_counter_read();
    const uint32_t isr_now = profiler_isr_ticks;
    platform_irq_restore(key);
    const uint32_t wall = now_ticks - span.started_ticks;
    const uint32_t isr_delta = isr_now - span.isr_ticks;
    if (wall >= 0x80000000u)
        return;
    const uint32_t net = (isr_delta < 0x80000000u && wall > isr_delta) ? (wall - isr_delta) : 0u;
    record_sample((unsigned)module, net);
}

bool profiler_read(unsigned index, ProfilerRecord *out) {
    if (index >= PROFILER_MODULE_COUNT || !out)
        return false;
    const uint32_t key = platform_irq_save();
    const ProfilerSlot *slot = &profiler_slots[index];
    *out = (ProfilerRecord){.calls = slot->calls,
                            .latest_ticks = slot->latest_ticks,
                            .min_ticks = slot->min_ticks,
                            .max_ticks = slot->max_ticks,
                            .total_ticks = slot->total_ticks,
                            .overruns = slot->overruns,
                            .budget_us = slot->budget_us,
                            .module_id = (uint8_t)index,
                            .domain = slot->domain};
    platform_irq_restore(key);
    return true;
}
