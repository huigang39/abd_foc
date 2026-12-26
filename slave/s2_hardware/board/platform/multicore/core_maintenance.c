#include "core_maintenance.h"
#include <string.h>

_Static_assert(sizeof(CoreMaintenanceTransport) == 40, "maintenance transport ABI");
_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "maintenance requires lock-free words");

void core_maintenance_transport_init(CoreMaintenanceTransport *transport, uint32_t session) {
    atomic_init(&transport->session, 0);
    atomic_init(&transport->token, 0);
    atomic_init(&transport->phase, CORE_MAINTENANCE_IDLE);
    atomic_init(&transport->deadline_us, 0);
    for (unsigned core = 0; core < 2; ++core) {
        atomic_init(&transport->ack_token[core], 0);
        atomic_init(&transport->ack_phase[core], CORE_MAINTENANCE_IDLE);
        atomic_init(&transport->fault[core], 0);
    }
    atomic_store_explicit(&transport->session, session, memory_order_release);
}

bool core_maintenance_init(CoreMaintenance *maintenance,
                           CoreMaintenanceTransport *transport,
                           unsigned core,
                           unsigned owner,
                           unsigned participants,
                           uint32_t session,
                           uint32_t acquire_timeout_us,
                           uint32_t maximum_hold_us,
                           const CoreMaintenanceOps *ops) {
    if (!maintenance)
        return false;
    memset(maintenance, 0, sizeof(*maintenance));
    if (!transport || core > 1 || owner > 1 || !participants || participants > 3 ||
        !(participants & (1u << core)) || !(participants & (1u << owner)) || !session ||
        !acquire_timeout_us || maximum_hold_us < acquire_timeout_us ||
        maximum_hold_us >= 0x80000000u || !ops || !ops->pause || !ops->prepare_resume ||
        !ops->resume || (core != owner && !ops->park) ||
        atomic_load_explicit(&transport->session, memory_order_acquire) != session ||
        atomic_load_explicit(&transport->phase, memory_order_acquire) != CORE_MAINTENANCE_IDLE)
        return false;
    maintenance->transport = transport;
    maintenance->ops = *ops;
    maintenance->core = core;
    maintenance->owner = owner;
    maintenance->participants = participants;
    maintenance->session = session;
    maintenance->acquire_timeout_us = acquire_timeout_us;
    maintenance->maximum_hold_us = maximum_hold_us;
    maintenance->initialized = true;
    return true;
}

static CoreMaintenanceResult fail(CoreMaintenance *maintenance) {
    if (maintenance->state != CORE_MAINTENANCE_FAULT) {
        (void)maintenance->ops.pause(maintenance->ops.context);
        atomic_store_explicit(
            &maintenance->transport->fault[maintenance->core], 1, memory_order_release);
        maintenance->state = CORE_MAINTENANCE_FAULT;
    }
    return CORE_MAINTENANCE_FAILED;
}

static bool valid(CoreMaintenance *maintenance) {
    const CoreMaintenanceTransport *transport = maintenance->transport;
    if (atomic_load_explicit(&transport->session, memory_order_acquire) != maintenance->session)
        return false;
    for (unsigned core = 0; core < 2; ++core)
        if ((maintenance->participants & (1u << core)) &&
            atomic_load_explicit(&transport->fault[core], memory_order_acquire))
            return false;
    return true;
}

static bool acknowledged(CoreMaintenance *maintenance, CoreMaintenancePhase phase) {
    const CoreMaintenanceTransport *transport = maintenance->transport;
    for (unsigned core = 0; core < 2; ++core) {
        if (!(maintenance->participants & (1u << core)))
            continue;
        const uint32_t actual =
            atomic_load_explicit(&transport->ack_phase[core], memory_order_acquire);
        if ((actual != phase &&
             !(phase == CORE_MAINTENANCE_RESUME && actual == CORE_MAINTENANCE_IDLE)) ||
            atomic_load_explicit(&transport->ack_token[core], memory_order_acquire) !=
                maintenance->token)
            return false;
    }
    return true;
}

int core_maintenance_acquire(CoreMaintenance *maintenance, uint32_t now_us) {
    if (!maintenance || !maintenance->initialized || maintenance->core != maintenance->owner)
        return -1;
    if (!valid(maintenance) || maintenance->state == CORE_MAINTENANCE_FAULT) {
        fail(maintenance);
        return -1;
    }
    CoreMaintenanceTransport *transport = maintenance->transport;
    if (maintenance->state == CORE_MAINTENANCE_IDLE) {
        maintenance->token = atomic_load_explicit(&transport->token, memory_order_acquire);
        if (maintenance->token && !acknowledged(maintenance, CORE_MAINTENANCE_IDLE))
            return 0;
        if (atomic_load_explicit(&transport->phase, memory_order_acquire) !=
                CORE_MAINTENANCE_IDLE ||
            !maintenance->ops.pause(maintenance->ops.context)) {
            fail(maintenance);
            return -1;
        }
        maintenance->token = atomic_load_explicit(&transport->token, memory_order_acquire) + 1u;
        if (!maintenance->token)
            maintenance->token = 1;
        maintenance->started_us = now_us;
        maintenance->acquired = false;
        maintenance->state = CORE_MAINTENANCE_PAUSE;
        atomic_store_explicit(&transport->token, maintenance->token, memory_order_relaxed);
        atomic_store_explicit(
            &transport->deadline_us, now_us + maintenance->maximum_hold_us, memory_order_relaxed);
        core_maintenance_ack(
            transport, maintenance->core, maintenance->token, CORE_MAINTENANCE_PAUSE);
        atomic_store_explicit(&transport->phase, CORE_MAINTENANCE_PAUSE, memory_order_release);
    }
    if (core_maintenance_poll(maintenance, now_us) != CORE_MAINTENANCE_OWNER_WORK)
        return -1;
    maintenance->acquired = acknowledged(maintenance, CORE_MAINTENANCE_PAUSE);
    if (!maintenance->acquired &&
        (uint32_t)(now_us - maintenance->started_us) > maintenance->acquire_timeout_us) {
        fail(maintenance);
        return -1;
    }
    return maintenance->acquired ? 1 : 0;
}

void core_maintenance_release(CoreMaintenance *maintenance) {
    if (maintenance && maintenance->initialized && maintenance->core == maintenance->owner &&
        maintenance->state == CORE_MAINTENANCE_PAUSE && maintenance->acquired && valid(maintenance))
        atomic_store_explicit(
            &maintenance->transport->phase, CORE_MAINTENANCE_RESUME, memory_order_release);
}

CoreMaintenanceResult core_maintenance_poll(CoreMaintenance *maintenance, uint32_t now_us) {
    if (!maintenance || !maintenance->initialized)
        return CORE_MAINTENANCE_FAILED;
    if (!valid(maintenance) || maintenance->state == CORE_MAINTENANCE_FAULT)
        return fail(maintenance);
    CoreMaintenanceTransport *transport = maintenance->transport;
    CoreMaintenancePhase phase =
        (CoreMaintenancePhase)atomic_load_explicit(&transport->phase, memory_order_acquire);
    const uint32_t token = atomic_load_explicit(&transport->token, memory_order_acquire);
    if (phase > CORE_MAINTENANCE_RESUME)
        return fail(maintenance);
    if (phase == CORE_MAINTENANCE_IDLE && maintenance->state == CORE_MAINTENANCE_IDLE)
        return CORE_MAINTENANCE_RUNNING;
    if (!token || (maintenance->state != CORE_MAINTENANCE_IDLE && token != maintenance->token) ||
        (phase != CORE_MAINTENANCE_IDLE &&
         (uint32_t)(now_us - atomic_load_explicit(&transport->deadline_us, memory_order_acquire)) <
             0x80000000u))
        return fail(maintenance);
    if (phase == CORE_MAINTENANCE_PAUSE) {
        if (maintenance->state == CORE_MAINTENANCE_IDLE) {
            maintenance->token = token;
            if (!maintenance->ops.pause(maintenance->ops.context))
                return fail(maintenance);
            maintenance->state = CORE_MAINTENANCE_PAUSE;
        }
        if (maintenance->state != CORE_MAINTENANCE_PAUSE)
            return fail(maintenance);
        if (maintenance->core == maintenance->owner)
            return CORE_MAINTENANCE_OWNER_WORK;
        const int parked = maintenance->ops.park(
            maintenance->ops.context, transport, maintenance->core, maintenance->session, token);
        if (parked < 0 || !valid(maintenance) ||
            atomic_load_explicit(&transport->token, memory_order_acquire) != token)
            return fail(maintenance);
        if (!parked)
            return CORE_MAINTENANCE_WAITING;
        phase = (CoreMaintenancePhase)atomic_load_explicit(&transport->phase, memory_order_acquire);
        if (phase != CORE_MAINTENANCE_RESUME)
            return fail(maintenance);
    }
    if (phase == CORE_MAINTENANCE_RESUME && maintenance->state == CORE_MAINTENANCE_PAUSE) {
        if (!maintenance->ops.prepare_resume(maintenance->ops.context))
            return fail(maintenance);
        maintenance->state = CORE_MAINTENANCE_RESUME;
        core_maintenance_ack(transport, maintenance->core, token, CORE_MAINTENANCE_RESUME);
    }
    if (phase == CORE_MAINTENANCE_RESUME && maintenance->state != CORE_MAINTENANCE_RESUME)
        return fail(maintenance);
    if (phase == CORE_MAINTENANCE_RESUME && maintenance->core == maintenance->owner &&
        acknowledged(maintenance, CORE_MAINTENANCE_RESUME)) {
        atomic_store_explicit(&transport->phase, CORE_MAINTENANCE_IDLE, memory_order_release);
        phase = CORE_MAINTENANCE_IDLE;
    }
    if (phase == CORE_MAINTENANCE_IDLE) {
        if (maintenance->state != CORE_MAINTENANCE_RESUME ||
            !acknowledged(maintenance, CORE_MAINTENANCE_RESUME) ||
            !maintenance->ops.resume(maintenance->ops.context))
            return fail(maintenance);
        maintenance->state = CORE_MAINTENANCE_IDLE;
        maintenance->acquired = false;
        core_maintenance_ack(transport, maintenance->core, token, CORE_MAINTENANCE_IDLE);
        return CORE_MAINTENANCE_RUNNING;
    }
    return CORE_MAINTENANCE_WAITING;
}
