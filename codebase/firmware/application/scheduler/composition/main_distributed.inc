#include "core_entry.h"
#include "build_identity.h"
#include "platform.h"

typedef struct {
    uint32_t magic, version, size, image;
    uint8_t build[32];
    uint32_t boot, boot_inverse, reset_handler, clock_hz;
} Identity;

_Static_assert(sizeof(Identity) == 64, "identity protocol size");
PLATFORM_NOINIT(".identity", 4) static volatile Identity identity;
PLATFORM_NOINIT(".core_shared", 32) CoreShared core_shared;
CoreRuntime core_entry_runtime;
CoreMaintenance core_entry_maintenance;

static void publish_identity(void) {
    uint8_t build[32];
    firmware_build_identity(build);
    const uint32_t boot =
        identity.magic == 0x42415641u && (identity.boot ^ identity.boot_inverse) == UINT32_MAX
            ? identity.boot + 1u
            : 1u;
    identity.magic = 0;
    identity.version = 1;
    identity.size = sizeof(identity);
    identity.image = project_core_entry.image_address;
    for (unsigned i = 0; i < 32; ++i)
        identity.build[i] = build[i];
    identity.boot = boot ? boot : 1u;
    identity.boot_inverse = ~identity.boot;
    identity.reset_handler = platform_entry();
    identity.clock_hz = platform_clock_hz();
    platform_fence();
    identity.magic = 0x42415641u;
    platform_fence();
}

_Noreturn void core_entry_halt(void) {
    core_runtime_abort(&core_entry_runtime, CORE_SESSION_INITIALIZATION_FAILED);
    project_core_entry.operations.stop(0, CORE_SESSION_INITIALIZATION_FAILED);
    (void)platform_irq_save();
    for (;;)
        platform_wait_for_interrupt();
}

int main(void) {
    if (!project_core_entry.prepare())
        core_entry_halt();
    publish_identity();
    CoreSessionConfig configuration = project_core_entry.session;
    firmware_build_identity(configuration.identity);
    if (!core_runtime_init(&core_entry_runtime,
                           &core_shared.session,
                           &configuration,
                           project_core_entry.core,
                           project_core_entry.coordinator,
                           identity.boot,
                           &project_core_entry.operations))
        core_entry_halt();
    for (;;) {
        if (core_session_running(&core_entry_runtime.session)) {
            if (!core_entry_maintenance.initialized ||
                core_entry_maintenance.session != core_entry_runtime.session.session) {
                core_runtime_abort(&core_entry_runtime, CORE_SESSION_PROTOCOL);
                continue;
            }
            const CoreMaintenanceResult state = core_maintenance_poll(
                &core_entry_maintenance, project_core_entry.operations.clock_us());
            if (state == CORE_MAINTENANCE_OWNER_WORK) {
                project_core_entry.maintain();
                continue;
            }
            if (state == CORE_MAINTENANCE_WAITING)
                continue;
            if (state == CORE_MAINTENANCE_FAILED)
                core_runtime_abort(&core_entry_runtime, CORE_SESSION_PROTOCOL);
        }
        core_runtime_poll(&core_entry_runtime);
    }
}
