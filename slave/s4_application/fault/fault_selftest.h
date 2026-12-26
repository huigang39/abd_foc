#ifndef FAULT_SELFTEST_H
#define FAULT_SELFTEST_H

#include "fault.h"
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint32_t injected_mask;
    uint32_t persistent_mask;
    uint32_t inject_count;
    uint32_t release_count;
} FaultTestInjector;

typedef struct {
    bool passed;
    uint32_t checks_passed;
    uint32_t checks_total;
    uint32_t failed_mask;
} FaultSelfTestReport;

void fault_test_injector_init(FaultTestInjector *injector);
bool fault_test_inject(FaultTestInjector *injector,
                       struct DriveState *state,
                       uint32_t faults,
                       bool persistent,
                       struct DriveOutput *output);
bool fault_test_release(FaultTestInjector *injector, uint32_t faults);
void fault_test_service(FaultTestInjector *injector,
                        struct DriveState *state,
                        struct DriveOutput *output);
bool fault_test_selftest(FaultSelfTestReport *report);

#endif
