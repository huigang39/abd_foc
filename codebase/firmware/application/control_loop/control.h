#ifndef ABD_APPLICATION_CONTROL_LOOP_CONTROL_H
#define ABD_APPLICATION_CONTROL_LOOP_CONTROL_H

#include <stdint.h>
#include <stdbool.h>

typedef struct {
    uint32_t torque, speed, position, pd;
} ControlDividers;

typedef struct {
    uint32_t ticks, elapsed_us;
    bool started;
} ControlClock;

typedef struct {
    ControlClock torque, speed, position, pd;
    float effort, velocity;
    uint16_t mode_status;
} ControlTiming;

uint32_t control_clock_step(ControlClock *clock, uint32_t divider, uint32_t elapsed_us);

struct DriveState;

void control_loop_step(struct DriveState *state, uint32_t elapsed_us);

#endif
