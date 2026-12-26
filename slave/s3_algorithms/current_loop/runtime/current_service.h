#ifndef CURRENT_SERVICE_H
#define CURRENT_SERVICE_H

#include "current_loop.h"
#include "current_transport.h"

typedef struct {
    CurrentLoopState current;
    CoreExchange *requests, *responses;
    DriveMonitor diagnostics;
    uint32_t diagnostics_us, diagnostics_reset_sequence;
    uint32_t session, sequence, cycle, diagnostics_request, timebase_revision, deadline_us,
        budget_us, overrun_streak;
    bool initialized, have_cycle;
} CurrentService;

bool current_service_init(CurrentService *service,
                          const CurrentLoopConfig *config,
                          CoreExchange *requests,
                          CoreExchange *responses,
                          uint32_t session,
                          uint32_t deadline_us,
                          uint32_t budget_us);
bool current_service_poll(CurrentService *service, uint32_t (*clock_us)(void));
bool current_service_execute(CurrentService *service,
                             const CurrentRequest *request,
                             CurrentResponse *response,
                             uint32_t (*clock_us)(void));
bool current_service_execute_direct(CurrentService *service,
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
                                    bool ref_updated);

#endif
