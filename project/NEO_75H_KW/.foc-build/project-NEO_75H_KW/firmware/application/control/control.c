#include "drive_internal.h"

void drive_control(DriveState *s, uint32_t elapsed_us) {
#if ABD_ENABLE_SPEED
    const DriveConfig *c = &s->config;
    const DriveFrame *f = &s->sample.frame;
    const bool motor_ok = !(drive_encoder_faults(f->motor_valid, f->motor_angle_rad, f->motor_encoder_faults) & c->fault_enabled_mask) &&
                          isfinite(f->motor_angle_rad);
    const bool valid = c->speed_output_axis
                           ? !(drive_encoder_faults(f->output_valid, f->output_angle_rad, f->output_encoder_faults) & c->fault_enabled_mask) &&
                                 isfinite(f->output_angle_rad) && s->output_direction_ready
                           : motor_ok;
    const float angle = c->speed_output_axis ? f->output_angle_rad * s->output_encoder_direction
                                             : f->motor_angle_rad * s->encoder_direction;
    const float dt = (float)elapsed_us * 1e-6f;
    const ObserverOutput speed = observer_update(&s->observer, (ObserverInput){angle, dt, valid});
    s->speed_valid = speed.valid;
    s->previous_output.speed_rad_s =
        speed.valid ? speed.velocity_rad_s / (c->speed_output_axis ? 1.0f : c->ratio) : 0;
    if (!s->command.enable || s->command.mode != MODE_SPEED || s->calibrating || s->faults ||
        s->policy_faults || !speed.valid) {
        speed_reset(&s->speed);
        s->held_iq_a = 0;
        return;
    }
    if (!speed_step(&c->speed, &s->speed, s->command.speed_rad_s, s->previous_output.speed_rad_s,
                    dt, true, &s->held_iq_a))
        drive_trip(s, FAULT_NUMERIC, &s->previous_output);
#else
    (void)s;
    (void)elapsed_us;
#endif
}
