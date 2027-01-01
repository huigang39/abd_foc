#include "current_client.h"
#include "fault_bits.h"
#include "platform.h"
#include <string.h>

_Static_assert(sizeof(CurrentReference) <= CORE_EXCHANGE_WORDS * 4u, "current reference capacity");
_Static_assert(sizeof(CurrentFeedback) <= CORE_EXCHANGE_WORDS * 4u, "current feedback capacity");

PLATFORM_RAMFUNC static void disabled(DriveOutput *output) {
    output->gate_enabled = output->short_circuit = false;
    output->duty[0] = output->duty[1] = output->duty[2] = .5f;
    output->input_power_w = 0.0f;
}

PLATFORM_RAMFUNC static const CurrentReference *active_reference(const CurrentClient *client) {
    return (client->direct_step && client->active_slot) ? &client->scratch.incoming
                                                        : &client->reference;
}

PLATFORM_RAMFUNC const DriveOutput *current_client_output(const CurrentClient *client) {
    if (client->direct_sample_live && client->direct_sample)
        return &client->direct_sample->output;
    return &client->feedback.response.sample.output;
}

PLATFORM_RAMFUNC static void snapshot_begin(CurrentClient *client) {
    if (!client->direct_feedback)
        return;
    const uint32_t seq = atomic_load_explicit(&client->snapshot_sequence, memory_order_relaxed);
    if (!(seq & 1u)) {
        atomic_store_explicit(&client->snapshot_sequence, seq + 1u, memory_order_relaxed);
        atomic_signal_fence(memory_order_release);
    }
}

PLATFORM_RAMFUNC static void snapshot_abort(CurrentClient *client) {
    if (!client->direct_feedback)
        return;
    const uint32_t seq = atomic_load_explicit(&client->snapshot_sequence, memory_order_relaxed);
    if (seq & 1u) {
        atomic_signal_fence(memory_order_release);
        atomic_store_explicit(&client->snapshot_sequence, seq - 1u, memory_order_relaxed);
    }
}

PLATFORM_RAMFUNC static void snapshot_end(CurrentClient *client) {
    if (!client->direct_feedback)
        return;
    atomic_signal_fence(memory_order_release);
    const uint32_t seq = atomic_load_explicit(&client->snapshot_sequence, memory_order_relaxed);
    uint32_t next = (seq & 1u) ? (seq + 1u) : (seq + 2u);
    if (!next)
        next = 2u;
    atomic_store_explicit(&client->snapshot_sequence, next, memory_order_relaxed);
}

bool current_client_init(CurrentClient *client,
                         CurrentTransport *transport,
                         uint32_t deadline_us,
                         uint32_t reference_timeout_us) {
    if (!client)
        return false;
    memset(client, 0, sizeof(*client));
    atomic_init(&client->snapshot_sequence, 0u);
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
                                              bool prev_gate) {
    const CurrentReference *ref = active_reference(client);
    const bool output_requested = ref->setpoint.enabled || prev_gate;
    client->feedback.cycle = client->cycle;
    client->feedback.session = client->session;
    client->feedback.updated_us = now_us;
    client->feedback.status = status;
    client->direct_sample_live = (status == CURRENT_DELIVERY_READY && client->direct_feedback &&
                                  client->direct_sample_populated && client->direct_sample != NULL);
    if (status != CURRENT_DELIVERY_READY) {
        disabled(&client->feedback.response.sample.output);
        if (status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
            client->feedback.response.sample.output.position_valid = false;
            client->feedback.response.sample.output.motor_position_valid = false;
            client->feedback.response.sample.output.output_position_valid = false;
            client->feedback.response.sample.sdo_revision = 0;
        }
        if (status != CURRENT_DELIVERY_NO_REFERENCE &&
            status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
            client->fault_active |= output_requested;
            client->feedback.response.sample.frame.source_faults |= FAULT_TIMING;
        }
    }
    client->feedback.delivery_faults = client->fault_active ? FAULT_TIMING : 0;
    client->pending = true;
}

PLATFORM_RAMFUNC bool current_client_commit(CurrentClient *client, uint32_t now_us) {
    if (!client || !client->initialized || !client->pending)
        return false;
    const uint32_t current_session =
        client->direct_feedback
            ? atomic_load_explicit(&client->transport->session, memory_order_relaxed)
            : atomic_load_explicit(&client->transport->session, memory_order_acquire);
    if (current_session != client->session) {
        snapshot_abort(client);
        return false;
    }
    client->feedback.updated_us = now_us;
    if (client->direct_feedback) {
        client->pending = false;
        snapshot_end(client);
        return true;
    }
    if (!core_exchange_publish(
            &client->transport->feedback, &client->feedback, sizeof(client->feedback)))
        return false;
    client->pending = false;
    return true;
}

PLATFORM_RAMFUNC void current_client_stop(CurrentClient *client, uint32_t now_us) {
    if (client && client->initialized) {
        const bool prev_gate = current_client_output(client)->gate_enabled;
        snapshot_begin(client);
        prepare_response(client, now_us, CURRENT_DELIVERY_RESULT_EXPIRED, prev_gate);
    }
}

bool current_client_snapshot(const CurrentClient *client,
                             CurrentFeedback *feedback,
                             uint32_t *sequence) {
    if (!client || !client->initialized || !client->direct_feedback || !feedback || !sequence)
        return false;
    for (unsigned attempt = 0u; attempt < 4u; ++attempt) {
        const uint32_t before =
            atomic_load_explicit(&client->snapshot_sequence, memory_order_relaxed);
        atomic_signal_fence(memory_order_acquire);
        if (!before || (before & 1u) || before == *sequence)
            return false;
        *feedback = client->feedback;
        const bool populated = client->direct_sample_populated;
        const bool live = client->direct_sample_live;
        const DriveSample *sample = client->direct_sample;
        if (populated && sample) {
            feedback->response.sample = *sample;
            if (!live) {
                disabled(&feedback->response.sample.output);
                if (feedback->status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
                    feedback->response.sample.output.position_valid = false;
                    feedback->response.sample.output.motor_position_valid = false;
                    feedback->response.sample.output.output_position_valid = false;
                    feedback->response.sample.sdo_revision = 0;
                }
                if (feedback->status != CURRENT_DELIVERY_NO_REFERENCE &&
                    feedback->status != CURRENT_DELIVERY_RECOVERY_REQUIRED)
                    feedback->response.sample.frame.source_faults |= FAULT_TIMING;
            }
        }
        atomic_signal_fence(memory_order_acquire);
        if (atomic_load_explicit(&client->snapshot_sequence, memory_order_relaxed) == before) {
            *sequence = before;
            return true;
        }
    }
    return false;
}

static __attribute__((noinline)) bool step_indirect(CurrentClient *client,
                                                    const DriveFrame *frame,
                                                    uint32_t (*clock_us)(void),
                                                    void (*notify)(void *),
                                                    void *context,
                                                    bool prev_gate) {
    CurrentReference next;
    if (core_exchange_receive_scratch(
            &client->transport->references, &next, sizeof(next), &client->reference_sequence) &&
        next.session == client->session) {
        client->reference = next;
        client->scratch.request.setpoint = next.setpoint;
        client->request_setpoint_ready = true;
        client->have_reference = true;
        if (next.setpoint.reset_sequence != client->reset_sequence && !next.setpoint.enabled) {
            client->reset_sequence = next.setpoint.reset_sequence;
            client->fault_active = false;
            client->overrun_streak = 0u;
        }
    }
    const uint32_t started = clock_us();
    if (!client->have_reference) {
        prepare_response(client, started, CURRENT_DELIVERY_NO_REFERENCE, prev_gate);
        return false;
    }
    CurrentDeliveryStatus status = CURRENT_DELIVERY_READY;
    if ((uint32_t)(started - client->reference.updated_us) > client->reference_timeout_us)
        status = CURRENT_DELIVERY_REFERENCE_EXPIRED;
    else if (client->fault_active)
        status = CURRENT_DELIVERY_RECOVERY_REQUIRED;
    if (!client->request_setpoint_ready) {
        client->scratch.request.setpoint = client->reference.setpoint;
        client->request_setpoint_ready = true;
    }
    client->scratch.request.frame = *frame;
    client->scratch.request.session = client->session;
    client->scratch.request.cycle = client->cycle;
    client->scratch.request.diagnostics_request = client->reference.diagnostics_request;
    client->scratch.request.timebase_revision = client->reference.timebase_revision;
    if (status != CURRENT_DELIVERY_READY) {
        client->scratch.request.setpoint.enabled = false;
        client->request_setpoint_ready = false;
        if (status != CURRENT_DELIVERY_RECOVERY_REQUIRED)
            client->scratch.request.frame.source_faults |= FAULT_TIMING;
    }
    CurrentResponse stack_response;
    CurrentResponse *target = client->execute ? &client->feedback.response : &stack_response;
    bool direct_received = false;
    if (client->execute) {
        direct_received = client->execute(&client->scratch.request, target);
    } else {
        if (!core_exchange_publish(
                &client->transport->requests, &client->scratch.request, sizeof(CurrentRequest))) {
            prepare_response(client, clock_us(), CURRENT_DELIVERY_TIMEOUT, prev_gate);
            return false;
        }
        notify(context);
    }
    for (unsigned poll = 0; poll < 4096; ++poll) {
        const bool received = client->execute
                                  ? direct_received
                                  : core_exchange_receive_scratch(&client->transport->responses,
                                                                  target,
                                                                  sizeof(*target),
                                                                  &client->response_sequence);
        const uint32_t now = clock_us();
        const uint32_t max_overruns = client->max_overruns ? client->max_overruns : 1u;
        if (!received || target->session != client->session || target->cycle != client->cycle) {
            if (client->execute || (uint32_t)(now - frame->now_us) > client->deadline_us) {
                prepare_response(client, now, CURRENT_DELIVERY_TIMEOUT, prev_gate);
                return false;
            }
            continue;
        }
        if (atomic_load_explicit(&client->transport->session, memory_order_acquire) !=
            client->session) {
            prepare_response(client, now, CURRENT_DELIVERY_SESSION_CHANGED, prev_gate);
            return false;
        }
        if ((uint32_t)(now - target->completed_us) >= 0x80000000u) {
            prepare_response(client, now, CURRENT_DELIVERY_RESULT_EXPIRED, prev_gate);
            return false;
        }
        if ((uint32_t)(now - frame->now_us) > client->deadline_us ||
            (uint32_t)(target->completed_us - frame->now_us) > client->deadline_us) {
            if (client->overrun_streak < UINT32_MAX)
                ++client->overrun_streak;
            if (client->overrun_streak >= max_overruns) {
                const CurrentDeliveryStatus late_status =
                    (uint32_t)(now - frame->now_us) > client->deadline_us
                        ? CURRENT_DELIVERY_TIMEOUT
                        : CURRENT_DELIVERY_RESULT_EXPIRED;
                prepare_response(client, now, late_status, prev_gate);
                return false;
            }
        } else {
            client->overrun_streak = 0u;
        }
        if (!client->execute)
            client->feedback.response = stack_response;
        if (target->status != CURRENT_SERVICE_READY)
            status = CURRENT_DELIVERY_WORKER_FAULT;
        prepare_response(client, now, status, prev_gate);
        return status == CURRENT_DELIVERY_READY;
    }
    prepare_response(client, clock_us(), CURRENT_DELIVERY_TIMEOUT, prev_gate);
    return false;
}

PLATFORM_RAMFUNC bool current_client_step(CurrentClient *client,
                                          const DriveFrame *frame,
                                          uint32_t (*clock_us)(void),
                                          void (*notify)(void *),
                                          void *context) {
    if (!client)
        return false;
    if (!client->initialized || !frame || !clock_us || !notify) {
        disabled(&client->feedback.response.sample.output);
        client->direct_sample_live = false;
        client->pending = false;
        return false;
    }
    const bool prev_gate = current_client_output(client)->gate_enabled;
    const CurrentReference *ref = active_reference(client);
    if (client->pending && (ref->setpoint.enabled || prev_gate))
        client->fault_active = true;
    client->cycle++;
    const uint32_t initial_session =
        client->direct_feedback
            ? atomic_load_explicit(&client->transport->session, memory_order_relaxed)
            : atomic_load_explicit(&client->transport->session, memory_order_acquire);
    if (initial_session != client->session) {
        prepare_response(client, clock_us(), CURRENT_DELIVERY_SESSION_CHANGED, prev_gate);
        return false;
    }
    if (!client->direct_step)
        return step_indirect(client, frame, clock_us, notify, context, prev_gate);
    CurrentReference *incoming =
        client->active_slot ? &client->reference : &client->scratch.incoming;
    bool ref_updated = false;
    if (core_exchange_receive_scratch(&client->transport->references,
                                      incoming,
                                      sizeof(*incoming),
                                      &client->reference_sequence) &&
        incoming->session == client->session) {
        client->active_slot ^= 1u;
        client->have_reference = true;
        ref_updated = true;
        if (incoming->setpoint.reset_sequence != client->reset_sequence &&
            !incoming->setpoint.enabled) {
            client->reset_sequence = incoming->setpoint.reset_sequence;
            client->fault_active = false;
            client->overrun_streak = 0u;
        }
    }
    ref = active_reference(client);
    const uint32_t started = frame->now_us;
    if (!client->have_reference) {
        snapshot_begin(client);
        prepare_response(client, started, CURRENT_DELIVERY_NO_REFERENCE, prev_gate);
        return false;
    }
    CurrentDeliveryStatus status = CURRENT_DELIVERY_READY;
    if ((uint32_t)(started - ref->updated_us) > client->reference_timeout_us)
        status = CURRENT_DELIVERY_REFERENCE_EXPIRED;
    else if (client->fault_active)
        status = CURRENT_DELIVERY_RECOVERY_REQUIRED;
    snapshot_begin(client);
    const DriveFrame *effective_frame = frame;
    DriveFrame fault_frame;
    if (status != CURRENT_DELIVERY_READY && status != CURRENT_DELIVERY_RECOVERY_REQUIRED) {
        fault_frame = *frame;
        fault_frame.source_faults |= FAULT_TIMING;
        effective_frame = &fault_frame;
    }
    CurrentResponse *target = &client->feedback.response;
    const bool direct_received = client->direct_step(effective_frame,
                                                     &ref->setpoint,
                                                     client->session,
                                                     client->cycle,
                                                     ref->diagnostics_request,
                                                     ref->timebase_revision,
                                                     status != CURRENT_DELIVERY_READY,
                                                     target,
                                                     !client->direct_feedback,
                                                     ref_updated);
    if (direct_received)
        client->direct_sample_populated = true;
    const uint32_t now = direct_received ? target->completed_us : clock_us();
    const uint32_t max_overruns = client->max_overruns ? client->max_overruns : 1u;
    if (!direct_received || target->session != client->session || target->cycle != client->cycle) {
        prepare_response(client, now, CURRENT_DELIVERY_TIMEOUT, prev_gate);
        return false;
    }
    const uint32_t post_session =
        client->direct_feedback
            ? atomic_load_explicit(&client->transport->session, memory_order_relaxed)
            : atomic_load_explicit(&client->transport->session, memory_order_acquire);
    if (post_session != client->session) {
        prepare_response(client, now, CURRENT_DELIVERY_SESSION_CHANGED, prev_gate);
        return false;
    }
    if ((uint32_t)(now - target->completed_us) >= 0x80000000u) {
        prepare_response(client, now, CURRENT_DELIVERY_RESULT_EXPIRED, prev_gate);
        return false;
    }
    if ((uint32_t)(now - frame->now_us) > client->deadline_us ||
        (uint32_t)(target->completed_us - frame->now_us) > client->deadline_us) {
        if (client->overrun_streak < UINT32_MAX)
            ++client->overrun_streak;
        if (client->overrun_streak >= max_overruns) {
            prepare_response(client, now, CURRENT_DELIVERY_TIMEOUT, prev_gate);
            return false;
        }
    } else {
        client->overrun_streak = 0u;
    }
    if (target->status != CURRENT_SERVICE_READY)
        status = CURRENT_DELIVERY_WORKER_FAULT;
    prepare_response(client, now, status, prev_gate);
    return status == CURRENT_DELIVERY_READY;
}
