bool event_log_is_enabled(void);
void event_log_set_enabled(bool enabled);
void event_log_init(void);
void event_log_clear(void);
void event_log_record_isr(uint8_t kind,
                          uint8_t level,
                          uint8_t sub,
                          uint32_t timestamp_us,
                          uint32_t code,
                          uint32_t detail);
void event_log_record_fg(uint8_t kind,
                         uint8_t level,
                         uint8_t sub,
                         uint32_t timestamp_us,
                         uint32_t code,
                         uint32_t detail);
EventLogSummary event_log_summary(EventLogDomain domain);
unsigned event_log_read(EventLogDomain domain,
                        unsigned start_offset,
                        EventLogEntry *out,
                        unsigned max_count,
                        EventLogSummary *summary);
