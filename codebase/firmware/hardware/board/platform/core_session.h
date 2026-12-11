#ifndef ABD_HARDWARE_BOARD_PLATFORM_CORE_SESSION_H
#define ABD_HARDWARE_BOARD_PLATFORM_CORE_SESSION_H

#include "core_exchange.h"

#define CORE_SESSION_CORES 2u
#define CORE_SESSION_ABI 1u

enum {
    CORE_LAYER_HARDWARE = 1u,
    CORE_LAYER_ALGORITHM = 2u,
    CORE_LAYER_APPLICATION = 4u,
    CORE_LAYER_COMMUNICATION = 8u
};

typedef enum {
    CORE_SESSION_IDLE,
    CORE_SESSION_QUIESCE,
    CORE_SESSION_RESET,
    CORE_SESSION_INITIALIZE,
    CORE_SESSION_START,
    CORE_SESSION_RUN,
    CORE_SESSION_STOP
} CoreSessionEvent;

typedef enum {
    CORE_SESSION_OK,
    CORE_SESSION_CONFIGURATION,
    CORE_SESSION_STARTUP_TIMEOUT,
    CORE_SESSION_HEARTBEAT_TIMEOUT,
    CORE_SESSION_INITIALIZATION_FAILED,
    CORE_SESSION_PEER_FAILED,
    CORE_SESSION_PROTOCOL
} CoreSessionError;

typedef struct {
    uint8_t identity[32];
    uint32_t participants, roles[CORE_SESSION_CORES];
    uint32_t startup_timeout_us, heartbeat_period_us, heartbeat_timeout_us;
} CoreSessionConfig;

typedef struct {
    uint8_t identity[32];
    uint32_t abi, participants, roles[CORE_SESSION_CORES];
    uint32_t session, event, error;
} CoreSessionCommand;

typedef struct {
    uint32_t command_sequence, session, state, updated_us, error;
} CoreSessionStatus;

typedef struct {
    CoreExchange command, status[CORE_SESSION_CORES];
} CoreSessionTransport;

typedef struct {
    CoreSessionTransport *transport;
    CoreSessionConfig config;
    CoreSessionCommand command;
    CoreSessionStatus status, peers[CORE_SESSION_CORES];
    uint32_t command_sequence, coordinator_sequence, peer_sequences[CORE_SESSION_CORES];
    uint32_t session, released_us, published_us, acknowledged_event;
    unsigned core;
    CoreSessionEvent pending;
    CoreSessionError error;
    bool coordinator, initialized, confirmed, stop_pending;
} CoreSession;

bool core_session_start(CoreSession *node,
                        CoreSessionTransport *transport,
                        const CoreSessionConfig *config,
                        unsigned core,
                        bool coordinator,
                        uint32_t initial_session,
                        uint32_t now_us);
bool core_session_restart(CoreSession *node, uint32_t now_us);
CoreSessionEvent core_session_poll(CoreSession *node, uint32_t now_us);
bool core_session_acknowledge(CoreSession *node, uint32_t now_us, bool success);
bool core_session_running(const CoreSession *node);
bool core_session_resume(CoreSession *node, uint32_t now_us);
void core_session_abort(CoreSession *node, CoreSessionError error, uint32_t now_us);

#endif
