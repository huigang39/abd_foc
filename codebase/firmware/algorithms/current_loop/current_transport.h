#ifndef ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_TRANSPORT_H
#define ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_TRANSPORT_H

#include "current_types.h"
#include "core_exchange.h"

typedef struct {
    DriveSetpoint setpoint;
    uint32_t session, updated_us, diagnostics_request, timebase_revision;
} CurrentReference;

typedef struct {
    DriveFrame frame;
    DriveSetpoint setpoint;
    uint32_t session, cycle, diagnostics_request, timebase_revision;
} CurrentRequest;

typedef enum {
    CURRENT_SERVICE_READY,
    CURRENT_SERVICE_STALE,
    CURRENT_SERVICE_OVERRUN,
    CURRENT_SERVICE_RESET_REJECTED,
    CURRENT_SERVICE_SEQUENCE_REJECTED,
    CURRENT_SERVICE_SESSION_REJECTED
} CurrentServiceStatus;

typedef struct {
    DriveSample sample;
    DriveMonitor diagnostics;
    uint32_t session, cycle, diagnostics_request, diagnostics_us, diagnostics_reset_sequence;
    uint32_t completed_us, elapsed_us;
    CurrentServiceStatus status;
} CurrentResponse;

typedef bool (*CurrentExecutor)(const CurrentRequest *request, CurrentResponse *response);

typedef enum {
    CURRENT_DELIVERY_READY,
    CURRENT_DELIVERY_NO_REFERENCE,
    CURRENT_DELIVERY_REFERENCE_EXPIRED,
    CURRENT_DELIVERY_TIMEOUT,
    CURRENT_DELIVERY_RESULT_EXPIRED,
    CURRENT_DELIVERY_WORKER_FAULT,
    CURRENT_DELIVERY_RECOVERY_REQUIRED,
    CURRENT_DELIVERY_SESSION_CHANGED
} CurrentDeliveryStatus;

typedef struct {
    CurrentResponse response;
    uint32_t session, cycle, updated_us, delivery_faults;
    CurrentDeliveryStatus status;
} CurrentFeedback;

typedef struct {
    atomic_uint_least32_t session;
    CoreExchange references, requests, responses, feedback;
} CurrentTransport;

static inline void current_transport_init(CurrentTransport *transport, uint32_t session) {
    atomic_init(&transport->session, 0);
    core_exchange_init(&transport->references);
    core_exchange_init(&transport->requests);
    core_exchange_init(&transport->responses);
    core_exchange_init(&transport->feedback);
    atomic_store_explicit(&transport->session, session, memory_order_release);
}

#endif
