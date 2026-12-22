#include "byte_order.h"
#include "sdo_internal.h"
#include "fault_flags.h"
#include "event_log.h"

enum {
    LOG_TAG = SDO_LOG_STORE_TAG,
    LOG_ARMED = 1,
    LOG_BOOT = 1,
    LOG_PREPARE = 2,
    LOG_ENABLE = 3,
    LOG_DISABLE = 4,
    LOG_FAULT = 5,
    LOG_CHECKPOINT = 6,
    LOG_RESTART = 7,
    LOG_OVERFLOW = 8
};

static uint32_t increment(uint32_t value) {
    return value < UINT32_MAX ? value + 1u : value;
}

static uint64_t elapsed_add(uint64_t value, uint32_t elapsed) {
    return UINT64_MAX - value < elapsed ? UINT64_MAX : value + elapsed;
}

static bool writable(const SdoService *sdo) {
    const SdoStore *store = &sdo->fault_store;
    return store->available && !store->readonly && !store->failed;
}

static uint64_t saved(const SdoStore *store, uint32_t id, unsigned bytes) {
    const uint8_t *record = sdo_record(store->data, store->length, id, 0);
    if (!record || byte_order_read_u32_le(record + 12) != bytes ||
        byte_order_read_u32_le(record + 8) != (bytes == 8 ? 4u : 3u))
        return 0;
    return bytes == 8 ? byte_order_read_u64_le(record + 24) : byte_order_read_u32_le(record + 24);
}

static bool enqueue(SdoService *sdo,
                    uint32_t kind,
                    const uint32_t added[FAULT_WORD_COUNT],
                    const uint32_t cleared[FAULT_WORD_COUNT],
                    const uint32_t warnings_added[FAULT_WORD_COUNT],
                    const uint32_t warnings_cleared[FAULT_WORD_COUNT]) {
    if (!sdo->fault_store.available)
        return false;
    if (sdo->backup_log_count == SDO_LOG_QUEUE) {
        sdo->backup_log_dropped = increment(sdo->backup_log_dropped);
        sdo->backup_log_overflow = true;
        return false;
    }
    const unsigned index = (sdo->backup_log_head + sdo->backup_log_count) % SDO_LOG_QUEUE;
    SdoLogEntry entry = {
        .uptime_us = sdo->backup_uptime_us,
        .powered_us = sdo->backup_powered_us,
        .enabled_us = sdo->backup_enabled_us,
        .boot = sdo->boot,
        .error_code = sdo->backup_error_code,
        .unexpected = sdo->backup_unexpected,
        .gaps = sdo->backup_time_gaps,
        .dropped = sdo->backup_log_dropped,
        .kind = kind,
        .torque_reason = sdo->backup_torque_reason,
    };
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
        entry.faults[i] = sdo->backup_faults[i];
        entry.warnings[i] = sdo->backup_warnings[i];
        entry.faults_added[i] = added ? added[i] : 0u;
        entry.faults_cleared[i] = cleared ? cleared[i] : 0u;
        entry.warnings_added[i] = warnings_added ? warnings_added[i] : 0u;
        entry.warnings_cleared[i] = warnings_cleared ? warnings_cleared[i] : 0u;
    }
    sdo->backup_log_queue[index] = entry;
    ++sdo->backup_log_count;
    return true;
}

void sdo_log_init(SdoService *sdo) {
    SdoStore *store = &sdo->fault_store;
    if (store->tag != UINT32_MAX && store->tag != LOG_TAG)
        store->readonly = true;
    sdo->backup_powered_us = saved(store, 0xF103u, 8);
    sdo->backup_enabled_us = saved(store, 0xF104u, 8);
    sdo->backup_unexpected = (uint32_t)saved(store, 0xF105u, 4);
    sdo->backup_time_gaps = (uint32_t)saved(store, 0xF106u, 4);
    sdo->backup_log_dropped = (uint32_t)saved(store, 0xF108u, 4);
    if (store->length || store->written_bytes)
        sdo->backup_time_gaps = increment(sdo->backup_time_gaps);
    if (sdo->backup_enabled_us > sdo->backup_powered_us) {
        sdo->backup_enabled_us = sdo->backup_powered_us;
        sdo->backup_time_gaps = increment(sdo->backup_time_gaps);
    }
    const bool interrupted = store->tag == LOG_TAG && (store->flags & LOG_ARMED);
    if (interrupted)
        sdo->backup_unexpected = increment(sdo->backup_unexpected);
    (void)enqueue(sdo, interrupted ? LOG_RESTART : LOG_BOOT, NULL, NULL, NULL, NULL);
}

void sdo_log_capture(SdoService *sdo, const DriveState *drive, uint32_t now) {
    const uint32_t elapsed = now - sdo->backup_uptime_sample_us;
    sdo->backup_uptime_sample_us = now;
    sdo->backup_uptime_us = elapsed_add(sdo->backup_uptime_us, elapsed);
    sdo->backup_powered_us = elapsed_add(sdo->backup_powered_us, elapsed);
    if (sdo->backup_log_enabled)
        sdo->backup_enabled_us = elapsed_add(sdo->backup_enabled_us, elapsed);
    const bool enabled = drive->sample.output.gate_enabled;
    const uint32_t internal_faults = drive->previous_output.faults;
    const uint32_t internal_warnings = drive->previous_output.warnings;
    uint32_t faults[FAULT_WORD_COUNT];
    uint32_t warnings[FAULT_WORD_COUNT];
    fault_words_encode(drive->previous_output.fault_words, drive->config.fault_word_bits, faults);
    fault_words_encode(
        drive->previous_output.warning_words, drive->config.fault_word_bits, warnings);
    uint32_t old_faults[FAULT_WORD_COUNT];
    uint32_t old_warnings[FAULT_WORD_COUNT];
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
        old_faults[i] = sdo->backup_faults[i];
        old_warnings[i] = sdo->backup_warnings[i];
        sdo->backup_faults[i] = faults[i];
        sdo->backup_warnings[i] = warnings[i];
    }
    const uint16_t old_error = sdo->backup_error_code;
    sdo->backup_error_code = drive->previous_output.error_code;
    sdo->backup_torque_reason =
        (internal_faults | internal_warnings) & (FAULT_NUMERIC | FAULT_TIMING)
            ? drive->torque.fault_reason
            : 0u;
    if (enabled != sdo->backup_log_enabled) {
        sdo->backup_log_enabled = enabled;
        (void)enqueue(sdo, enabled ? LOG_ENABLE : LOG_DISABLE, NULL, NULL, NULL, NULL);
    }
    if (!fault_words_equal(faults, old_faults) || !fault_words_equal(warnings, old_warnings) ||
        sdo->backup_error_code != old_error) {
        uint32_t faults_added[FAULT_WORD_COUNT];
        uint32_t faults_cleared[FAULT_WORD_COUNT];
        uint32_t warnings_added[FAULT_WORD_COUNT];
        uint32_t warnings_cleared[FAULT_WORD_COUNT];
        for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
            faults_added[i] = faults[i] & ~old_faults[i];
            faults_cleared[i] = old_faults[i] & ~faults[i];
            warnings_added[i] = warnings[i] & ~old_warnings[i];
            warnings_cleared[i] = old_warnings[i] & ~warnings[i];
        }
        (void)enqueue(
            sdo, LOG_FAULT, faults_added, faults_cleared, warnings_added, warnings_cleared);
    }
    if (!enabled && !sdo->backup_log_requested && !sdo->backup_log_count &&
        !sdo->backup_log_writing && sdo->backup_uptime_us - sdo->backup_log_saved_us >= 900000000u)
        (void)enqueue(sdo, LOG_CHECKPOINT, NULL, NULL, NULL, NULL);
}

bool sdo_prepare_power(SdoService *sdo, bool requested, bool idle) {
    sdo->backup_log_requested = requested;
    if (!writable(sdo)) {
        sdo->backup_log_preparing = false;
        if (sdo->fault_store.available)
            sdo->backup_error = 2;
        return true;
    }
    if (!requested) {
        sdo->backup_log_preparing = false;
        if (idle && sdo->backup_log_armed && !sdo->backup_log_count && !sdo->backup_log_writing)
            (void)enqueue(sdo, LOG_DISABLE, NULL, NULL, NULL, NULL);
        return true;
    }
    if (sdo->backup_log_armed && !sdo->fault_store.phase) {
        sdo->backup_log_preparing = false;
        return true;
    }
    sdo->backup_log_preparing = true;
    if (idle && !sdo_control_saving(sdo) && !sdo->backup_log_count && !sdo->backup_log_writing)
        (void)enqueue(sdo, LOG_PREPARE, NULL, NULL, NULL, NULL);
    return false;
}

void sdo_guard_power(SdoService *sdo, DriveCommand *command, bool idle, bool feedback_ready) {
    if (command->valid) {
        if (command->calibration_hold)
            sdo->review_hold = true;
        sdo->review_commit_pending |= command->calibration_commit;
        sdo->review_discard_pending |= command->calibration_discard;
    } else {
        sdo->review_hold = false;
    }
    if (!command->valid || command->cancel_zero || command->enable || command->calibrate)
        sdo->backup_zero_pending = false;
    else
        sdo->backup_zero_pending |= command->zero_torque;
    command->zero_torque = sdo->backup_zero_pending;
    const bool requested =
        command->valid && (command->enable || command->calibrate || command->zero_torque);
    if (!sdo_prepare_power(sdo, requested, idle) || !feedback_ready) {
        command->enable = false;
        command->calibrate = false;
        command->zero_torque = false;
    } else {
        sdo->backup_zero_pending = false;
    }
}

static bool append32_instance(
    SdoService *sdo, uint32_t *length, uint32_t id, uint32_t instance, uint32_t value) {
    uint8_t bytes[4];
    byte_order_write_u32_le(bytes, value);
    return sdo_record_set(sdo->buffer, length, id, instance, 3, bytes, 4, 1);
}

static bool append32(SdoService *sdo, uint32_t *length, uint32_t id, uint32_t value) {
    return append32_instance(sdo, length, id, 0, value);
}

static bool append64(SdoService *sdo, uint32_t *length, uint32_t id, uint64_t value) {
    uint8_t bytes[8];
    byte_order_write_u64_le(bytes, value);
    return sdo_record_set(sdo->buffer, length, id, 0, 4, bytes, 8, 1);
}

static void completed(SdoService *sdo) {
    sdo->backup_log_writing = false;
    sdo->backup_log_armed = (sdo->fault_store.flags & LOG_ARMED) != 0;
    if (!sdo->backup_log_count)
        return;
    sdo->backup_log_saved_us = sdo->backup_log_queue[sdo->backup_log_head].uptime_us;
    sdo->backup_log_head = (sdo->backup_log_head + 1u) % SDO_LOG_QUEUE;
    --sdo->backup_log_count;
    if (sdo->backup_log_overflow) {
        sdo->backup_log_overflow = false;
        (void)enqueue(sdo, LOG_OVERFLOW, NULL, NULL, NULL, NULL);
    }
}

void sdo_log_poll(SdoService *sdo) {
    if (!sdo->backup_log_writing)
        return;
    const int result = sdo_store_poll(&sdo->fault_store);
    if (!result)
        return;
    sdo->backup_error = result < 0 ? 2u : 0u;
    event_log_record_fg((uint8_t)EVENT_KIND_STORAGE_RESULT,
                        result > 0 ? (uint8_t)EVENT_LEVEL_INFO : (uint8_t)EVENT_LEVEL_ERROR,
                        (uint8_t)EVENT_STORE_FAULT_LOG,
                        sdo->diagnostics[1],
                        (uint32_t)(result > 0 ? 1u : 0u) | ((uint32_t)EVENT_STORE_FAULT_LOG << 8),
                        sdo->fault_store.written_bytes);
    if (result > 0) {
        completed(sdo);
    } else {
        sdo->backup_log_writing = false;
        sdo->backup_log_preparing = false;
        sdo->backup_time_gaps = increment(sdo->backup_time_gaps);
    }
}

void sdo_log_service(SdoService *sdo, bool disabled) {
    if (!disabled || !sdo->backup_log_count || sdo->backup_log_writing || sdo_control_saving(sdo))
        return;
    if (!writable(sdo)) {
        sdo->backup_error = 2;
        return;
    }
    const SdoLogEntry *entry = &sdo->backup_log_queue[sdo->backup_log_head];
    uint32_t length = 0;
    bool valid = append32(sdo, &length, 0xF101u, entry->boot) &&
                 append64(sdo, &length, 0xF102u, entry->uptime_us) &&
                 append64(sdo, &length, 0xF103u, entry->powered_us) &&
                 append64(sdo, &length, 0xF104u, entry->enabled_us) &&
                 append32(sdo, &length, 0xF105u, entry->unexpected) &&
                 append32(sdo, &length, 0xF106u, entry->gaps) &&
                 append32(sdo, &length, 0xF107u, entry->kind) &&
                 append32(sdo, &length, 0xF108u, entry->dropped) &&
                 append32_instance(sdo, &length, 0xF109u, 0, entry->faults[0]) &&
                 append32_instance(sdo, &length, 0xF10Au, 0, entry->warnings[0]);
    for (unsigned w = 1u; w < FAULT_WORD_COUNT; ++w) {
        if (entry->faults[w])
            valid = append32_instance(sdo, &length, 0xF109u, w, entry->faults[w]) && valid;
        if (entry->warnings[w])
            valid = append32_instance(sdo, &length, 0xF10Au, w, entry->warnings[w]) && valid;
    }
    const uint32_t *changed[4] = {
        entry->faults_added, entry->faults_cleared, entry->warnings_added, entry->warnings_cleared};
    for (unsigned i = 0; i < 4; ++i)
        for (unsigned w = 0u; w < FAULT_WORD_COUNT; ++w)
            if (changed[i][w])
                valid = append32_instance(sdo, &length, 0xF10Bu + i, w, changed[i][w]) && valid;
    if (entry->error_code)
        valid = append32(sdo, &length, 0xF10Fu, entry->error_code) && valid;
    if (entry->torque_reason)
        valid = append32(sdo, &length, 0xF110u, entry->torque_reason) && valid;
    const bool armed =
        sdo->backup_log_requested && (sdo->backup_log_armed || entry->kind == LOG_PREPARE);
    if (!valid || !sdo_store_begin_tagged(
                      &sdo->fault_store, sdo->buffer, length, LOG_TAG, 0, armed ? LOG_ARMED : 0)) {
        sdo->backup_error = 2;
        sdo->backup_log_preparing = false;
        sdo->fault_store.failed = true;
        sdo->backup_time_gaps = increment(sdo->backup_time_gaps);
        return;
    }
    sdo->backup_log_writing = true;
    if (!sdo->fault_store.phase)
        completed(sdo);
}
