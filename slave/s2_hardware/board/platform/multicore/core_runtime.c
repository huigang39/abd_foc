#include "core_runtime.h"
#include <string.h>

bool core_runtime_init(CoreRuntime *runtime,
                       CoreSessionTransport *transport,
                       const CoreSessionConfig *config,
                       unsigned core,
                       bool coordinator,
                       uint32_t initial_session,
                       const CoreRuntimeOps *ops) {
    if (!runtime)
        return false;
    memset(runtime, 0, sizeof(*runtime));
    if (!ops || !ops->stop || !ops->quiesce || !ops->initialize || !ops->start || !ops->poll ||
        !ops->clock_us || (coordinator && !ops->reset))
        return false;
    runtime->ops = *ops;
    ops->stop(ops->context, CORE_SESSION_OK);
    runtime->initialized = core_session_start(
        &runtime->session, transport, config, core, coordinator, initial_session, ops->clock_us());
    if (!runtime->initialized)
        ops->stop(ops->context, CORE_SESSION_CONFIGURATION);
    return runtime->initialized;
}

void core_runtime_poll(CoreRuntime *runtime) {
    if (!runtime || !runtime->initialized)
        return;
    const CoreRuntimeOps *ops = &runtime->ops;
    CoreSession *session = &runtime->session;
    const CoreSessionEvent event = core_session_poll(session, ops->clock_us());
    bool success = true;
    switch (event) {
    case CORE_SESSION_IDLE:
        break;
    case CORE_SESSION_QUIESCE:
        ops->stop(ops->context, CORE_SESSION_OK);
        success = ops->quiesce(ops->context);
        break;
    case CORE_SESSION_RESET:
        if (session->coordinator)
            success = ops->reset(ops->context, session->session);
        break;
    case CORE_SESSION_INITIALIZE:
        success = ops->initialize(ops->context, session->session);
        break;
    case CORE_SESSION_START:
        success = ops->start(ops->context);
        break;
    case CORE_SESSION_RUN:
        break;
    case CORE_SESSION_STOP:
        ops->stop(ops->context, session->error);
        break;
    }
    if (event != CORE_SESSION_IDLE) {
        if (!success)
            ops->stop(ops->context, CORE_SESSION_INITIALIZATION_FAILED);
        core_session_acknowledge(session, ops->clock_us(), success);
    }
    if (core_session_running(session))
        ops->poll(ops->context);
}

void core_runtime_abort(CoreRuntime *runtime, CoreSessionError error) {
    if (!runtime || !runtime->initialized)
        return;
    core_session_abort(&runtime->session, error, runtime->ops.clock_us());
    runtime->ops.stop(runtime->ops.context, runtime->session.error);
}
