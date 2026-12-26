#ifndef CURRENT_LOOP_H
#define CURRENT_LOOP_H

#include "current_types.h"

bool current_loop_init(CurrentLoopState *state, const CurrentLoopConfig *config);

void current_loop_step(CurrentLoopState *state,
                       const struct DriveFrame *frame,
                       const struct DriveSetpoint *setpoint);
void current_loop_step_ex(CurrentLoopState *state,
                          const struct DriveFrame *frame,
                          const struct DriveSetpoint *setpoint,
                          bool allow_enable,
                          bool ref_updated);
void current_loop_timing_fault(CurrentLoopState *state);
extern const CurrentLoopConfig project_current_config;

#endif
