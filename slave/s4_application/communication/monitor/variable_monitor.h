#ifndef VARIABLE_MONITOR_H
#define VARIABLE_MONITOR_H

#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <stdatomic.h>

enum {
    VARIABLE_MONITOR_SLOTS = 16,
    VARIABLE_MONITOR_MAGIC = 0x31564d41u
};

typedef struct {
    uint32_t address, size;
} VariableMonitorSlot;

typedef struct {
    uint32_t revision, core, period_us, count;
    uint8_t build[32];
    VariableMonitorSlot slots[VARIABLE_MONITOR_SLOTS];
} VariableMonitorRequest;

typedef struct {
    uint32_t revision, sequence, timestamp_us, valid, status;
    uint32_t values[VARIABLE_MONITOR_SLOTS][2];
} VariableMonitorSample;

typedef struct {
    uint32_t publication;
    VariableMonitorSample sample;
} VariableMonitorPublication;

typedef struct {
    uint32_t magic, publication, received_us;
    VariableMonitorRequest request;
    VariableMonitorPublication cores[2];
} VariableMonitorShared;

typedef struct {
    uint32_t last_us, revision, sequence;
    VariableMonitorRequest request;
    uint32_t status, valid_mask;
    bool slot_error;
} VariableMonitorState;

typedef bool (*VariableMonitorRead)(uint32_t address, uint32_t size, uint8_t *output);
typedef bool (*VariableMonitorValidate)(uint32_t address, uint32_t size);
typedef void (*VariableMonitorCopy)(uint32_t address, uint32_t size, uint8_t *output);

_Static_assert(sizeof(VariableMonitorRequest) == 176, "variable request ABI");
_Static_assert(sizeof(VariableMonitorSample) == 148, "variable sample ABI");
_Static_assert(sizeof(VariableMonitorShared) <= 0x600, "variable shared region");

static inline void variable_monitor_request(volatile VariableMonitorShared *shared,
                                            const VariableMonitorRequest *request,
                                            uint32_t now) {
    const uint32_t next = (shared->publication + 2u) & ~1u;
    shared->publication = next | 1u;
    atomic_thread_fence(memory_order_release);
    shared->request = *request;
    shared->received_us = now;
    atomic_thread_fence(memory_order_release);
    shared->publication = next;
}

static inline bool variable_monitor_read_request(const volatile VariableMonitorShared *shared,
                                                 VariableMonitorRequest *request,
                                                 uint32_t *received_us) {
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t before = shared->publication;
        if (before & 1u)
            continue;
        atomic_thread_fence(memory_order_acquire);
        *request = shared->request;
        *received_us = shared->received_us;
        atomic_thread_fence(memory_order_acquire);
        if (before == shared->publication)
            return true;
    }
    return false;
}

static inline void variable_monitor_publish(volatile VariableMonitorPublication *shared,
                                            const VariableMonitorSample *sample) {
    const uint32_t next = (shared->publication + 2u) & ~1u;
    shared->publication = next | 1u;
    atomic_thread_fence(memory_order_release);
    shared->sample = *sample;
    atomic_thread_fence(memory_order_release);
    shared->publication = next;
}

static inline bool variable_monitor_read_sample(const volatile VariableMonitorPublication *shared,
                                                VariableMonitorSample *sample) {
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t before = shared->publication;
        if (before & 1u)
            continue;
        atomic_thread_fence(memory_order_acquire);
        VariableMonitorSample next = shared->sample;
        atomic_thread_fence(memory_order_acquire);
        if (before == shared->publication) {
            *sample = next;
            return true;
        }
    }
    return false;
}

static inline bool variable_monitor_prepare(VariableMonitorState *state,
                                            const VariableMonitorRequest *request,
                                            uint32_t core,
                                            const uint8_t build[32],
                                            uint32_t now,
                                            uint32_t received_us,
                                            VariableMonitorValidate validate,
                                            VariableMonitorSample *sample,
                                            bool *need_capture) {
    if (need_capture)
        *need_capture = false;
    if (!request->revision || request->core != core)
        return false;
    if (state->revision != request->revision ||
        memcmp(&state->request, request, sizeof(*request))) {
        state->request = *request;
        state->revision = request->revision;
        state->last_us = now - request->period_us;
        state->status = memcmp(request->build, build, 32) ? 1u
                        : (request->count > VARIABLE_MONITOR_SLOTS || request->period_us < 100u ||
                           request->period_us > 1000000u)
                            ? 2u
                            : 0u;
        state->valid_mask = 0u;
        state->slot_error = false;
        if (!state->status && validate) {
            for (unsigned i = 0; i < request->count; ++i) {
                const uint32_t size = request->slots[i].size;
                if ((size == 1u || size == 2u || size == 4u || size == 8u) &&
                    request->slots[i].address <= UINT32_MAX - size &&
                    validate(request->slots[i].address, size))
                    state->valid_mask |= 1u << i;
                else
                    state->slot_error = true;
            }
        }
    }
    if ((uint32_t)(now - state->last_us) < (request->period_us < 100u ? 100u : request->period_us))
        return false;
    state->last_us = now;
    memset(sample, 0, sizeof(*sample));
    sample->revision = request->revision;
    sample->sequence = ++state->sequence;
    sample->timestamp_us = now;
    sample->status = state->status;
    if ((uint32_t)(now - received_us) > 250000u)
        sample->status = 3u;
    if (sample->status)
        return true;
    if (validate) {
        sample->valid = state->valid_mask;
        if (state->slot_error)
            sample->status = 4u;
        if (need_capture)
            *need_capture = state->valid_mask != 0u;
    } else if (need_capture) {
        *need_capture = request->count != 0u;
    }
    return true;
}

static inline void variable_monitor_capture(const VariableMonitorState *state,
                                            VariableMonitorCopy copy_slot,
                                            VariableMonitorSample *sample) {
    uint32_t mask = state->valid_mask;
    for (unsigned i = 0; i < state->request.count && mask; ++i, mask >>= 1u) {
        if (mask & 1u)
            copy_slot(state->request.slots[i].address,
                      state->request.slots[i].size,
                      (uint8_t *)sample->values[i]);
    }
}

static inline bool variable_monitor_step(VariableMonitorState *state,
                                         const VariableMonitorRequest *request,
                                         uint32_t core,
                                         const uint8_t build[32],
                                         uint32_t now,
                                         uint32_t received_us,
                                         VariableMonitorRead read,
                                         VariableMonitorSample *sample) {
    bool need_capture = false;
    if (!variable_monitor_prepare(
            state, request, core, build, now, received_us, NULL, sample, &need_capture))
        return false;
    if (!need_capture)
        return true;
    for (unsigned i = 0; i < request->count; ++i) {
        const uint32_t size = request->slots[i].size;
        if ((size == 1u || size == 2u || size == 4u || size == 8u) &&
            request->slots[i].address <= UINT32_MAX - size &&
            read(request->slots[i].address, size, (uint8_t *)sample->values[i]))
            sample->valid |= 1u << i;
        else
            sample->status = 4u;
    }
    return true;
}

#endif
