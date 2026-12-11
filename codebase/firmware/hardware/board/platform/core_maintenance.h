#ifndef ABD_HARDWARE_BOARD_PLATFORM_CORE_MAINTENANCE_H
#define ABD_HARDWARE_BOARD_PLATFORM_CORE_MAINTENANCE_H

#include <stdbool.h>
#include <stdint.h>
#include <stdatomic.h>

typedef enum {
    CORE_MAINTENANCE_IDLE,
    CORE_MAINTENANCE_PAUSE,
    CORE_MAINTENANCE_RESUME,
    CORE_MAINTENANCE_FAULT
} CoreMaintenancePhase;

typedef enum {
    CORE_MAINTENANCE_RUNNING,
    CORE_MAINTENANCE_WAITING,
    CORE_MAINTENANCE_OWNER_WORK,
    CORE_MAINTENANCE_FAILED
} CoreMaintenanceResult;

typedef struct {
    atomic_uint_least32_t session, token, phase, deadline_us;
    atomic_uint_least32_t ack_token[2], ack_phase[2], fault[2];
} CoreMaintenanceTransport;

typedef struct {
    bool (*pause)(void *context);
    bool (*prepare_resume)(void *context);
    bool (*resume)(void *context);
    int (*park)(void *context,
                CoreMaintenanceTransport *transport,
                unsigned core,
                uint32_t session,
                uint32_t token);
    void *context;
} CoreMaintenanceOps;

typedef struct {
    CoreMaintenanceTransport *transport;
    CoreMaintenanceOps ops;
    uint32_t session, token, started_us, acquire_timeout_us, maximum_hold_us;
    unsigned core, owner, participants;
    CoreMaintenancePhase state;
    bool initialized, acquired;
} CoreMaintenance;

static inline void core_maintenance_ack(CoreMaintenanceTransport *transport,
                                        unsigned core,
                                        uint32_t token,
                                        CoreMaintenancePhase phase) {
    atomic_store_explicit(&transport->ack_token[core], token, memory_order_relaxed);
    atomic_store_explicit(&transport->ack_phase[core], phase, memory_order_release);
}

void core_maintenance_transport_init(CoreMaintenanceTransport *transport, uint32_t session);
bool core_maintenance_init(CoreMaintenance *maintenance,
                           CoreMaintenanceTransport *transport,
                           unsigned core,
                           unsigned owner,
                           unsigned participants,
                           uint32_t session,
                           uint32_t acquire_timeout_us,
                           uint32_t maximum_hold_us,
                           const CoreMaintenanceOps *ops);
int core_maintenance_acquire(CoreMaintenance *maintenance, uint32_t now_us);
void core_maintenance_release(CoreMaintenance *maintenance);
CoreMaintenanceResult core_maintenance_poll(CoreMaintenance *maintenance, uint32_t now_us);

#endif
