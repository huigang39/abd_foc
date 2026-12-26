#include "current_runtime.h"
#include "current_service.h"
#include "angle_math.h"

static CurrentService current_service;
typedef uint32_t (*CurrentClock)(void);
static _Atomic(CurrentClock) current_clock_us;
static CurrentClock configured_clock_us;

COLD_FUNC bool current_runtime_init(CurrentTransport *transport,
                                    uint32_t deadline_us,
                                    uint32_t budget_us,
                                    uint32_t (*clock_us)(void),
                                    const CurrentRuntimeOverrides *overrides) {
    atomic_store_explicit(&current_clock_us, 0, memory_order_release);
    configured_clock_us = 0;
    CurrentLoopConfig boot = project_current_config;
    if (overrides) {
        for (unsigned i = 0; i < 3; ++i)
            if (overrides->adc_current_scale_a[i] > 0.0f)
                boot.adc_current_scale_a[i] = overrides->adc_current_scale_a[i];
        if (overrides->offset_samples)
            boot.offset_samples = overrides->offset_samples;
        if (overrides->sample_period_us)
            boot.sample_period_us = overrides->sample_period_us;
        if (overrides->current_divider)
            boot.current_divider = overrides->current_divider;
        if (overrides->control_interval_limit_us)
            boot.control_interval_limit_us = overrides->control_interval_limit_us;
        if (overrides->foc_max_overruns)
            boot.foc_max_overruns = overrides->foc_max_overruns;
        if (overrides->adc_offset_tolerance > 0.0f)
            boot.adc_offset_tolerance = overrides->adc_offset_tolerance;
        if (overrides->adc_rail > 0.0f)
            boot.adc_rail = overrides->adc_rail;
        if (overrides->deadtime_fraction >= 0.0f)
            boot.deadtime_fraction = overrides->deadtime_fraction;
    }
    if (!transport || !clock_us ||
        !current_service_init(&current_service,
                              &boot,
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

COLD_FUNC void current_runtime_stop(void) {
    atomic_store_explicit(&current_clock_us, 0, memory_order_release);
}

bool current_runtime_execute(const CurrentRequest *request, CurrentResponse *response) {
    const CurrentClock clock_us = atomic_load_explicit(&current_clock_us, memory_order_acquire);
    return clock_us && current_service_execute(&current_service, request, response, clock_us);
}

FAST_FUNC bool current_runtime_execute_direct(const DriveFrame *frame,
                                              const DriveSetpoint *setpoint,
                                              uint32_t session,
                                              uint32_t cycle,
                                              uint32_t diagnostics_request,
                                              uint32_t timebase_revision,
                                              bool force_disable,
                                              CurrentResponse *response,
                                              bool copy_sample,
                                              bool ref_updated) {
    const CurrentClock clock_us = atomic_load_explicit(&current_clock_us, memory_order_relaxed);
    atomic_signal_fence(memory_order_acquire);
    return clock_us && current_service_execute_direct(&current_service,
                                                      frame,
                                                      setpoint,
                                                      session,
                                                      cycle,
                                                      diagnostics_request,
                                                      timebase_revision,
                                                      force_disable,
                                                      response,
                                                      clock_us,
                                                      copy_sample,
                                                      ref_updated);
}

const DriveSample *current_runtime_sample(void) {
    return &current_service.current.sample;
}

bool current_runtime_resume(void) {
    atomic_store_explicit(&current_clock_us, configured_clock_us, memory_order_release);
    return configured_clock_us != 0;
}
