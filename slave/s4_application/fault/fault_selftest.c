#include "fault_selftest.h"
#include "drive.h"
#include <string.h>

void fault_test_injector_init(FaultTestInjector *injector) {
    if (!injector)
        return;
    memset(injector, 0, sizeof(*injector));
}

bool fault_test_inject(FaultTestInjector *injector,
                       DriveState *state,
                       uint32_t faults,
                       bool persistent,
                       DriveOutput *output) {
    if (!injector || !state || faults == 0u)
        return false;
    injector->injected_mask |= faults;
    if (persistent)
        injector->persistent_mask |= faults;
    injector->inject_count++;
    fault_trip(state, faults, output);
    return (state->faults & faults) != 0u || (state->ignored_faults & faults) != 0u;
}

bool fault_test_release(FaultTestInjector *injector, uint32_t faults) {
    if (!injector || faults == 0u)
        return false;
    injector->injected_mask &= ~faults;
    injector->persistent_mask &= ~faults;
    injector->release_count++;
    return true;
}

void fault_test_service(FaultTestInjector *injector, DriveState *state, DriveOutput *output) {
    if (!injector || !state || injector->persistent_mask == 0u)
        return;
    fault_trip(state, injector->persistent_mask, output);
}

bool fault_test_selftest(FaultSelfTestReport *report) {
    FaultSelfTestReport local = {0};
    local.checks_total = 3u;

    COLD_RAM static DriveState drive;
    DriveOutput output;
    FaultTestInjector injector;
    memset(&drive, 0, sizeof(drive));
    memset(&output, 0, sizeof(output));
    drive.config.fault_enabled_mask = FAULT_CURRENT | FAULT_UNDERVOLTAGE;
    drive.config.fault_warning_mask = 0u;
    drive.config.fault_restart_mask = 0u;
    output.gate_enabled = true;
    fault_test_injector_init(&injector);

    if (fault_test_inject(&injector, &drive, FAULT_CURRENT, false, &output) &&
        (drive.faults & FAULT_CURRENT) != 0u && !output.gate_enabled) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 0;
    }

    if (fault_test_inject(&injector, &drive, FAULT_UNDERVOLTAGE, true, &output)) {
        drive.faults = 0u;
        fault_test_service(&injector, &drive, &output);
        if ((drive.faults & FAULT_UNDERVOLTAGE) != 0u) {
            local.checks_passed++;
        } else {
            local.failed_mask |= 1u << 1;
        }
    } else {
        local.failed_mask |= 1u << 1;
    }

    if (fault_test_release(&injector, FAULT_CURRENT | FAULT_UNDERVOLTAGE)) {
        drive.faults = 0u;
        fault_test_service(&injector, &drive, &output);
        if (drive.faults == 0u && injector.injected_mask == 0u && injector.persistent_mask == 0u) {
            local.checks_passed++;
        } else {
            local.failed_mask |= 1u << 2;
        }
    } else {
        local.failed_mask |= 1u << 2;
    }

    local.passed = (local.checks_passed == local.checks_total);
    if (report)
        *report = local;
    return local.passed;
}
