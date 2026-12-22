#ifndef SAMPLE_PWM_H
#define SAMPLE_PWM_H

#include "current_types.h"
#include <stdbool.h>
#include <stdint.h>

typedef DriveFrame SampleFrame;

typedef struct {
    float duty[3];
    bool gate_enable;
    bool short_circuit;
    uint32_t faults;
} PwmFrame;

typedef struct {
    void *context;
    bool (*read)(void *, SampleFrame *);
    bool (*write)(void *, const PwmFrame *, bool output_permitted);
} SamplePwmIo;

PwmFrame pwm_frame_from_output(const DriveOutput *output);
bool sample_read(const SamplePwmIo *io, SampleFrame *frame);
bool pwm_write(const SamplePwmIo *io, const PwmFrame *frame, bool output_permitted);

#endif
