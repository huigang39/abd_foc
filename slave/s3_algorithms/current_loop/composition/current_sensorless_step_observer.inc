if (ref->sensorless) {
    const RotorObserverFeedback observer = current_loop_observer_feedback(
        &realtime->sample, (RotorObserverSource)ref->sensorless_config.source);
    if (!realtime->sensorless.position_ready && previous.gate_enabled) {
        const float seed_angle = isfinite(realtime->sample.angle_rad)
                                     ? realtime->sample.angle_rad
                                     : (observer.valid ? observer.angle_rad : 0.0f);
        realtime->sensorless.low_angle_rad = seed_angle;
        realtime->sensorless.last_angle_rad = seed_angle;
        realtime->sensorless.output.angle_rad = seed_angle;
        realtime->sensorless.position_ready = true;
        if (observer.valid && isfinite(observer.angle_rad) && isfinite(observer.velocity_rad_s) &&
            fabsf(observer.velocity_rad_s) >= ref->sensorless_config.switch_rad_s * 0.85f) {
            realtime->sensorless.high_requested = true;
            realtime->sensorless.blend = 1.0f;
            realtime->sensorless.hfi_fade = 0.0f;
            realtime->sensorless.low_id_a = ref->sensorless_config.current_a;
            realtime->sensorless.low_angle_rad = observer.angle_rad;
            realtime->sensorless.low_velocity_rad_s = observer.velocity_rad_s;
            realtime->sensorless.last_angle_rad = observer.angle_rad;
        } else if (ref->sensorless_config.startup) {
            hfi_observer_reset(&realtime->sensorless.hfi);
            realtime->sensorless.hfi.configuration = ref->sensorless_config.hfi;
            realtime->sensorless.hfi.configuration_valid = true;
            realtime->sensorless.hfi.angle_rad = seed_angle;
            realtime->sensorless.hfi.velocity_rad_s =
                observer.valid && isfinite(observer.velocity_rad_s) ? observer.velocity_rad_s
                                                                    : 0.0f;
            realtime->sensorless.hfi.velocity_filtered_rad_s =
                realtime->sensorless.hfi.velocity_rad_s;
            realtime->sensorless.hfi.initialized = true;
            realtime->sensorless.hfi.stage = 3;
            realtime->sensorless.hfi_active = true;
            realtime->sensorless.hfi_fade = 1.0f;
        } else {
            realtime->sensorless.low_velocity_rad_s =
                observer.valid && isfinite(observer.velocity_rad_s) ? observer.velocity_rad_s
                                                                    : 0.0f;
            realtime->sensorless.low_id_a = ref->sensorless_config.current_a;
            realtime->sensorless.elapsed_us = 300000u;
        }
    }
    const float cmd_id_a = id_a;
    realtime->sensorless.hfi.defer_update =
        drive_config->sample_period_us < 40u && (observer_ran_this_tick || ref_updated);
    if (!sensorless_drive_step(&ref->sensorless_config,
                               &realtime->sensorless,
                               observer,
                               phase_current.alpha_a,
                               phase_current.beta_a,
                               ref->sensorless_velocity_rad_s,
                               iq_a,
                               (uint32_t)(dt * 1e6f + 0.5f))) {
        const SensorlessOutput failed = realtime->sensorless.output;
        realtime->pending_sensorless_reason = sensorless_failure_reason(failed.error);
        invalid(realtime, FAULT_SENSORLESS_CONTROL);
        realtime->sample.sensorless = failed;
        realtime->sample.output.sensorless_error = failed.error;
        return;
    }
    realtime->sample.sensorless = realtime->sensorless.output;
    angle = realtime->sensorless.output.angle_rad;
    id_a = realtime->sensorless.output.id_a;
    iq_a = realtime->sensorless.output.iq_a;
    const bool allow_cmd_id = ref->sensorless_config.startup != 0u
                                  ? (realtime->sensorless.output.valid &&
                                     fabsf(realtime->sensorless.output.hfi.bias_a) <= 1e-3f)
                                  : (realtime->sensorless.output.stage >= 4u ||
                                     realtime->sensorless.elapsed_us >= 300000u);
    if (allow_cmd_id && isfinite(cmd_id_a))
        id_a += cmd_id_a;
    sensorless_alpha_v = realtime->sensorless.output.alpha_v;
    sensorless_beta_v = realtime->sensorless.output.beta_v;
    if (ref->sensorless_config.startup && realtime->sensorless.hfi_active) {
        const HfiObserverOutput *hfi = &realtime->sensorless.output.hfi;
        controller_phase = (CurrentVector){hfi->fundamental_alpha_a, hfi->fundamental_beta_a};
    }
    realtime->sample.output.sensorless_stage = realtime->sensorless.output.stage;
} else if (realtime->sensorless.position_ready || realtime->sensorless.elapsed_us) {
    sensorless_drive_reset(&realtime->sensorless);
    realtime->sample.sensorless = (SensorlessOutput){0};
    realtime->sample.output.sensorless_stage = 0;
    realtime->sample.output.sensorless_error = 0;
    realtime->encoder_feedback = (CurrentAngleFeedback){0};
}
