#ifndef FAULT_H
#define FAULT_H

#include "fault_bits.h"
#include <stdbool.h>

struct DriveState;
struct DriveOutput;
struct DriveMonitor;

void fault_trip(struct DriveState *state, uint32_t faults, struct DriveOutput *output);
void fault_update_diagnostics(struct DriveState *state,
                              const struct DriveMonitor *monitor,
                              uint32_t now_us,
                              uint32_t elapsed_us);

#endif
