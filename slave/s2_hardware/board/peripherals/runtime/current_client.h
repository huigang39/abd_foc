#ifndef CURRENT_CLIENT_H
#define CURRENT_CLIENT_H

#include "current_transport.h"

typedef union {
    CurrentRequest request;
    CurrentReference incoming;
} CurrentClientScratch;

typedef struct {
    CurrentTransport *transport;
    CurrentExecutor execute;
    CurrentDirectStep direct_step;
    const DriveSample *direct_sample;
    CurrentReference reference;
    CurrentClientScratch scratch;
    CurrentFeedback feedback;
    atomic_uint_least32_t snapshot_sequence;
    uint32_t session, reference_sequence, response_sequence, reset_sequence, cycle;
    uint32_t deadline_us, reference_timeout_us, max_overruns, overrun_streak;
    uint8_t active_slot;
    bool initialized, have_reference, fault_active, pending, request_setpoint_ready;
    bool direct_feedback, direct_sample_live, direct_sample_populated;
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
const DriveOutput *current_client_output(const CurrentClient *client);
bool current_client_snapshot(const CurrentClient *client,
                             CurrentFeedback *feedback,
                             uint32_t *sequence);

#endif
