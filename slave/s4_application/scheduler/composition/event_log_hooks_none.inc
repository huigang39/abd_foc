static inline bool event_log_is_enabled(void) {
    return false;
}

static inline void event_log_set_enabled(bool enabled) {
    (void)enabled;
}

static inline void event_log_init(void) {
}

static inline void event_log_clear(void) {
}

static inline void event_log_record_isr(uint8_t kind,
                                        uint8_t level,
                                        uint8_t sub,
                                        uint32_t timestamp_us,
                                        uint32_t code,
                                        uint32_t detail) {
    (void)kind;
    (void)level;
    (void)sub;
    (void)timestamp_us;
    (void)code;
    (void)detail;
}

static inline void event_log_record_fg(uint8_t kind,
                                       uint8_t level,
                                       uint8_t sub,
                                       uint32_t timestamp_us,
                                       uint32_t code,
                                       uint32_t detail) {
    (void)kind;
    (void)level;
    (void)sub;
    (void)timestamp_us;
    (void)code;
    (void)detail;
}

static inline EventLogSummary event_log_summary(EventLogDomain domain) {
    (void)domain;
    return (EventLogSummary){0};
}

static inline unsigned event_log_read(EventLogDomain domain,
                                      unsigned start_offset,
                                      EventLogEntry *out,
                                      unsigned max_count,
                                      EventLogSummary *summary) {
    (void)domain;
    (void)start_offset;
    (void)out;
    (void)max_count;
    if (summary)
        *summary = (EventLogSummary){0};
    return 0u;
}
