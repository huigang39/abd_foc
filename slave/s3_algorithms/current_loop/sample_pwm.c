#include "sample_pwm.h"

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
