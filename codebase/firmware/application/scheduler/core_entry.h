#ifndef ABD_APPLICATION_SCHEDULER_CORE_ENTRY_H
#define ABD_APPLICATION_SCHEDULER_CORE_ENTRY_H

#include "core_shared.h"
#include "core_runtime.h"

typedef struct {
    CoreSessionConfig session;
    CoreRuntimeOps operations;
    CoreMaintenanceOps maintenance;
    void (*maintain)(void);
    bool (*prepare)(void);
    bool (*recover)(uint32_t *frame);
    uint32_t core, application, image_address;
    bool coordinator;
} CoreEntryConfig;

extern const CoreEntryConfig project_core_entry;
extern CoreShared core_shared;
extern CoreRuntime core_entry_runtime;
extern CoreMaintenance core_entry_maintenance;
_Noreturn void core_entry_halt(void);

#endif
