if (run_flux && enabled) {
    if (hfi_low_velocity_seed) {
        realtime->flux_observer.initialized = false;
        realtime->observer_decim = 0;
        realtime->observer_acc_us = 0;
        realtime->observer_acc_v_alpha = 0.0f;
        realtime->observer_acc_v_beta = 0.0f;
        if (realtime->sample.flux_observer.valid ||
            realtime->sample.flux_observer.magnitude_wb != 0.0f)
            realtime->sample.flux_observer = (FluxObserverOutput){0};
    } else if (realtime->observer_voltage_ready && previous.gate_enabled &&
               realtime->flux_observer.initialized) {
        float v_alpha = observer_v_alpha_v;
        float v_beta = observer_v_beta_v;
        uint32_t dt_us = control_elapsed;
        bool step_now = true;
        if (decimate_observer || realtime->observer_decim > 0u) {
            realtime->observer_acc_v_alpha += observer_v_alpha_v;
            realtime->observer_acc_v_beta += observer_v_beta_v;
            realtime->observer_acc_us += control_elapsed;
            if (++realtime->observer_decim < 2u) {
                float pred = realtime->sample.flux_observer.angle_rad +
                             realtime->sample.flux_observer.velocity_rad_s *
                                 ((float)control_elapsed * 1e-6f);
                if (pred >= 6.28318530717958647692f)
                    pred -= 6.28318530717958647692f;
                else if (pred < 0.0f)
                    pred += 6.28318530717958647692f;
                realtime->sample.flux_observer.angle_rad = pred;
                step_now = false;
            } else {
                v_alpha = realtime->observer_acc_v_alpha * 0.5f;
                v_beta = realtime->observer_acc_v_beta * 0.5f;
                dt_us = realtime->observer_acc_us;
            }
        }
        if (step_now) {
            realtime->observer_decim = 0;
            realtime->observer_acc_us = 0;
            realtime->observer_acc_v_alpha = 0.0f;
            realtime->observer_acc_v_beta = 0.0f;
            const FluxObserverInput observation = {.current_alpha_a = observer_alpha_a,
                                                   .current_beta_a = observer_beta_a,
                                                   .voltage_alpha_v = v_alpha,
                                                   .voltage_beta_v = v_beta,
                                                   .elapsed_us = dt_us};
            flux_observer_step(&drive_config->flux_observer,
                               &realtime->flux_observer,
                               &observation,
                               &realtime->sample.flux_observer);
            observer_ran_this_tick = true;
        }
    } else {
        realtime->observer_decim = 0;
        realtime->observer_acc_us = 0;
        realtime->observer_acc_v_alpha = 0.0f;
        realtime->observer_acc_v_beta = 0.0f;
        const float seed = ref->sensorless ? realtime->sensorless.output.angle_rad
                           : ref->forced
                               ? ref->angle_rad + realtime->forced_angle_rad
                               : current_feedback_electrical_angle(sample_frame->motor_angle_rad,
                                                                   ref->encoder_direction,
                                                                   drive_config->pole_pairs,
                                                                   ref->electrical_offset_rad);
        const float seed_vel =
            ref->sensorless ? (ref->sensorless_config.startup
                                   ? realtime->sensorless.hfi.velocity_rad_s
                                   : realtime->sensorless.low_velocity_rad_s)
                            : ref->electrical_velocity_rad_s;
        if (flux_observer_seed(&drive_config->flux_observer,
                               &realtime->flux_observer,
                               observer_alpha_a,
                               observer_beta_a,
                               seed) &&
            isfinite(seed_vel))
            realtime->flux_observer.velocity_rad_s = seed_vel;
        realtime->sample.flux_observer = (FluxObserverOutput){0};
        observer_ran_this_tick = true;
    }
}
