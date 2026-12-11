#ifndef ABD_HARDWARE_BOARD_PLATFORM_CORE_CALL_H
#define ABD_HARDWARE_BOARD_PLATFORM_CORE_CALL_H

#include "core_exchange.h"

#define CORE_CALL_WORDS 224u

typedef enum {
    CORE_CALL_OK,
    CORE_CALL_INVALID,
    CORE_CALL_TIMEOUT,
    CORE_CALL_REJECTED,
    CORE_CALL_SESSION_CHANGED
} CoreCallStatus;

typedef struct {
    uint32_t session, token, operation, issued_us, deadline_us, bytes;
    uint32_t data[CORE_CALL_WORDS];
} CoreCallRequest;

typedef struct {
    uint32_t session, token, operation, completed_us, status, bytes;
    uint32_t data[CORE_CALL_WORDS];
} CoreCallResponse;

typedef struct {
    atomic_uint_least32_t session;
    CoreExchange requests, responses;
} CoreCallTransport;

typedef bool (*CoreCallHandler)(void *context,
                                uint32_t operation,
                                const void *input,
                                size_t input_bytes,
                                void *output,
                                size_t *output_bytes);

typedef struct {
    CoreCallTransport *transport;
    uint32_t session, token, sequence, deadline_us;
    uint32_t (*clock_us)(void);
    void (*notify)(void *context);
    void *context;
    bool busy;
} CoreCallClient;

typedef struct {
    CoreCallTransport *transport;
    uint32_t session, token, sequence, deadline_us;
    uint32_t (*clock_us)(void);
    CoreCallHandler handler;
    void *context;
    bool busy, have_token;
} CoreCallService;

void core_call_transport_init(CoreCallTransport *transport, uint32_t session);
bool core_call_client_init(CoreCallClient *client,
                           CoreCallTransport *transport,
                           uint32_t deadline_us,
                           uint32_t (*clock_us)(void),
                           void (*notify)(void *context),
                           void *context);
CoreCallStatus core_call_invoke(CoreCallClient *client,
                                uint32_t operation,
                                const void *input,
                                size_t input_bytes,
                                void *output,
                                size_t output_bytes);
bool core_call_service_init(CoreCallService *service,
                            CoreCallTransport *transport,
                            uint32_t deadline_us,
                            uint32_t (*clock_us)(void),
                            CoreCallHandler handler,
                            void *context);
bool core_call_service_poll(CoreCallService *service);

#endif
