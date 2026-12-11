#ifndef ABD_APPLICATION_FAULT_FAULT_H
#define ABD_APPLICATION_FAULT_FAULT_H

#include "fault_flags.h"
#include <stdbool.h>

struct DriveState;
struct DriveOutput;
struct DriveMonitor;

void fault_trip(struct DriveState *state, uint32_t faults, struct DriveOutput *output);
void fault_timing_check(struct DriveState *state, struct DriveOutput *output);
void fault_update_diagnostics(struct DriveState *state,
                              const struct DriveMonitor *monitor,
                              uint32_t now_us,
                              uint32_t elapsed_us);

#endif
