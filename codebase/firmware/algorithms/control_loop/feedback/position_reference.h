#ifndef ABD_ALGORITHMS_CONTROL_LOOP_FEEDBACK_POSITION_REFERENCE_H
#define ABD_ALGORITHMS_CONTROL_LOOP_FEEDBACK_POSITION_REFERENCE_H

#include <stdint.h>

struct DriveState;

void position_reference_update(struct DriveState *state, uint32_t elapsed_us);

#endif
