#include "event_log.h"
#include "platform.h"

typedef struct {
    EventLogEntry entries[EVENT_LOG_CAPACITY];
    uint32_t write_index;
    uint32_t count;
    uint32_t dropped;
    uint32_t sequence;
} EventLogRing;

static volatile EventLogRing isr_ring;
static EventLogRing fg_ring;
static volatile bool event_log_enabled = true;

static uint32_t pack_meta(uint8_t kind, uint8_t domain, uint8_t level, uint8_t sub) {
    return (uint32_t)kind | ((uint32_t)domain << 8) | ((uint32_t)level << 16) |
           ((uint32_t)sub << 24);
}

static void ring_clear_volatile(volatile EventLogRing *ring) {
    ring->write_index = 0u;
    ring->count = 0u;
    ring->dropped = 0u;
    ring->sequence = 0u;
}

static void ring_clear(EventLogRing *ring) {
    ring->write_index = 0u;
    ring->count = 0u;
    ring->dropped = 0u;
    ring->sequence = 0u;
}

bool event_log_is_enabled(void) {
    return event_log_enabled;
}

void event_log_set_enabled(bool enabled) {
    const uint32_t key = platform_irq_save();
    event_log_enabled = enabled;
    platform_irq_restore(key);
}

void event_log_init(void) {
    const uint32_t key = platform_irq_save();
    event_log_enabled = true;
    ring_clear_volatile(&isr_ring);
    ring_clear(&fg_ring);
    platform_irq_restore(key);
}

void event_log_clear(void) {
    const uint32_t key = platform_irq_save();
    ring_clear_volatile(&isr_ring);
    ring_clear(&fg_ring);
    platform_irq_restore(key);
}

PLATFORM_RAMFUNC void event_log_record_isr(uint8_t kind,
                                           uint8_t level,
                                           uint8_t sub,
                                           uint32_t timestamp_us,
                                           uint32_t code,
                                           uint32_t detail) {
    if (!event_log_enabled)
        return;
    uint32_t seq = isr_ring.sequence + 1u;
    if (!seq)
        seq = 1u;
    isr_ring.sequence = seq;
    const uint32_t slot = isr_ring.write_index;
    isr_ring.entries[slot].sequence = seq;
    isr_ring.entries[slot].timestamp_us = timestamp_us;
    isr_ring.entries[slot].meta = pack_meta(kind, (uint8_t)EVENT_DOMAIN_ISR, level, sub);
    isr_ring.entries[slot].code = code;
    isr_ring.entries[slot].detail = detail;
    isr_ring.write_index = (slot + 1u) % EVENT_LOG_CAPACITY;
    if (isr_ring.count < EVENT_LOG_CAPACITY) {
        isr_ring.count = isr_ring.count + 1u;
    } else if (isr_ring.dropped != UINT32_MAX) {
        isr_ring.dropped = isr_ring.dropped + 1u;
    }
}

void event_log_record_fg(uint8_t kind,
                         uint8_t level,
                         uint8_t sub,
                         uint32_t timestamp_us,
                         uint32_t code,
                         uint32_t detail) {
    if (!event_log_enabled)
        return;
    uint32_t seq = fg_ring.sequence + 1u;
    if (!seq)
        seq = 1u;
    fg_ring.sequence = seq;
    const uint32_t slot = fg_ring.write_index;
    fg_ring.entries[slot] =
        (EventLogEntry){.sequence = seq,
                        .timestamp_us = timestamp_us,
                        .meta = pack_meta(kind, (uint8_t)EVENT_DOMAIN_FOREGROUND, level, sub),
                        .code = code,
                        .detail = detail};
    fg_ring.write_index = (slot + 1u) % EVENT_LOG_CAPACITY;
    if (fg_ring.count < EVENT_LOG_CAPACITY) {
        ++fg_ring.count;
    } else if (fg_ring.dropped != UINT32_MAX) {
        ++fg_ring.dropped;
    }
}

EventLogSummary event_log_summary(EventLogDomain domain) {
    if (domain == EVENT_DOMAIN_ISR) {
        const uint32_t key = platform_irq_save();
        const EventLogSummary summary = {.count = isr_ring.count,
                                         .dropped = isr_ring.dropped,
                                         .latest_sequence = isr_ring.sequence};
        platform_irq_restore(key);
        return summary;
    }
    return (EventLogSummary){
        .count = fg_ring.count, .dropped = fg_ring.dropped, .latest_sequence = fg_ring.sequence};
}

unsigned event_log_read(EventLogDomain domain,
                        unsigned start_offset,
                        EventLogEntry *out,
                        unsigned max_count,
                        EventLogSummary *summary) {
    if (domain == EVENT_DOMAIN_ISR) {
        const uint32_t key = platform_irq_save();
        const uint32_t count = isr_ring.count;
        const uint32_t write_index = isr_ring.write_index;
        if (summary) {
            *summary = (EventLogSummary){
                .count = count, .dropped = isr_ring.dropped, .latest_sequence = isr_ring.sequence};
        }
        unsigned copied = 0u;
        if (out && max_count && start_offset < count) {
            const uint32_t oldest = (write_index + EVENT_LOG_CAPACITY - count) % EVENT_LOG_CAPACITY;
            unsigned remaining = (unsigned)(count - start_offset);
            if (remaining > max_count)
                remaining = max_count;
            for (unsigned i = 0u; i < remaining; ++i) {
                const uint32_t idx = (oldest + start_offset + i) % EVENT_LOG_CAPACITY;
                out[i].sequence = isr_ring.entries[idx].sequence;
                out[i].timestamp_us = isr_ring.entries[idx].timestamp_us;
                out[i].meta = isr_ring.entries[idx].meta;
                out[i].code = isr_ring.entries[idx].code;
                out[i].detail = isr_ring.entries[idx].detail;
            }
            copied = remaining;
        }
        platform_irq_restore(key);
        return copied;
    }
    const uint32_t count = fg_ring.count;
    if (summary) {
        *summary = (EventLogSummary){
            .count = count, .dropped = fg_ring.dropped, .latest_sequence = fg_ring.sequence};
    }
    if (!out || !max_count || start_offset >= count)
        return 0u;
    const uint32_t oldest = (fg_ring.write_index + EVENT_LOG_CAPACITY - count) % EVENT_LOG_CAPACITY;
    unsigned remaining = (unsigned)(count - start_offset);
    if (remaining > max_count)
        remaining = max_count;
    for (unsigned i = 0u; i < remaining; ++i) {
        const uint32_t idx = (oldest + start_offset + i) % EVENT_LOG_CAPACITY;
        out[i] = fg_ring.entries[idx];
    }
    return remaining;
}
