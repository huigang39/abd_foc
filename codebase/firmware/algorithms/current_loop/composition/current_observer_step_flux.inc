if (run_flux && ref->enabled) {
    if (realtime->observer_voltage_ready && previous.gate_enabled && !hfi_low_speed_seed) {
        const FluxObserverInput observation = {.current_alpha_a = observer_alpha_a,
                                               .current_beta_a = observer_beta_a,
                                               .voltage_alpha_v = observer_v_alpha_v,
                                               .voltage_beta_v = observer_v_beta_v,
                                               .elapsed_us = control_elapsed};
        flux_observer_step(&drive_config->flux_observer,
                           &realtime->flux_observer,
                           &observation,
                           &realtime->sample.flux_observer);
    } else {
        const float seed = ref->sensorless ? realtime->sensorless.output.angle_rad
                           : ref->forced
                               ? ref->angle_rad + realtime->forced_angle_rad
                               : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                   ref->encoder_direction,
                                                                   drive_config->pole_pairs,
                                                                   ref->electrical_offset_rad);
        flux_observer_seed(&drive_config->flux_observer,
                           &realtime->flux_observer,
                           observer_alpha_a,
                           observer_beta_a,
                           seed);
        realtime->sample.flux_observer = (FluxObserverOutput){0};
    }
}
