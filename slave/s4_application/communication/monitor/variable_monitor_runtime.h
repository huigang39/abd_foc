#ifndef VARIABLE_MONITOR_RUNTIME_H
#define VARIABLE_MONITOR_RUNTIME_H

#include "variable_monitor.h"
#include "platform_monitor.h"
#include "build_identity.h"

static void variable_monitor_poll(uint32_t core, uint32_t now) {
    static VariableMonitorState state;
    static uint8_t build[32];
    static bool initialized;
    volatile VariableMonitorShared *shared = platform_monitor_shared();
    if (!shared || shared->magic != VARIABLE_MONITOR_MAGIC || core >= 2u)
        return;
    if (state.revision && state.revision == shared->request.revision &&
        (uint32_t)(now - state.last_us) < state.request.period_us)
        return;
    if (!initialized) {
        firmware_build_identity(build);
        initialized = true;
    }
    VariableMonitorRequest request;
    uint32_t received_us;
    if (!variable_monitor_read_request(shared, &request, &received_us))
        return;
    VariableMonitorSample sample;
    bool need_capture = false;
    if (!variable_monitor_prepare(&state,
                                  &request,
                                  core,
                                  build,
                                  now,
                                  received_us,
                                  platform_monitor_validate,
                                  &sample,
                                  &need_capture))
        return;
    if (need_capture) {
        const uint32_t interrupt_state = platform_irq_save();
        variable_monitor_capture(&state, platform_monitor_copy_unchecked, &sample);
        platform_irq_restore(interrupt_state);
    }
    variable_monitor_publish(&shared->cores[core], &sample);
}

#endif
