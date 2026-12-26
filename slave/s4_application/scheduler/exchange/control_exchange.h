#ifndef CONTROL_EXCHANGE_H
#define CONTROL_EXCHANGE_H

#include "current_transport.h"

typedef struct {
    CurrentTransport *transport;
    CurrentFeedbackReader direct_reader;
    CurrentReference reference;
    CurrentFeedback feedback;
    DriveMonitor monitor;
    uint32_t sequence, consumed_diagnostics, diagnostics_us, diagnostics_elapsed_us;
    uint32_t feedback_timeout_us;
    bool initialized, received, monitor_ready, healthy, diagnostics_time_ready;
} ControlExchange;

bool control_exchange_init(ControlExchange *exchange,
                           CurrentTransport *transport,
                           uint32_t feedback_timeout_us);
void control_exchange_set_reader(ControlExchange *exchange, CurrentFeedbackReader reader);
bool control_exchange_publish(ControlExchange *exchange,
                              const DriveSetpoint *setpoint,
                              uint32_t now_us);
bool control_exchange_read(ControlExchange *exchange,
                           uint32_t (*clock_us)(void),
                           DriveSample *sample);
void control_exchange_request_diagnostics(ControlExchange *exchange);
void control_exchange_resume(ControlExchange *exchange, uint32_t now_us);

#endif
