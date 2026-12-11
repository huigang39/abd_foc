#include "current_runtime.h"
#include "current_service.h"

static CurrentService current_service;
typedef uint32_t (*CurrentClock)(void);
static _Atomic(CurrentClock) current_clock_us;
static CurrentClock configured_clock_us;

bool current_runtime_init(CurrentTransport *transport,
                          uint32_t deadline_us,
                          uint32_t budget_us,
                          uint32_t (*clock_us)(void)) {
    atomic_store_explicit(&current_clock_us, 0, memory_order_release);
    configured_clock_us = 0;
    if (!transport || !clock_us ||
        !current_service_init(&current_service,
                              &project_current_config,
                              &transport->requests,
                              &transport->responses,
                              atomic_load_explicit(&transport->session, memory_order_acquire),
                              deadline_us,
                              budget_us))
        return false;
    configured_clock_us = clock_us;
    atomic_store_explicit(&current_clock_us, clock_us, memory_order_release);
    return true;
}

void current_runtime_notify(void *context) {
    (void)context;
    const CurrentClock clock_us = atomic_load_explicit(&current_clock_us, memory_order_acquire);
    if (clock_us)
        current_service_poll(&current_service, clock_us);
}

void current_runtime_stop(void) {
    atomic_store_explicit(&current_clock_us, 0, memory_order_release);
}

bool current_runtime_execute(const CurrentRequest *request, CurrentResponse *response) {
    const CurrentClock clock_us = atomic_load_explicit(&current_clock_us, memory_order_acquire);
    return clock_us && current_service_execute(&current_service, request, response, clock_us);
}

bool current_runtime_resume(void) {
    atomic_store_explicit(&current_clock_us, configured_clock_us, memory_order_release);
    return configured_clock_us != 0;
}
