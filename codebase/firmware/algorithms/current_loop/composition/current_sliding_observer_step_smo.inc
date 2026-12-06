    if (drive_config->sliding_mode_observer_enabled && ref->enabled) {
        const float alpha = (2 * realtime->sample.phase_a[0] - realtime->sample.phase_a[1] -
                             realtime->sample.phase_a[2]) / 3;
        const float beta = (realtime->sample.phase_a[1] - realtime->sample.phase_a[2]) *
                           0.5773502691896258f;
        if (realtime->observer_voltage_ready && previous.gate_enabled) {
            const float bus_v = (realtime->observer_bus_v + sample_frame->bus_v) * 0.5f;
            const SlidingModeObserverInput observation = {
                .current_alpha_a = alpha, .current_beta_a = beta,
                .voltage_alpha_v = bus_v * (2 * previous.duty[0] - previous.duty[1] -
                                            previous.duty[2]) / 3,
                .voltage_beta_v = bus_v * (previous.duty[1] - previous.duty[2]) *
                                  0.5773502691896258f,
                .elapsed_us = control_elapsed
            };
            sliding_mode_observer_step(&drive_config->sliding_mode_observer, &realtime->sliding_mode_observer,
                                &observation, &realtime->sample.sliding_mode_observer);
        } else {
            const float seed = ref->sensorless ? realtime->sensorless.output.angle_rad : ref->forced ? ref->angle_rad + realtime->forced_angle_rad
                : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                    ref->encoder_direction, drive_config->pole_pairs, ref->electrical_offset_rad);
            sliding_mode_observer_seed(&drive_config->sliding_mode_observer, &realtime->sliding_mode_observer,
                                alpha, beta, seed, ref->electrical_speed_rad_s);
            realtime->sample.sliding_mode_observer = (SlidingModeObserverOutput){0};
        }
    }
