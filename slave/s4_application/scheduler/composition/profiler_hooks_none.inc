static inline bool profiler_is_enabled(void) {
    return false;
}

static inline void profiler_set_enabled(bool enabled) {
    (void)enabled;
}

static inline void profiler_init(uint32_t counter_hz,
                                 uint32_t isr_budget_us,
                                 const uint32_t *task_periods_us,
                                 unsigned task_count) {
    (void)counter_hz;
    (void)isr_budget_us;
    (void)task_periods_us;
    (void)task_count;
}

static inline void profiler_reset(void) {
}

static inline uint32_t profiler_counter_hz(void) {
    return 0u;
}

static inline uint32_t profiler_generation(void) {
    return 0u;
}

static inline uint32_t profiler_isr_begin(void) {
    return 0u;
}

static inline void profiler_isr_end(ProfilerModule module, uint32_t started_ticks) {
    (void)module;
    (void)started_ticks;
}

static inline void profiler_note_isr_ticks(uint32_t elapsed_ticks) {
    (void)elapsed_ticks;
}

static inline ProfilerSpan profiler_task_begin(void) {
    return (ProfilerSpan){0};
}

static inline void profiler_task_end(ProfilerModule module, ProfilerSpan span) {
    (void)module;
    (void)span;
}

static inline bool profiler_read(unsigned index, ProfilerRecord *out) {
    (void)index;
    (void)out;
    return false;
}
