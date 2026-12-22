#include "current_service.h"
#include "angle_math.h"
#include <string.h>

_Static_assert(sizeof(CurrentRequest) <= CORE_EXCHANGE_WORDS * 4u, "current request capacity");
_Static_assert(sizeof(CurrentResponse) <= CORE_EXCHANGE_WORDS * 4u, "current response capacity");

bool current_service_init(CurrentService *service,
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

FAST_FUNC bool current_service_execute(CurrentService *service,
                                       const CurrentRequest *request,
                                       CurrentResponse *response,
                                       uint32_t (*clock_us)(void)) {
    if (!service || !service->initialized || !request || !response || !clock_us)
        return false;
    const uint32_t started = clock_us();
    CurrentServiceStatus status = CURRENT_SERVICE_READY;
    if ((uint32_t)(started - request->frame.now_us) > service->deadline_us)
        status = CURRENT_SERVICE_STALE;
    const uint32_t advance = request->cycle - service->cycle;
    if (request->session != service->session) {
        status = CURRENT_SERVICE_SESSION_REJECTED;
    } else if (service->have_cycle && (!advance || advance >= 0x80000000u)) {
        status = CURRENT_SERVICE_SEQUENCE_REJECTED;
    } else {
        service->cycle = request->cycle;
        service->have_cycle = true;
    }
    if (status == CURRENT_SERVICE_READY &&
        request->timebase_revision != service->timebase_revision) {
        if (request->setpoint.enabled)
            status = CURRENT_SERVICE_RESET_REJECTED;
        else {
            service->current.have_time = false;
            service->timebase_revision = request->timebase_revision;
        }
    }
    if (status == CURRENT_SERVICE_READY)
        current_loop_step(&service->current, &request->frame, &request->setpoint);
    const uint32_t completed = clock_us();
    if ((uint32_t)(completed - started) > service->budget_us)
        status = CURRENT_SERVICE_OVERRUN;
    else if (status == CURRENT_SERVICE_READY &&
             (uint32_t)(completed - request->frame.now_us) > service->deadline_us)
        status = CURRENT_SERVICE_STALE;
    if (status != CURRENT_SERVICE_READY) {
        const bool output_active = request->setpoint.enabled ||
                                   service->current.sample.output.gate_enabled ||
                                   request->setpoint.status.calibrating;
        if (output_active || (status != CURRENT_SERVICE_OVERRUN && status != CURRENT_SERVICE_STALE))
            current_loop_timing_fault(&service->current);
        service->current.sample.output.gate_enabled = false;
        service->current.sample.output.short_circuit = false;
        for (unsigned i = 0; i < 3; ++i)
            service->current.sample.output.duty[i] = .5f;
        current_controller_reset(&service->current.current);
    }
    if (request->session == service->session &&
        request->diagnostics_request != service->diagnostics_request) {
        service->diagnostics = service->current.monitor;
        service->current.monitor = (DriveMonitor){0};
        service->diagnostics_request = request->diagnostics_request;
        service->diagnostics_us = service->current.sample.frame.now_us;
        service->diagnostics_reset_sequence = service->current.sample.reset_sequence;
    }
    *response = (CurrentResponse){.sample = service->current.sample,
                                  .diagnostics = service->diagnostics,
                                  .session = service->session,
                                  .cycle = request->cycle,
                                  .diagnostics_request = service->diagnostics_request,
                                  .diagnostics_us = service->diagnostics_us,
                                  .diagnostics_reset_sequence = service->diagnostics_reset_sequence,
                                  .completed_us = completed,
                                  .elapsed_us = completed - started,
                                  .status = status};
    return true;
}
