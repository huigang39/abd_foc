#include "boot_park.h"
#include "boot_flash_io.h"

static bool valid(const BootPark *park) {
    return park && park->initialized && park->shared &&
           atomic_load_explicit(&park->shared->tag, memory_order_acquire) == BOOT_PARK_TAG &&
           atomic_load_explicit(&park->shared->owner, memory_order_acquire) ==
               park->plan.coordinator &&
           atomic_load_explicit(&park->shared->ticket, memory_order_acquire) == park->ticket;
}

bool boot_park_quiescent(void *context) {
    const BootPark *park = context;
    return valid(park) &&
           atomic_load_explicit(&park->shared->command, memory_order_acquire) == BOOT_PARK_WAIT &&
           atomic_load_explicit(&park->shared->peer_state, memory_order_acquire) ==
               BOOT_PARK_READY &&
           atomic_load_explicit(&park->shared->peer_ticket, memory_order_acquire) == park->ticket;
}

bool boot_park_begin(BootPark *park,
                     BootParkShared *shared,
                     const BootConfiguration *configuration,
                     uint32_t ticket,
                     uint32_t now_us,
                     uint32_t timeout_us) {
    BootStartPlan plan;
    BootStartEntry entry;
    uint32_t words[2];
    if (!park || !shared || (uintptr_t)shared % _Alignof(BootParkShared) || !ticket ||
        !timeout_us || timeout_us > INT32_MAX || !boot_start_plan(configuration, &plan) ||
        plan.coordinator != boot_flash_io_core() || !boot_start_io_peer_held(plan.peer))
        return false;
    *park = (BootPark){0};
    if (!boot_flash_io_read(plan.parking.address, words, sizeof(words)) ||
        !boot_start_validate_entry(
            plan.peer, plan.parking.address, plan.parking.bytes, words, &entry))
        return false;
    atomic_init(&shared->tag, 0);
    atomic_init(&shared->ticket, ticket);
    atomic_init(&shared->owner, plan.coordinator);
    atomic_init(&shared->command, BOOT_PARK_WAIT);
    atomic_init(&shared->peer_state, 0);
    atomic_init(&shared->peer_ticket, 0);
    shared->entry = (BootStartEntry){0};
    atomic_store_explicit(&shared->tag, BOOT_PARK_TAG, memory_order_release);
    if (!boot_start_io_release_peer(plan.peer, plan.parking.address)) {
        atomic_store_explicit(&shared->command, BOOT_PARK_ABORT, memory_order_release);
        boot_park_io_notify();
        return false;
    }
    *park = (BootPark){.shared = shared,
                       .plan = plan,
                       .ticket = ticket,
                       .started_us = now_us,
                       .timeout_us = timeout_us,
                       .initialized = true};
    for (unsigned i = 0; i < configuration->image_count; ++i)
        if (configuration->applications[i].core == plan.peer)
            park->peer_application = configuration->applications[i].region;
    return true;
}

bool boot_park_poll(BootPark *park, uint32_t now_us) {
    if (boot_park_quiescent(park))
        return true;
    if (!valid(park))
        return false;
    if (atomic_load_explicit(&park->shared->command, memory_order_acquire) == BOOT_PARK_WAIT &&
        ((uint32_t)(now_us - park->started_us) >= park->timeout_us ||
         atomic_load_explicit(&park->shared->peer_state, memory_order_acquire) ==
             BOOT_PARK_FAILED)) {
        atomic_store_explicit(&park->shared->command, BOOT_PARK_ABORT, memory_order_release);
        boot_park_io_notify();
    }
    return false;
}

bool boot_park_release(BootPark *park,
                       const BootStartEntry *entry,
                       bool (*shutdown)(void *),
                       void *context) {
    if (!entry || !shutdown || !boot_park_quiescent(park) || entry->core != park->plan.peer ||
        entry->vector != park->peer_application.address ||
        entry->image_bytes > park->peer_application.bytes)
        return false;
    const uint32_t words[2] = {entry->stack, entry->entry};
    BootStartEntry validated;
    if (!boot_start_validate_entry(
            entry->core, entry->vector, entry->image_bytes, words, &validated) ||
        !shutdown(context) || !boot_park_quiescent(park))
        return false;
    park->shared->entry = validated;
    atomic_store_explicit(&park->shared->command, BOOT_PARK_RELEASE, memory_order_release);
    boot_park_io_notify();
    return true;
}
