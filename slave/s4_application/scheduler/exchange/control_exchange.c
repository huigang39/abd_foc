#include "control_exchange.h"
#include "fault_bits.h"
#include <string.h>

bool control_exchange_init(ControlExchange *exchange,
                           CurrentTransport *transport,
                           uint32_t feedback_timeout_us) {
    if (!exchange)
        return false;
    memset(exchange, 0, sizeof(*exchange));
    if (!transport || !feedback_timeout_us || feedback_timeout_us >= 0x80000000u)
        return false;
    exchange->transport = transport;
    exchange->reference.session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!exchange->reference.session)
        return false;
    exchange->feedback_timeout_us = feedback_timeout_us;
    exchange->initialized = true;
    return true;
}

void control_exchange_set_reader(ControlExchange *exchange, CurrentFeedbackReader reader) {
    if (exchange && exchange->initialized)
        exchange->direct_reader = reader;
}

bool control_exchange_publish(ControlExchange *exchange,
                              const DriveSetpoint *setpoint,
                              uint32_t now_us) {
    if (!exchange || !exchange->initialized || !setpoint)
        return false;
    if (atomic_load_explicit(&exchange->transport->session, memory_order_acquire) !=
        exchange->reference.session)
        return false;
    exchange->reference.setpoint = *setpoint;
    exchange->reference.updated_us = now_us;
    return core_exchange_publish(
        &exchange->transport->references, &exchange->reference, sizeof(exchange->reference));
}

void control_exchange_request_diagnostics(ControlExchange *exchange) {
    if (exchange && exchange->initialized &&
        exchange->reference.diagnostics_request == exchange->consumed_diagnostics)
        exchange->reference.diagnostics_request++;
}

void control_exchange_resume(ControlExchange *exchange, uint32_t now_us) {
    if (!exchange || !exchange->initialized)
        return;
    exchange->reference.timebase_revision++;
    exchange->diagnostics_time_ready = false;
    DriveSetpoint reference = exchange->reference.setpoint;
    reference.enabled = false;
    control_exchange_publish(exchange, &reference, now_us);
}

bool control_exchange_read(ControlExchange *exchange,
                           uint32_t (*clock_us)(void),
                           DriveSample *sample) {
    if (!exchange || !exchange->initialized || !clock_us || !sample)
        return false;
    exchange->monitor_ready = false;
    exchange->monitor = (DriveMonitor){0};
    CurrentFeedback feedback;
    const bool received =
        exchange->direct_reader
            ? exchange->direct_reader(&feedback, &exchange->sequence)
            : core_exchange_receive(
                  &exchange->transport->feedback, &feedback, sizeof(feedback), &exchange->sequence);
    if (received && feedback.session == exchange->reference.session) {
        exchange->feedback = feedback;
        exchange->received = true;
    }
    if (!exchange->received)
        return false;
    const CurrentResponse *response = &exchange->feedback.response;
    *sample = response->sample;
    const uint32_t now_us = clock_us();
    exchange->healthy =
        atomic_load_explicit(&exchange->transport->session, memory_order_acquire) ==
            exchange->reference.session &&
        (exchange->feedback.status == CURRENT_DELIVERY_READY ||
         exchange->feedback.status == CURRENT_DELIVERY_RECOVERY_REQUIRED) &&
        (uint32_t)(now_us - exchange->feedback.updated_us) <= exchange->feedback_timeout_us;
    if (!exchange->healthy) {
        sample->output.gate_enabled = sample->output.short_circuit = false;
        sample->output.duty[0] = sample->output.duty[1] = sample->output.duty[2] = .5f;
        sample->output.input_power_w = 0.0f;
        sample->output.position_valid = false;
        sample->output.motor_position_valid = sample->output.output_position_valid = false;
        sample->frame.source_faults |= FAULT_TIMING;
        sample->sdo_revision = 0;
    }
    if (response->diagnostics_request == exchange->reference.diagnostics_request &&
        response->diagnostics_request != exchange->consumed_diagnostics) {
        exchange->consumed_diagnostics = response->diagnostics_request;
        exchange->monitor = response->diagnostics;
        if (response->diagnostics_reset_sequence != sample->reset_sequence)
            exchange->monitor = (DriveMonitor){0};
        exchange->diagnostics_elapsed_us = exchange->diagnostics_time_ready
                                               ? response->diagnostics_us - exchange->diagnostics_us
                                               : sample->elapsed_us;
        exchange->diagnostics_us = response->diagnostics_us;
        exchange->diagnostics_time_ready = true;
        exchange->monitor_ready = true;
    }
    exchange->monitor.events |= exchange->feedback.delivery_faults;
    return true;
}
