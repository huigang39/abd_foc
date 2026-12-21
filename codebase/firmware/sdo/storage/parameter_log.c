#include "byte_order.h"
#include "parameter_internal.h"
#include "fault_flags.h"

enum {
    LOG_TAG = 0x32474f4c,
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

static bool writable(const Parameters *parameters) {
    const ParameterStore *store = &parameters->fault_store;
    return store->available && !store->readonly && !store->failed;
}

static uint64_t saved(const ParameterStore *store, uint32_t id, unsigned bytes) {
    const uint8_t *record = parameter_record(store->data, store->length, id, 0);
    if (!record || byte_order_read_u32_le(record + 12) != bytes ||
        byte_order_read_u32_le(record + 8) != (bytes == 8 ? 4u : 3u))
        return 0;
    return bytes == 8 ? byte_order_read_u64_le(record + 24) : byte_order_read_u32_le(record + 24);
}

static bool enqueue(Parameters *parameters,
                    uint32_t kind,
                    const uint32_t added[FAULT_WORD_COUNT],
                    const uint32_t cleared[FAULT_WORD_COUNT],
                    const uint32_t warnings_added[FAULT_WORD_COUNT],
                    const uint32_t warnings_cleared[FAULT_WORD_COUNT]) {
    if (!parameters->fault_store.available)
        return false;
    if (parameters->backup_log_count == PARAMETER_LOG_QUEUE) {
        parameters->backup_log_dropped = increment(parameters->backup_log_dropped);
        parameters->backup_log_overflow = true;
        return false;
    }
    const unsigned index =
        (parameters->backup_log_head + parameters->backup_log_count) % PARAMETER_LOG_QUEUE;
    ParameterLogEntry entry = {
        .uptime_us = parameters->backup_uptime_us,
        .powered_us = parameters->backup_powered_us,
        .enabled_us = parameters->backup_enabled_us,
        .boot = parameters->boot,
        .error_code = parameters->backup_error_code,
        .unexpected = parameters->backup_unexpected,
        .gaps = parameters->backup_time_gaps,
        .dropped = parameters->backup_log_dropped,
        .kind = kind,
        .torque_reason = parameters->backup_torque_reason,
    };
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
        entry.faults[i] = parameters->backup_faults[i];
        entry.warnings[i] = parameters->backup_warnings[i];
        entry.faults_added[i] = added ? added[i] : 0u;
        entry.faults_cleared[i] = cleared ? cleared[i] : 0u;
        entry.warnings_added[i] = warnings_added ? warnings_added[i] : 0u;
        entry.warnings_cleared[i] = warnings_cleared ? warnings_cleared[i] : 0u;
    }
    parameters->backup_log_queue[index] = entry;
    ++parameters->backup_log_count;
    return true;
}

void parameter_log_init(Parameters *parameters) {
    ParameterStore *store = &parameters->fault_store;
    if (store->tag != UINT32_MAX && store->tag != LOG_TAG)
        store->readonly = true;
    parameters->backup_powered_us = saved(store, 0xa016, 8);
    parameters->backup_enabled_us = saved(store, 0xa017, 8);
    parameters->backup_unexpected = (uint32_t)saved(store, 0xa018, 4);
    parameters->backup_time_gaps = (uint32_t)saved(store, 0xa019, 4);
    parameters->backup_log_dropped = (uint32_t)saved(store, 0xa026, 4);
    if (store->length || store->written_bytes)
        parameters->backup_time_gaps = increment(parameters->backup_time_gaps);
    if (parameters->backup_enabled_us > parameters->backup_powered_us) {
        parameters->backup_enabled_us = parameters->backup_powered_us;
        parameters->backup_time_gaps = increment(parameters->backup_time_gaps);
    }
    const bool interrupted = store->tag == LOG_TAG && (store->flags & LOG_ARMED);
    if (interrupted)
        parameters->backup_unexpected = increment(parameters->backup_unexpected);
    (void)enqueue(parameters, interrupted ? LOG_RESTART : LOG_BOOT, NULL, NULL, NULL, NULL);
}

void parameter_log_capture(Parameters *parameters, const DriveState *drive, uint32_t now) {
    const uint32_t elapsed = now - parameters->backup_uptime_sample_us;
    parameters->backup_uptime_sample_us = now;
    parameters->backup_uptime_us = elapsed_add(parameters->backup_uptime_us, elapsed);
    parameters->backup_powered_us = elapsed_add(parameters->backup_powered_us, elapsed);
    if (parameters->backup_log_enabled)
        parameters->backup_enabled_us = elapsed_add(parameters->backup_enabled_us, elapsed);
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
        old_faults[i] = parameters->backup_faults[i];
        old_warnings[i] = parameters->backup_warnings[i];
        parameters->backup_faults[i] = faults[i];
        parameters->backup_warnings[i] = warnings[i];
    }
    const uint16_t old_error = parameters->backup_error_code;
    parameters->backup_error_code = drive->previous_output.error_code;
    parameters->backup_torque_reason =
        (internal_faults | internal_warnings) & (FAULT_NUMERIC | FAULT_TIMING)
            ? drive->torque.fault_reason
            : 0u;
    if (enabled != parameters->backup_log_enabled) {
        parameters->backup_log_enabled = enabled;
        (void)enqueue(parameters, enabled ? LOG_ENABLE : LOG_DISABLE, NULL, NULL, NULL, NULL);
    }
    if (!fault_words_equal(faults, old_faults) || !fault_words_equal(warnings, old_warnings) ||
        parameters->backup_error_code != old_error) {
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
            parameters, LOG_FAULT, faults_added, faults_cleared, warnings_added, warnings_cleared);
    }
    if (!enabled && !parameters->backup_log_requested && !parameters->backup_log_count &&
        !parameters->backup_log_writing &&
        parameters->backup_uptime_us - parameters->backup_log_saved_us >= 900000000u)
        (void)enqueue(parameters, LOG_CHECKPOINT, NULL, NULL, NULL, NULL);
}

bool parameters_prepare_power(Parameters *parameters, bool requested, bool idle) {
    parameters->backup_log_requested = requested;
    if (!writable(parameters)) {
        parameters->backup_log_preparing = false;
        if (parameters->fault_store.available)
            parameters->backup_error = 2;
        return true;
    }
    if (!requested) {
        parameters->backup_log_preparing = false;
        if (idle && parameters->backup_log_armed && !parameters->backup_log_count &&
            !parameters->backup_log_writing)
            (void)enqueue(parameters, LOG_DISABLE, NULL, NULL, NULL, NULL);
        return true;
    }
    if (parameters->backup_log_armed && !parameters->fault_store.phase) {
        parameters->backup_log_preparing = false;
        return true;
    }
    parameters->backup_log_preparing = true;
    if (idle && !parameters_control_saving(parameters) && !parameters->backup_log_count &&
        !parameters->backup_log_writing)
        (void)enqueue(parameters, LOG_PREPARE, NULL, NULL, NULL, NULL);
    return false;
}

void parameters_guard_power(Parameters *parameters,
                            DriveCommand *command,
                            bool idle,
                            bool feedback_ready) {
    if (command->valid) {
        if (command->calibration_hold)
            parameters->review_hold = true;
        parameters->review_commit_pending |= command->calibration_commit;
        parameters->review_discard_pending |= command->calibration_discard;
    } else {
        parameters->review_hold = false;
    }
    if (!command->valid || command->cancel_zero || command->enable || command->calibrate)
        parameters->backup_zero_pending = false;
    else
        parameters->backup_zero_pending |= command->zero_torque;
    command->zero_torque = parameters->backup_zero_pending;
    const bool requested =
        command->valid && (command->enable || command->calibrate || command->zero_torque);
    if (!parameters_prepare_power(parameters, requested, idle) || !feedback_ready) {
        command->enable = false;
        command->calibrate = false;
        command->zero_torque = false;
    } else {
        parameters->backup_zero_pending = false;
    }
}

static bool append32_instance(
    Parameters *parameters, uint32_t *length, uint32_t id, uint32_t instance, uint32_t value) {
    uint8_t bytes[4];
    byte_order_write_u32_le(bytes, value);
    return parameter_record_set(parameters->buffer, length, id, instance, 3, bytes, 4, 1);
}

static bool append32(Parameters *parameters, uint32_t *length, uint32_t id, uint32_t value) {
    return append32_instance(parameters, length, id, 0, value);
}

static bool append64(Parameters *parameters, uint32_t *length, uint32_t id, uint64_t value) {
    uint8_t bytes[8];
    byte_order_write_u64_le(bytes, value);
    return parameter_record_set(parameters->buffer, length, id, 0, 4, bytes, 8, 1);
}

static void completed(Parameters *parameters) {
    parameters->backup_log_writing = false;
    parameters->backup_log_armed = (parameters->fault_store.flags & LOG_ARMED) != 0;
    if (!parameters->backup_log_count)
        return;
    parameters->backup_log_saved_us =
        parameters->backup_log_queue[parameters->backup_log_head].uptime_us;
    parameters->backup_log_head = (parameters->backup_log_head + 1u) % PARAMETER_LOG_QUEUE;
    --parameters->backup_log_count;
    if (parameters->backup_log_overflow) {
        parameters->backup_log_overflow = false;
        (void)enqueue(parameters, LOG_OVERFLOW, NULL, NULL, NULL, NULL);
    }
}

void parameter_log_poll(Parameters *parameters) {
    if (!parameters->backup_log_writing)
        return;
    const int result = parameter_store_poll(&parameters->fault_store);
    if (!result)
        return;
    parameters->backup_error = result < 0 ? 2u : 0u;
    if (result > 0) {
        completed(parameters);
    } else {
        parameters->backup_log_writing = false;
        parameters->backup_log_preparing = false;
        parameters->backup_time_gaps = increment(parameters->backup_time_gaps);
    }
}

void parameter_log_service(Parameters *parameters, bool disabled) {
    if (!disabled || !parameters->backup_log_count || parameters->backup_log_writing ||
        parameters_control_saving(parameters))
        return;
    if (!writable(parameters)) {
        parameters->backup_error = 2;
        return;
    }
    const ParameterLogEntry *entry = &parameters->backup_log_queue[parameters->backup_log_head];
    uint32_t length = 0;
    bool valid = append32(parameters, &length, 0xa001, entry->boot) &&
                 append64(parameters, &length, 0xa020, entry->uptime_us) &&
                 append64(parameters, &length, 0xa016, entry->powered_us) &&
                 append64(parameters, &length, 0xa017, entry->enabled_us) &&
                 append32(parameters, &length, 0xa018, entry->unexpected) &&
                 append32(parameters, &length, 0xa019, entry->gaps) &&
                 append32(parameters, &length, 0xa025, entry->kind) &&
                 append32(parameters, &length, 0xa026, entry->dropped) &&
                 append32_instance(parameters, &length, 0xa003, 0, entry->faults[0]) &&
                 append32_instance(parameters, &length, 0xa004, 0, entry->warnings[0]);
    for (unsigned w = 1u; w < FAULT_WORD_COUNT; ++w) {
        if (entry->faults[w])
            valid = append32_instance(parameters, &length, 0xa003, w, entry->faults[w]) && valid;
        if (entry->warnings[w])
            valid = append32_instance(parameters, &length, 0xa004, w, entry->warnings[w]) && valid;
    }
    const uint32_t *changed[4] = {
        entry->faults_added, entry->faults_cleared, entry->warnings_added, entry->warnings_cleared};
    for (unsigned i = 0; i < 4; ++i)
        for (unsigned w = 0u; w < FAULT_WORD_COUNT; ++w)
            if (changed[i][w])
                valid =
                    append32_instance(parameters, &length, 0xa021 + i, w, changed[i][w]) && valid;
    if (entry->error_code)
        valid = append32(parameters, &length, 0xa028, entry->error_code) && valid;
    if (entry->torque_reason)
        valid = append32(parameters, &length, 0xa027, entry->torque_reason) && valid;
    const bool armed = parameters->backup_log_requested &&
                       (parameters->backup_log_armed || entry->kind == LOG_PREPARE);
    if (!valid || !parameter_store_begin_tagged(&parameters->fault_store,
                                                parameters->buffer,
                                                length,
                                                LOG_TAG,
                                                0,
                                                armed ? LOG_ARMED : 0)) {
        parameters->backup_error = 2;
        parameters->backup_log_preparing = false;
        parameters->fault_store.failed = true;
        parameters->backup_time_gaps = increment(parameters->backup_time_gaps);
        return;
    }
    parameters->backup_log_writing = true;
    if (!parameters->fault_store.phase)
        completed(parameters);
}
