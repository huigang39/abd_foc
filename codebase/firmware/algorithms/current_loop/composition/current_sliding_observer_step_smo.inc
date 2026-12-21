if (run_sliding && ref->enabled) {
    if (realtime->observer_voltage_ready && previous.gate_enabled && !hfi_low_speed_seed) {
        const SlidingModeObserverInput observation = {.current_alpha_a = observer_alpha_a,
                                                      .current_beta_a = observer_beta_a,
                                                      .voltage_alpha_v = observer_v_alpha_v,
                                                      .voltage_beta_v = observer_v_beta_v,
                                                      .elapsed_us = control_elapsed};
        sliding_mode_observer_step(&drive_config->sliding_mode_observer,
                                   &realtime->sliding_mode_observer,
                                   &observation,
                                   &realtime->sample.sliding_mode_observer);
    } else {
        const float seed = ref->sensorless ? realtime->sensorless.output.angle_rad
                           : ref->forced
                               ? ref->angle_rad + realtime->forced_angle_rad
                               : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                   ref->encoder_direction,
                                                                   drive_config->pole_pairs,
                                                                   ref->electrical_offset_rad);
        sliding_mode_observer_seed(&drive_config->sliding_mode_observer,
                                   &realtime->sliding_mode_observer,
                                   observer_alpha_a,
                                   observer_beta_a,
                                   seed,
                                   ref->electrical_speed_rad_s);
        realtime->sample.sliding_mode_observer = (SlidingModeObserverOutput){0};
    }
}
