#ifndef ABD_HARDWARE_BOARD_PLATFORM_CORE_RUNTIME_H
#define ABD_HARDWARE_BOARD_PLATFORM_CORE_RUNTIME_H

#include "core_session.h"

typedef struct {
    void (*stop)(void *context, CoreSessionError error);
    bool (*quiesce)(void *context);
    bool (*reset)(void *context, uint32_t session);
    bool (*initialize)(void *context, uint32_t session);
    bool (*start)(void *context);
    void (*poll)(void *context);
    uint32_t (*clock_us)(void);
    void *context;
} CoreRuntimeOps;

typedef struct {
    CoreSession session;
    CoreRuntimeOps ops;
    bool initialized;
} CoreRuntime;

bool core_runtime_init(CoreRuntime *runtime,
                       CoreSessionTransport *transport,
                       const CoreSessionConfig *config,
                       unsigned core,
                       bool coordinator,
                       uint32_t initial_session,
                       const CoreRuntimeOps *ops);
void core_runtime_poll(CoreRuntime *runtime);
void core_runtime_abort(CoreRuntime *runtime, CoreSessionError error);

#endif
