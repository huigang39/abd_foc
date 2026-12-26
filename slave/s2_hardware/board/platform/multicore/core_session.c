#include "core_session.h"
#include <string.h>

enum {
    STATUS_RESTART,
    STATUS_BUSY,
    STATUS_READY,
    STATUS_FAILED
};

_Static_assert(sizeof(CoreSessionCommand) == 60u, "core session command ABI");
_Static_assert(sizeof(CoreSessionStatus) == 20u, "core session status ABI");

static bool valid_config(const CoreSessionConfig *config, unsigned core) {
    if (!config || core >= CORE_SESSION_CORES || !(config->participants & (1u << core)) ||
        (config->participants & ~3u) || !config->heartbeat_period_us ||
        config->heartbeat_period_us >= config->heartbeat_timeout_us ||
        config->heartbeat_timeout_us >= 0x80000000u ||
        config->startup_timeout_us < config->heartbeat_timeout_us ||
        config->startup_timeout_us >= 0x80000000u)
        return false;
    uint32_t roles = 0;
    for (unsigned i = 0; i < CORE_SESSION_CORES; ++i) {
        if (config->roles[i] & (~15u | roles))
            return false;
        if (!(config->participants & (1u << i)) && config->roles[i])
            return false;
        roles |= config->roles[i];
    }
    return (roles & 7u) == 7u;
}

static bool publish_status(CoreSession *node, uint32_t now_us) {
    node->status.updated_us = now_us;
    node->published_us = now_us;
    return core_exchange_publish(
        &node->transport->status[node->core], &node->status, sizeof(node->status));
}

static bool publish_command(CoreSession *node,
                            CoreSessionEvent event,
                            CoreSessionError error,
                            uint32_t now_us) {
    CoreSessionCommand command = {.abi = CORE_SESSION_ABI,
                                  .participants = node->config.participants,
                                  .session = node->session,
                                  .event = event,
                                  .error = error};
    memcpy(command.identity, node->config.identity, sizeof(command.identity));
    memcpy(command.roles, node->config.roles, sizeof(command.roles));
    if (!core_exchange_publish(&node->transport->command, &command, sizeof(command)))
        return false;
    node->coordinator_sequence =
        atomic_load_explicit(&node->transport->command.sequence, memory_order_acquire);
    node->released_us = now_us;
    node->confirmed = false;
    return true;
}

bool core_session_start(CoreSession *node,
                        CoreSessionTransport *transport,
                        const CoreSessionConfig *config,
                        unsigned core,
                        bool coordinator,
                        uint32_t initial_session,
                        uint32_t now_us) {
    if (!node)
        return false;
    memset(node, 0, sizeof(*node));
    if (!transport || !valid_config(config, core) || (coordinator && !initial_session) ||
        (!coordinator && config->participants != 3u))
        return false;
    node->transport = transport;
    node->config = *config;
    node->core = core;
    node->coordinator = coordinator;
    node->session = initial_session;
    node->released_us = now_us;
    node->initialized = true;
    core_exchange_recover(&transport->status[core]);
    node->status.state = STATUS_RESTART;
    publish_status(node, now_us);
    if (coordinator) {
        core_exchange_recover(&transport->command);
        return publish_command(node, CORE_SESSION_QUIESCE, CORE_SESSION_OK, now_us);
    }
    return true;
}

bool core_session_restart(CoreSession *node, uint32_t now_us) {
    if (!node || !node->initialized || !node->coordinator)
        return false;
    node->session++;
    if (!node->session)
        node->session = 1;
    return publish_command(node, CORE_SESSION_QUIESCE, CORE_SESSION_OK, now_us);
}

static void coordinate(CoreSession *node, uint32_t now_us) {
    if (!node->coordinator || node->command_sequence != node->coordinator_sequence ||
        node->command.event == CORE_SESSION_STOP)
        return;
    bool ready = true;
    for (unsigned i = 0; i < CORE_SESSION_CORES; ++i) {
        if (!(node->config.participants & (1u << i)))
            continue;
        CoreSessionStatus status;
        const bool changed = core_exchange_receive(
            &node->transport->status[i], &status, sizeof(status), &node->peer_sequences[i]);
        if (changed) {
            node->peers[i] = status;
            if (status.state == STATUS_RESTART && node->command.event != CORE_SESSION_QUIESCE) {
                core_session_restart(node, now_us);
                return;
            }
        }
        const CoreSessionStatus *peer = &node->peers[i];
        if (peer->state == STATUS_FAILED && peer->command_sequence == node->coordinator_sequence) {
            publish_command(node, CORE_SESSION_STOP, CORE_SESSION_PEER_FAILED, now_us);
            return;
        }
        if (peer->command_sequence != node->coordinator_sequence ||
            peer->session != node->session || peer->state != STATUS_READY)
            ready = false;
        if (i != node->core && node->confirmed &&
            (uint32_t)(now_us - peer->updated_us) > node->config.heartbeat_timeout_us) {
            publish_command(node, CORE_SESSION_STOP, CORE_SESSION_HEARTBEAT_TIMEOUT, now_us);
            return;
        }
    }
    if (ready) {
        if (node->command.event == CORE_SESSION_RUN)
            node->confirmed = true;
        else
            publish_command(
                node, (CoreSessionEvent)(node->command.event + 1u), CORE_SESSION_OK, now_us);
    } else if (!node->confirmed &&
               (uint32_t)(now_us - node->released_us) > node->config.startup_timeout_us) {
        publish_command(node, CORE_SESSION_STOP, CORE_SESSION_STARTUP_TIMEOUT, now_us);
    }
}

static CoreSessionEvent fail(CoreSession *node, CoreSessionError error, uint32_t now_us) {
    node->error = error;
    node->status.error = error;
    node->status.state = STATUS_FAILED;
    node->pending = CORE_SESSION_STOP;
    node->stop_pending = false;
    publish_status(node, now_us);
    return CORE_SESSION_STOP;
}

CoreSessionEvent core_session_poll(CoreSession *node, uint32_t now_us) {
    if (!node || !node->initialized)
        return CORE_SESSION_IDLE;
    if (node->stop_pending)
        return fail(node, node->error, now_us);
    coordinate(node, now_us);
    CoreSessionCommand command;
    if (core_exchange_receive(
            &node->transport->command, &command, sizeof(command), &node->command_sequence)) {
        node->status.command_sequence = node->command_sequence;
        node->status.session = command.session;
        if (command.abi != CORE_SESSION_ABI || !command.session ||
            command.participants != node->config.participants ||
            memcmp(command.roles, node->config.roles, sizeof(command.roles)) ||
            memcmp(command.identity, node->config.identity, sizeof(command.identity)))
            return fail(node, CORE_SESSION_CONFIGURATION, now_us);
        if (command.event < CORE_SESSION_QUIESCE || command.event > CORE_SESSION_STOP ||
            command.error > CORE_SESSION_PROTOCOL ||
            (command.event != CORE_SESSION_STOP && command.error != CORE_SESSION_OK))
            return fail(node, CORE_SESSION_PROTOCOL, now_us);
        if (command.event != CORE_SESSION_QUIESCE && command.event != CORE_SESSION_STOP &&
            (node->command.session != command.session ||
             node->acknowledged_event + 1u != command.event)) {
            node->status.state = STATUS_RESTART;
            node->status.error = CORE_SESSION_PROTOCOL;
            node->pending = CORE_SESSION_STOP;
            node->error = CORE_SESSION_PROTOCOL;
            publish_status(node, now_us);
            return CORE_SESSION_STOP;
        }
        node->command = command;
        node->session = command.session;
        node->pending = (CoreSessionEvent)command.event;
        node->status.state = STATUS_BUSY;
        node->status.error = command.error;
        node->released_us = now_us;
        node->error = (CoreSessionError)command.error;
        if (command.event == CORE_SESSION_QUIESCE)
            node->acknowledged_event = CORE_SESSION_IDLE;
        publish_status(node, now_us);
        return node->pending;
    }
    if (!node->coordinator && node->error == CORE_SESSION_OK &&
        node->command.event != CORE_SESSION_STOP && !core_session_running(node) &&
        (uint32_t)(now_us - node->released_us) > node->config.startup_timeout_us)
        return fail(node, CORE_SESSION_STARTUP_TIMEOUT, now_us);
    if (!node->coordinator && core_session_running(node)) {
        const unsigned peer = node->core ^ 1u;
        CoreSessionStatus status;
        if (core_exchange_receive(&node->transport->status[peer],
                                  &status,
                                  sizeof(status),
                                  &node->peer_sequences[peer]) &&
            status.command_sequence == node->command_sequence && status.session == node->session) {
            node->peers[peer] = status;
            node->released_us = status.updated_us;
            if (status.state == STATUS_FAILED)
                return fail(node, CORE_SESSION_PEER_FAILED, now_us);
        }
        if ((uint32_t)(now_us - node->released_us) > node->config.heartbeat_timeout_us)
            return fail(node, CORE_SESSION_HEARTBEAT_TIMEOUT, now_us);
    }
    if ((uint32_t)(now_us - node->published_us) >= node->config.heartbeat_period_us)
        publish_status(node, now_us);
    return CORE_SESSION_IDLE;
}

bool core_session_acknowledge(CoreSession *node, uint32_t now_us, bool success) {
    if (!node || !node->initialized || node->pending == CORE_SESSION_IDLE)
        return false;
    const CoreSessionEvent event = node->pending;
    node->pending = CORE_SESSION_IDLE;
    if (!success) {
        node->status.state = STATUS_FAILED;
        node->status.error = CORE_SESSION_INITIALIZATION_FAILED;
        node->error = CORE_SESSION_INITIALIZATION_FAILED;
        node->stop_pending = true;
    } else {
        node->acknowledged_event = event;
        if (node->status.state != STATUS_FAILED && node->status.state != STATUS_RESTART)
            node->status.state = STATUS_READY;
    }
    return publish_status(node, now_us);
}

bool core_session_running(const CoreSession *node) {
    return node && node->initialized && node->pending == CORE_SESSION_IDLE &&
           node->command.event == CORE_SESSION_RUN &&
           node->acknowledged_event == CORE_SESSION_RUN && node->error == CORE_SESSION_OK;
}

bool core_session_resume(CoreSession *node, uint32_t now_us) {
    if (!core_session_running(node))
        return false;
    CoreSessionCommand command;
    uint32_t sequence = node->command_sequence;
    if (core_exchange_receive(&node->transport->command, &command, sizeof(command), &sequence))
        return false;
    for (unsigned core = 0; core < CORE_SESSION_CORES; ++core) {
        if (!(node->config.participants & (1u << core)))
            continue;
        CoreSessionStatus status;
        if (core_exchange_receive(&node->transport->status[core],
                                  &status,
                                  sizeof(status),
                                  &node->peer_sequences[core]))
            node->peers[core] = status;
        CoreSessionStatus *peer = &node->peers[core];
        if (peer->command_sequence != node->command_sequence || peer->session != node->session ||
            peer->state != STATUS_READY || peer->error != CORE_SESSION_OK)
            return false;
        peer->updated_us = now_us;
    }
    node->released_us = now_us;
    return publish_status(node, now_us);
}

void core_session_abort(CoreSession *node, CoreSessionError error, uint32_t now_us) {
    if (!node || !node->initialized)
        return;
    if (error == CORE_SESSION_OK || error > CORE_SESSION_PROTOCOL)
        error = CORE_SESSION_PROTOCOL;
    (void)fail(node, error, now_us);
}
