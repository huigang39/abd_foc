#ifndef CONTROL_STEP_H
#define CONTROL_STEP_H

#include "control.h"
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint32_t elapsed_us;
    bool output_permitted;
} ControlStepInput;

typedef struct {
    float id_a;
    float iq_a;
    float forced_velocity_rad_s;
    uint16_t mode_status;
    uint32_t faults;
    bool active;
} ControlStepOutput;

bool control_step(struct DriveState *state,
                  const ControlStepInput *input,
                  ControlStepOutput *output);

#endif
