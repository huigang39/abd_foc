#include "current_service.h"
#include "angle_math.h"
#include <string.h>

_Static_assert(sizeof(CurrentRequest) <= CORE_EXCHANGE_WORDS * 4u, "current request capacity");
_Static_assert(sizeof(CurrentResponse) <= CORE_EXCHANGE_WORDS * 4u, "current response capacity");

COLD_FUNC bool current_service_init(CurrentService *service,
                                    const CurrentLoopConfig *config,
                                    CoreExchange *requests,
                                    CoreExchange *responses,
                                    uint32_t session,
                                    uint32_t deadline_us,
                                    uint32_t budget_us) {
    if (!service)
        return false;
    memset(service, 0, sizeof(*service));
    if (!requests || !responses || requests == responses || !session || !deadline_us ||
        deadline_us >= 0x80000000u || !budget_us || budget_us > deadline_us ||
        !current_loop_init(&service->current, config))
        return false;
    service->requests = requests;
    service->responses = responses;
    service->session = session;
    service->deadline_us = deadline_us;
    service->budget_us = budget_us;
    service->initialized = true;
    return true;
}

bool current_service_poll(CurrentService *service, uint32_t (*clock_us)(void)) {
    if (!service || !service->initialized || !clock_us)
        return false;
    CurrentRequest request;
    if (!core_exchange_receive_scratch(
            service->requests, &request, sizeof(request), &service->sequence))
        return false;
    CurrentResponse response;
    return current_service_execute(service, &request, &response, clock_us) &&
           core_exchange_publish(service->responses, &response, sizeof(response));
}

FAST_FUNC bool current_service_execute_direct(CurrentService *service,
                                              const DriveFrame *frame,
                                              const DriveSetpoint *setpoint,
                                              uint32_t session,
                                              uint32_t cycle,
                                              uint32_t diagnostics_request,
                                              uint32_t timebase_revision,
                                              bool force_disable,
                                              CurrentResponse *response,
                                              uint32_t (*clock_us)(void),
                                              bool copy_sample,
                                              bool ref_updated) {
    if (!service || !service->initialized || !frame || !setpoint || !response || !clock_us)
        return false;
    const uint32_t started = copy_sample ? clock_us() : frame->now_us;
    CurrentServiceStatus status = CURRENT_SERVICE_READY;
    if ((uint32_t)(started - frame->now_us) > service->deadline_us)
        status = CURRENT_SERVICE_STALE;
    const uint32_t advance = cycle - service->cycle;
    if (session != service->session) {
        status = CURRENT_SERVICE_SESSION_REJECTED;
    } else if (service->have_cycle && (!advance || advance >= 0x80000000u)) {
        status = CURRENT_SERVICE_SEQUENCE_REJECTED;
    } else {
        service->cycle = cycle;
        service->have_cycle = true;
    }
    if (status == CURRENT_SERVICE_READY && timebase_revision != service->timebase_revision) {
        if (!force_disable && setpoint->enabled)
            status = CURRENT_SERVICE_RESET_REJECTED;
        else {
            service->current.have_time = false;
            service->timebase_revision = timebase_revision;
        }
    }
    if (status == CURRENT_SERVICE_READY)
        current_loop_step_ex(&service->current, frame, setpoint, !force_disable, ref_updated);
    const uint32_t completed = clock_us();
    const bool late_start = status == CURRENT_SERVICE_STALE;
    const bool late_finish = (uint32_t)(completed - started) > service->budget_us ||
                             (status == CURRENT_SERVICE_READY &&
                              (uint32_t)(completed - frame->now_us) > service->deadline_us);
    if ((late_start || late_finish) && (status == CURRENT_SERVICE_READY || late_start)) {
        const uint32_t max_overruns = service->current.config.foc_max_overruns
                                          ? service->current.config.foc_max_overruns
                                          : 1u;
        if (service->overrun_streak < UINT32_MAX)
            ++service->overrun_streak;
        if (service->overrun_streak >= max_overruns) {
            if ((uint32_t)(completed - started) > service->budget_us)
                status = CURRENT_SERVICE_OVERRUN;
            else
                status = CURRENT_SERVICE_STALE;
        } else {
            status = CURRENT_SERVICE_READY;
        }
    } else if (status == CURRENT_SERVICE_READY) {
        service->overrun_streak = 0u;
    }
    if (status != CURRENT_SERVICE_READY) {
        const bool output_active = (!force_disable && setpoint->enabled) ||
                                   service->current.sample.output.gate_enabled ||
                                   setpoint->status.calibrating;
        if (output_active || (status != CURRENT_SERVICE_OVERRUN && status != CURRENT_SERVICE_STALE))
            current_loop_timing_fault(&service->current);
        service->current.sample.output.gate_enabled = false;
        service->current.sample.output.short_circuit = false;
        for (unsigned i = 0; i < 3; ++i)
            service->current.sample.output.duty[i] = .5f;
        current_controller_clear_state(&service->current.current);
    }
    if (session == service->session && diagnostics_request != service->diagnostics_request) {
        service->diagnostics = service->current.monitor;
        service->current.monitor = (DriveMonitor){0};
        service->diagnostics_request = diagnostics_request;
        service->diagnostics_us = service->current.sample.frame.now_us;
        service->diagnostics_reset_sequence = service->current.sample.reset_sequence;
        response->diagnostics = service->diagnostics;
    } else if (copy_sample) {
        response->diagnostics = service->diagnostics;
    }
    if (copy_sample)
        response->sample = service->current.sample;
    response->session = service->session;
    response->cycle = cycle;
    response->diagnostics_request = service->diagnostics_request;
    response->diagnostics_us = service->diagnostics_us;
    response->diagnostics_reset_sequence = service->diagnostics_reset_sequence;
    response->completed_us = completed;
    response->elapsed_us = completed - started;
    response->status = status;
    return true;
}

bool current_service_execute(CurrentService *service,
                             const CurrentRequest *request,
                             CurrentResponse *response,
                             uint32_t (*clock_us)(void)) {
    if (!request)
        return false;
    return current_service_execute_direct(service,
                                          &request->frame,
                                          &request->setpoint,
                                          request->session,
                                          request->cycle,
                                          request->diagnostics_request,
                                          request->timebase_revision,
                                          false,
                                          response,
                                          clock_us,
                                          true,
                                          true);
}
