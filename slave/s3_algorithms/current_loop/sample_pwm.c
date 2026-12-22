#include "sample_pwm.h"

PwmFrame pwm_frame_from_output(const DriveOutput *output) {
    if (!output)
        return (PwmFrame){0};
    return (PwmFrame){.duty = {output->duty[0], output->duty[1], output->duty[2]},
                      .gate_enable = output->gate_enabled,
                      .short_circuit = output->short_circuit,
                      .faults = output->faults};
}

bool sample_read(const SamplePwmIo *io, SampleFrame *frame) {
    if (!io || !io->read || !frame)
        return false;
    return io->read(io->context, frame);
}

bool pwm_write(const SamplePwmIo *io, const PwmFrame *frame, bool output_permitted) {
    if (!io || !io->write || !frame)
        return false;
    PwmFrame safe = *frame;
    if (!output_permitted) {
        safe.duty[0] = 0.0f;
        safe.duty[1] = 0.0f;
        safe.duty[2] = 0.0f;
        safe.gate_enable = false;
        safe.short_circuit = false;
    }
    return io->write(io->context, &safe, output_permitted);
}
