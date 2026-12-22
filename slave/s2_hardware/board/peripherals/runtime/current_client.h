#ifndef CURRENT_CLIENT_H
#define CURRENT_CLIENT_H

#include "current_transport.h"

typedef struct {
    CurrentTransport *transport;
    CurrentExecutor execute;
    CurrentReference reference;
    CurrentFeedback feedback;
    uint32_t session, reference_sequence, response_sequence, reset_sequence, cycle;
    uint32_t deadline_us, reference_timeout_us;
    bool initialized, have_reference, fault_active, pending;
} CurrentClient;

bool current_client_init(CurrentClient *client,
                         CurrentTransport *transport,
                         uint32_t deadline_us,
                         uint32_t reference_timeout_us);
bool current_client_step(CurrentClient *client,
                         const DriveFrame *frame,
                         uint32_t (*clock_us)(void),
                         void (*notify)(void *),
                         void *context);
void current_client_stop(CurrentClient *client, uint32_t now_us);
bool current_client_commit(CurrentClient *client, uint32_t now_us);

#endif
