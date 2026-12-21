#include "current_client.h"
#include "fault_flags.h"
#include "platform.h"
#include <string.h>

_Static_assert(sizeof(CurrentReference) <= CORE_EXCHANGE_WORDS * 4u, "current reference capacity");
_Static_assert(sizeof(CurrentFeedback) <= CORE_EXCHANGE_WORDS * 4u, "current feedback capacity");

PLATFORM_RAMFUNC static void disabled(DriveOutput *output) {
    output->gate_enabled = output->short_circuit = false;
    output->duty[0] = output->duty[1] = output->duty[2] = .5f;
}

bool current_client_init(CurrentClient *client,
                         CurrentTransport *transport,
                         uint32_t deadline_us,
                         uint32_t reference_timeout_us) {
    if (!client)
        return false;
    memset(client, 0, sizeof(*client));
    disabled(&client->feedback.response.sample.output);
    if (!transport || !deadline_us || deadline_us >= 0x80000000u ||
        reference_timeout_us < deadline_us || reference_timeout_us >= 0x80000000u)
        return false;
    client->session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!client->session)
        return false;
    client->transport = transport;
    client->deadline_us = deadline_us;
    client->reference_timeout_us = reference_timeout_us;
    client->initialized = true;
    return true;
}

PLATFORM_RAMFUNC static void prepare_response(CurrentClient *client,
                                              uint32_t now_us,
                                              CurrentDeliveryStatus status,
                                              DriveOutput *output) {
    const bool output_requested =
        client->reference.setpoint.enabled || client->feedback.response.sample.output.gate_enabled;
    client->feedback.cycle = client->cycle;
    client->feedback.session = client->session;
    client->feedback.updated_us = now_us;
    client->feedback.status = status;
    if (status != CURRENT_DELIVERY_READY) {
        disabled(&client->feedback.response.sample.output);
        if (status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
            client->feedback.response.sample.output.position_valid = false;
            client->feedback.response.sample.output.motor_position_valid = false;
            client->feedback.response.sample.output.output_position_valid = false;
            client->feedback.response.sample.parameter_revision = 0;
        }
        if (status != CURRENT_DELIVERY_NO_REFERENCE &&
            status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
            client->fault_active |= output_requested;
            client->feedback.response.sample.frame.source_faults |= FAULT_TIMING;
        }
    }
    client->feedback.delivery_faults = client->fault_active ? FAULT_TIMING : 0;
    *output = client->feedback.response.sample.output;
    client->pending = true;
}

PLATFORM_RAMFUNC bool
current_client_commit(CurrentClient *client, uint32_t now_us, const DriveOutput *output) {
    if (!client || !client->initialized || !client->pending || !output)
        return false;
    client->feedback.response.sample.output = *output;
    client->feedback.updated_us = now_us;
    if (!core_exchange_publish(
            &client->transport->feedback, &client->feedback, sizeof(client->feedback)))
        return false;
    client->pending = false;
    return true;
}

PLATFORM_RAMFUNC void
current_client_stop(CurrentClient *client, uint32_t now_us, DriveOutput *output) {
    if (output)
        disabled(output);
    if (client && client->initialized && output)
        prepare_response(client, now_us, CURRENT_DELIVERY_RESULT_EXPIRED, output);
}

PLATFORM_RAMFUNC bool current_client_step(CurrentClient *client,
                                          const DriveFrame *frame,
                                          uint32_t (*clock_us)(void),
                                          void (*notify)(void *),
                                          void *context,
                                          DriveOutput *output) {
    if (!output)
        return false;
    *output = (DriveOutput){0};
    disabled(output);
    if (!client || !client->initialized || !frame || !clock_us || !notify)
        return false;
    if (client->pending && (client->reference.setpoint.enabled ||
                            client->feedback.response.sample.output.gate_enabled))
        client->fault_active = true;
    client->cycle++;
    if (atomic_load_explicit(&client->transport->session, memory_order_acquire) !=
        client->session) {
        prepare_response(client, clock_us(), CURRENT_DELIVERY_SESSION_CHANGED, output);
        return false;
    }
    CurrentReference next;
    if (core_exchange_receive(
            &client->transport->references, &next, sizeof(next), &client->reference_sequence) &&
        next.session == client->session) {
        client->reference = next;
        client->have_reference = true;
        if (next.setpoint.reset_sequence != client->reset_sequence && !next.setpoint.enabled) {
            client->reset_sequence = next.setpoint.reset_sequence;
            client->fault_active = false;
        }
    }
    const uint32_t started = clock_us();
    if (!client->have_reference) {
        prepare_response(client, started, CURRENT_DELIVERY_NO_REFERENCE, output);
        return false;
    }
    CurrentDeliveryStatus status = CURRENT_DELIVERY_READY;
    if ((uint32_t)(started - client->reference.updated_us) > client->reference_timeout_us)
        status = CURRENT_DELIVERY_REFERENCE_EXPIRED;
    else if (client->fault_active)
        status = CURRENT_DELIVERY_RECOVERY_REQUIRED;
    CurrentRequest request = {.frame = *frame,
                              .setpoint = client->reference.setpoint,
                              .session = client->session,
                              .cycle = client->cycle,
                              .diagnostics_request = client->reference.diagnostics_request,
                              .timebase_revision = client->reference.timebase_revision};
    if (status != CURRENT_DELIVERY_READY) {
        request.setpoint.enabled = false;
        if (status != CURRENT_DELIVERY_RECOVERY_REQUIRED)
            request.frame.source_faults |= FAULT_TIMING;
    }
    CurrentResponse response;
    bool direct_received = false;
    if (client->execute) {
        direct_received = client->execute(&request, &response);
    } else {
        if (!core_exchange_publish(&client->transport->requests, &request, sizeof(request))) {
            prepare_response(client, clock_us(), CURRENT_DELIVERY_TIMEOUT, output);
            return false;
        }
        notify(context);
    }
    for (unsigned poll = 0; poll < 4096; ++poll) {
        const bool received = client->execute ? direct_received
                                              : core_exchange_receive(&client->transport->responses,
                                                                      &response,
                                                                      sizeof(response),
                                                                      &client->response_sequence);
        const uint32_t now = clock_us();
        if ((uint32_t)(now - frame->now_us) > client->deadline_us) {
            prepare_response(client, now, CURRENT_DELIVERY_TIMEOUT, output);
            return false;
        }
        if (!received || response.session != client->session || response.cycle != client->cycle) {
            if (client->execute) {
                prepare_response(client, now, CURRENT_DELIVERY_TIMEOUT, output);
                return false;
            }
            continue;
        }
        if ((uint32_t)(now - response.completed_us) >= 0x80000000u ||
            (uint32_t)(response.completed_us - frame->now_us) > client->deadline_us) {
            prepare_response(client, now, CURRENT_DELIVERY_RESULT_EXPIRED, output);
            return false;
        }
        client->feedback.response = response;
        if (response.status != CURRENT_SERVICE_READY)
            status = CURRENT_DELIVERY_WORKER_FAULT;
        prepare_response(client, now, status, output);
        return status == CURRENT_DELIVERY_READY;
    }
    prepare_response(client, clock_us(), CURRENT_DELIVERY_TIMEOUT, output);
    return false;
}
