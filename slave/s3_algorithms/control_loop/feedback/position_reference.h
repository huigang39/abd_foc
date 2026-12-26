#ifndef POSITION_REFERENCE_H
#define POSITION_REFERENCE_H

#include <stdint.h>

struct DriveState;

void position_reference_update(struct DriveState *state, uint32_t elapsed_us);

#endif
