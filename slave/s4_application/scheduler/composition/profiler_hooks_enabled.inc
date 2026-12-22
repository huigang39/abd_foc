bool profiler_is_enabled(void);
void profiler_set_enabled(bool enabled);
void profiler_init(uint32_t counter_hz,
                   uint32_t isr_budget_us,
                   const uint32_t *task_periods_us,
                   unsigned task_count);
void profiler_reset(void);
uint32_t profiler_counter_hz(void);
uint32_t profiler_generation(void);
uint32_t profiler_isr_begin(void);
void profiler_isr_end(ProfilerModule module, uint32_t started_ticks);
void profiler_note_isr_ticks(uint32_t elapsed_ticks);
ProfilerSpan profiler_task_begin(void);
void profiler_task_end(ProfilerModule module, ProfilerSpan span);
bool profiler_read(unsigned index, ProfilerRecord *out);
