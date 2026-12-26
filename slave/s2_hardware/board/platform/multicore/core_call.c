#include "core_call.h"
#include <string.h>

_Static_assert(sizeof(CoreCallRequest) <= CORE_EXCHANGE_WORDS * 4u, "call request capacity");
_Static_assert(sizeof(CoreCallResponse) <= CORE_EXCHANGE_WORDS * 4u, "call response capacity");

void core_call_transport_init(CoreCallTransport *transport, uint32_t session) {
    atomic_init(&transport->session, 0);
    core_exchange_init(&transport->requests);
    core_exchange_init(&transport->responses);
    atomic_store_explicit(&transport->session, session, memory_order_release);
}

bool core_call_client_init(CoreCallClient *client,
                           CoreCallTransport *transport,
                           uint32_t deadline_us,
                           uint32_t (*clock_us)(void),
                           void (*notify)(void *context),
                           void *context) {
    if (!client)
        return false;
    *client = (CoreCallClient){0};
    if (!transport || !clock_us || !deadline_us || deadline_us >= 0x80000000u)
        return false;
    const uint32_t session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!session)
        return false;
    *client = (CoreCallClient){.transport = transport,
                               .session = session,
                               .deadline_us = deadline_us,
                               .clock_us = clock_us,
                               .notify = notify,
                               .context = context};
    return true;
}

static CoreCallStatus invoke(CoreCallClient *client,
                             uint32_t operation,
                             const void *input,
                             size_t input_bytes,
                             void *output,
                             size_t output_bytes) {
    if (atomic_load_explicit(&client->transport->session, memory_order_acquire) != client->session)
        return CORE_CALL_SESSION_CHANGED;
    if (!++client->token)
        ++client->token;
    CoreCallRequest request = {.session = client->session,
                               .token = client->token,
                               .operation = operation,
                               .issued_us = client->clock_us(),
                               .deadline_us = client->deadline_us,
                               .bytes = (uint32_t)input_bytes};
    memcpy(request.data, input, input_bytes);
    const size_t req_bytes = offsetof(CoreCallRequest, data) + input_bytes;
    if (!core_exchange_publish(&client->transport->requests, &request, req_bytes))
        return CORE_CALL_REJECTED;
    if (client->notify)
        client->notify(client->context);
    for (unsigned attempt = 0; attempt < 16384; ++attempt) {
        CoreCallResponse response;
        size_t resp_bytes = 0u;
        const bool received = core_exchange_receive_upto(&client->transport->responses,
                                                         &response,
                                                         sizeof(response),
                                                         &resp_bytes,
                                                         &client->sequence);
        const uint32_t now = client->clock_us();
        if (atomic_load_explicit(&client->transport->session, memory_order_acquire) !=
            client->session)
            return CORE_CALL_SESSION_CHANGED;
        if ((uint32_t)(now - request.issued_us) > client->deadline_us)
            return CORE_CALL_TIMEOUT;
        if (!received || resp_bytes < offsetof(CoreCallResponse, data) ||
            response.session != client->session || response.token != client->token ||
            response.operation != operation)
            continue;
        if ((uint32_t)(now - response.completed_us) >= 0x80000000u ||
            (uint32_t)(response.completed_us - request.issued_us) > client->deadline_us)
            return CORE_CALL_TIMEOUT;
        if (response.status != CORE_CALL_OK)
            return response.status == CORE_CALL_TIMEOUT ? CORE_CALL_TIMEOUT : CORE_CALL_REJECTED;
        if (response.bytes != output_bytes ||
            resp_bytes < offsetof(CoreCallResponse, data) + output_bytes)
            return CORE_CALL_REJECTED;
        memcpy(output, response.data, output_bytes);
        return CORE_CALL_OK;
    }
    return CORE_CALL_TIMEOUT;
}

CoreCallStatus core_call_invoke(CoreCallClient *client,
                                uint32_t operation,
                                const void *input,
                                size_t input_bytes,
                                void *output,
                                size_t output_bytes) {
    if (!client || !client->transport || client->busy || !operation || !input || !input_bytes ||
        input_bytes > CORE_CALL_WORDS * 4u || !output || !output_bytes ||
        output_bytes > CORE_CALL_WORDS * 4u)
        return CORE_CALL_INVALID;
    client->busy = true;
    const CoreCallStatus status =
        invoke(client, operation, input, input_bytes, output, output_bytes);
    client->busy = false;
    return status;
}

bool core_call_service_init(CoreCallService *service,
                            CoreCallTransport *transport,
                            uint32_t deadline_us,
                            uint32_t (*clock_us)(void),
                            CoreCallHandler handler,
                            void *context) {
    if (!service)
        return false;
    *service = (CoreCallService){0};
    if (!transport || !clock_us || !handler || !deadline_us || deadline_us >= 0x80000000u)
        return false;
    const uint32_t session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!session)
        return false;
    *service = (CoreCallService){.transport = transport,
                                 .session = session,
                                 .deadline_us = deadline_us,
                                 .clock_us = clock_us,
                                 .handler = handler,
                                 .context = context};
    return true;
}

bool core_call_service_poll(CoreCallService *service) {
    if (!service || !service->transport || service->busy ||
        atomic_load_explicit(&service->transport->session, memory_order_acquire) !=
            service->session)
        return false;
    CoreCallRequest request;
    size_t req_bytes = 0u;
    if (!core_exchange_receive_upto(&service->transport->requests,
                                    &request,
                                    sizeof(request),
                                    &req_bytes,
                                    &service->sequence) ||
        req_bytes < offsetof(CoreCallRequest, data) || request.session != service->session ||
        !request.token ||
        (service->have_token && (uint32_t)(request.token - service->token) >= 0x80000000u) ||
        (service->have_token && request.token == service->token))
        return false;
    service->token = request.token;
    service->have_token = true;
    service->busy = true;
    CoreCallResponse response = {.session = request.session,
                                 .token = request.token,
                                 .operation = request.operation,
                                 .status = CORE_CALL_REJECTED};
    const uint32_t started = service->clock_us();
    if (request.operation && request.bytes && request.bytes <= sizeof(request.data) &&
        req_bytes >= offsetof(CoreCallRequest, data) + request.bytes && request.deadline_us &&
        request.deadline_us <= service->deadline_us) {
        if ((uint32_t)(started - request.issued_us) > request.deadline_us) {
            response.status = CORE_CALL_TIMEOUT;
        } else {
            size_t bytes = sizeof(response.data);
            if (service->handler(service->context,
                                 request.operation,
                                 request.data,
                                 request.bytes,
                                 response.data,
                                 &bytes) &&
                bytes && bytes <= sizeof(response.data)) {
                response.bytes = (uint32_t)bytes;
                response.status = CORE_CALL_OK;
            }
        }
    }
    response.completed_us = service->clock_us();
    if ((uint32_t)(response.completed_us - request.issued_us) > request.deadline_us)
        response.status = CORE_CALL_TIMEOUT;
    const size_t resp_bytes = offsetof(CoreCallResponse, data) +
                              (response.status == CORE_CALL_OK ? (size_t)response.bytes : 0u);
    const bool valid = atomic_load_explicit(&service->transport->session, memory_order_acquire) ==
                       service->session;
    const bool published =
        valid && core_exchange_publish(&service->transport->responses, &response, resp_bytes);
    service->busy = false;
    return published;
}
