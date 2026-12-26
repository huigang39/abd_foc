#include "current_client.h"
#include "fault_bits.h"
#include <assert.h>
#include <string.h>

static CurrentTransport transport;
static uint32_t now_us;
static uint32_t requests;
static uint32_t request_sequence;

typedef enum {
    SUCCESS,
    TIMEOUT,
    WRONG_CYCLE,
    WRONG_SESSION,
    SESSION_SWITCH,
    OVERRUN,
    FUTURE_RESULT,
    NO_RESULT
} Delivery;

static Delivery scenario;

static uint32_t clock_us(void) {
    return now_us;
}

static bool execute(const CurrentRequest *request, CurrentResponse *response) {
    requests++;
    if (scenario == NO_RESULT)
        return false;
    *response = (CurrentResponse){
        .session = request->session + (scenario == WRONG_SESSION),
        .cycle = request->cycle + (scenario == WRONG_CYCLE),
        .completed_us = now_us + (scenario == FUTURE_RESULT),
        .status = scenario == OVERRUN ? CURRENT_SERVICE_OVERRUN : CURRENT_SERVICE_READY,
        .sample.output = {.duty = {.2f, .3f, .4f},
                          .gate_enabled = request->setpoint.enabled,
                          .position_valid = true},
    };
    if (scenario == TIMEOUT)
        now_us += 41;
    if (scenario == SESSION_SWITCH)
        atomic_fetch_add(&transport.session, 1);
    return true;
}

static void notify(void *context) {
    assert(context == &transport);
    CurrentRequest request;
    CurrentResponse response;
    assert(core_exchange_receive_scratch(
        &transport.requests, &request, sizeof(request), &request_sequence));
    if (execute(&request, &response))
        assert(core_exchange_publish(&transport.responses, &response, sizeof(response)));
}

static void check_disabled(const CurrentClient *client) {
    const DriveOutput *output = &client->feedback.response.sample.output;
    assert(!output->gate_enabled && !output->short_circuit);
    for (unsigned i = 0; i < 3; ++i)
        assert(output->duty[i] == .5f);
}

static void check_delivery(bool direct, Delivery mode) {
    now_us = UINT32_MAX - 20u;
    requests = request_sequence = 0;
    current_transport_init(&transport, 7);
    CurrentClient client;
    assert(current_client_init(&client, &transport, 40, 2000));
    client.execute = direct ? execute : NULL;
    DriveFrame frame = {.now_us = now_us};
    assert(!current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(client.feedback.status == CURRENT_DELIVERY_NO_REFERENCE);
    check_disabled(&client);
    assert(current_client_commit(&client, now_us));
    CurrentReference ref = {.session = 7, .updated_us = now_us, .setpoint.enabled = true};
    assert(core_exchange_publish(&transport.references, &ref, sizeof(ref)));
    scenario = SUCCESS;
    assert(current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(client.feedback.response.sample.output.gate_enabled);
    assert(current_client_commit(&client, now_us));
    assert(!current_client_commit(&client, now_us));
    CurrentFeedback feedback;
    uint32_t sequence = 0;
    assert(core_exchange_receive(&transport.feedback, &feedback, sizeof(feedback), &sequence));
    assert(feedback.response.sample.output.duty[1] == .3f);
    scenario = mode;
    frame.now_us = ++now_us;
    assert(!current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(requests == 2 && client.fault_active);
    check_disabled(&client);
    assert(client.feedback.delivery_faults & FAULT_TIMING);
    if (mode == SESSION_SWITCH) {
        assert(client.feedback.status == CURRENT_DELIVERY_SESSION_CHANGED);
        assert(!current_client_commit(&client, now_us));
        assert(!core_exchange_receive(&transport.feedback, &feedback, sizeof(feedback), &sequence));
        return;
    }
    const CurrentDeliveryStatus expected = mode == OVERRUN         ? CURRENT_DELIVERY_WORKER_FAULT
                                           : mode == FUTURE_RESULT ? CURRENT_DELIVERY_RESULT_EXPIRED
                                                                   : CURRENT_DELIVERY_TIMEOUT;
    assert(client.feedback.status == expected);
    assert(current_client_commit(&client, now_us));
    assert(core_exchange_receive(&transport.feedback, &feedback, sizeof(feedback), &sequence));
    assert(!feedback.response.sample.output.gate_enabled &&
           !feedback.response.sample.output.position_valid);
    scenario = SUCCESS;
    frame.now_us = ++now_us;
    assert(!current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(client.feedback.status == CURRENT_DELIVERY_RECOVERY_REQUIRED);
    check_disabled(&client);
    assert(current_client_commit(&client, now_us));
    ref.setpoint.reset_sequence = 1;
    ref.setpoint.enabled = false;
    assert(core_exchange_publish(&transport.references, &ref, sizeof(ref)));
    assert(current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(!client.fault_active && !client.feedback.response.sample.output.gate_enabled);
    assert(current_client_commit(&client, now_us));
    ref.setpoint.enabled = true;
    assert(core_exchange_publish(&transport.references, &ref, sizeof(ref)));
    assert(current_client_step(&client, &frame, clock_us, notify, &transport));
    current_client_stop(&client, now_us);
    check_disabled(&client);
    assert(client.fault_active && current_client_commit(&client, now_us));
}

static void check_exchange(void) {
    CoreExchange exchange;
    core_exchange_init(&exchange);
    uint32_t sequence = 0;
    unsigned char input[CORE_EXCHANGE_WORDS * sizeof(uint32_t) + 2];
    unsigned char output[sizeof(input)];
    for (size_t i = 0; i < sizeof(input); ++i)
        input[i] = (unsigned char)(i * 3 + 7);
    assert(!core_exchange_publish(&exchange, input, sizeof(input)));
    assert(!core_exchange_receive_scratch(&exchange, output, 0, &sequence));
    for (size_t n = 1; n <= sizeof(input) - 2; ++n) {
        memset(output, 0xaa, sizeof(output));
        assert(core_exchange_publish(&exchange, input + 1, n));
        assert(!core_exchange_receive_scratch(&exchange, output + 1, n + 1, &sequence));
        assert(core_exchange_receive_scratch(&exchange, output + 1, n, &sequence));
        assert(output[0] == 0xaa && output[n + 1] == 0xaa);
        assert(memcmp(input + 1, output + 1, n) == 0);
        assert(!core_exchange_receive_scratch(&exchange, output, n, &sequence));
        assert(core_exchange_publish(&exchange, input + 1, n));
        assert(core_exchange_receive(&exchange, output + 1, n, &sequence));
        assert(memcmp(input + 1, output + 1, n) == 0);
    }
    atomic_store(&exchange.sequence, UINT32_MAX);
    assert(!core_exchange_publish(&exchange, input, 1));
    assert(!core_exchange_receive_scratch(&exchange, output, 1, &sequence));
    core_exchange_recover(&exchange);
    assert(!core_exchange_receive(&exchange, output, 1, &sequence));
    assert(core_exchange_publish(&exchange, input, 1));
    assert(core_exchange_receive(&exchange, output, 1, &sequence) && sequence == 4);
}

static DriveSample direct_sample;

static bool execute_direct(const DriveFrame *frame,
                           const DriveSetpoint *setpoint,
                           uint32_t session,
                           uint32_t cycle,
                           uint32_t diagnostics_request,
                           uint32_t timebase_revision,
                           bool force_disable,
                           CurrentResponse *response,
                           bool copy_sample,
                           bool ref_updated) {
    (void)diagnostics_request;
    (void)timebase_revision;
    (void)ref_updated;
    requests++;
    if (scenario == NO_RESULT)
        return false;
    direct_sample = (DriveSample){.frame = *frame,
                                  .output = {.duty = {.2f, .3f, .4f},
                                             .gate_enabled = !force_disable && setpoint->enabled,
                                             .position_valid = true},
                                  .reset_sequence = setpoint->reset_sequence};
    response->session = session + (scenario == WRONG_SESSION);
    response->cycle = cycle + (scenario == WRONG_CYCLE);
    response->completed_us = now_us + (scenario == FUTURE_RESULT);
    response->status = scenario == OVERRUN ? CURRENT_SERVICE_OVERRUN : CURRENT_SERVICE_READY;
    if (copy_sample)
        response->sample = direct_sample;
    if (scenario == TIMEOUT)
        response->completed_us = now_us + 41;
    if (scenario == SESSION_SWITCH)
        atomic_fetch_add(&transport.session, 1);
    return true;
}

static void check_direct_snapshot(void) {
    now_us = 1000u;
    requests = 0u;
    scenario = SUCCESS;
    direct_sample = (DriveSample){0};
    current_transport_init(&transport, 9u);
    CurrentClient client;
    assert(current_client_init(&client, &transport, 40u, 2000u));
    client.direct_step = execute_direct;
    client.direct_sample = &direct_sample;
    client.direct_feedback = true;
    DriveFrame frame = {.now_us = now_us};
    assert(!current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(client.feedback.status == CURRENT_DELIVERY_NO_REFERENCE);
    assert(current_client_commit(&client, now_us));
    CurrentFeedback snap = {0};
    uint32_t snap_seq = 0u;
    assert(current_client_snapshot(&client, &snap, &snap_seq));
    assert(snap.status == CURRENT_DELIVERY_NO_REFERENCE &&
           !snap.response.sample.output.gate_enabled);
    assert(!current_client_snapshot(&client, &snap, &snap_seq));

    CurrentReference ref = {.session = 9u, .updated_us = now_us, .setpoint.enabled = true};
    assert(core_exchange_publish(&transport.references, &ref, sizeof(ref)));
    frame.now_us = ++now_us;
    assert(current_client_step(&client, &frame, clock_us, notify, &transport));
    assert(current_client_output(&client)->gate_enabled);
    assert(current_client_output(&client)->duty[1] == .3f);
    assert(current_client_commit(&client, now_us));
    uint32_t fb_seq = 0u;
    assert(!core_exchange_receive(&transport.feedback, &snap, sizeof(snap), &fb_seq));
    assert(current_client_snapshot(&client, &snap, &snap_seq));
    assert(snap.status == CURRENT_DELIVERY_READY && snap.response.sample.output.gate_enabled);
    assert(snap.response.sample.output.duty[1] == .3f);

    frame.now_us = ++now_us;
    assert(current_client_step(&client, &frame, clock_us, notify, &transport));
    current_client_stop(&client, now_us);
    assert(!current_client_output(&client)->gate_enabled);
    assert(client.fault_active && current_client_commit(&client, now_us));
    assert(current_client_snapshot(&client, &snap, &snap_seq));
    assert(snap.status == CURRENT_DELIVERY_RESULT_EXPIRED &&
           !snap.response.sample.output.gate_enabled &&
           (snap.response.sample.frame.source_faults & FAULT_TIMING));
}

int main(void) {
    check_exchange();
    check_direct_snapshot();
    for (Delivery scenario_id = TIMEOUT; scenario_id <= NO_RESULT; scenario_id++) {
        check_delivery(true, scenario_id);
        check_delivery(false, scenario_id);
    }
    return 0;
}
