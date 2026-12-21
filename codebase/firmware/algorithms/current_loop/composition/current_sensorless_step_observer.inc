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
        if (observer.valid && isfinite(observer.angle_rad) && isfinite(observer.speed_rad_s) &&
            fabsf(observer.speed_rad_s) >= ref->sensorless_config.switch_rad_s * 0.85f) {
            realtime->sensorless.high_requested = true;
            realtime->sensorless.blend = 1.0f;
            realtime->sensorless.low_angle_rad = observer.angle_rad;
            realtime->sensorless.low_speed_rad_s = observer.speed_rad_s;
            realtime->sensorless.last_angle_rad = observer.angle_rad;
        } else if (ref->sensorless_config.startup) {
            hfi_observer_reset(&realtime->sensorless.hfi);
            realtime->sensorless.hfi.configuration = ref->sensorless_config.hfi;
            realtime->sensorless.hfi.configuration_valid = true;
            realtime->sensorless.hfi.angle_rad = seed_angle;
            realtime->sensorless.hfi.speed_rad_s =
                observer.valid && isfinite(observer.speed_rad_s) ? observer.speed_rad_s : 0.0f;
            realtime->sensorless.hfi.speed_filtered_rad_s = realtime->sensorless.hfi.speed_rad_s;
            realtime->sensorless.hfi.initialized = true;
            realtime->sensorless.hfi.stage = 3;
            realtime->sensorless.hfi_active = true;
        } else {
            realtime->sensorless.low_speed_rad_s =
                observer.valid && isfinite(observer.speed_rad_s) ? observer.speed_rad_s : 0.0f;
            realtime->sensorless.elapsed_us = 300000u;
        }
    }
    const float alpha = (2 * realtime->sample.phase_a[0] - realtime->sample.phase_a[1] -
                         realtime->sample.phase_a[2]) /
                        3;
    const float beta =
        (realtime->sample.phase_a[1] - realtime->sample.phase_a[2]) * 0.5773502691896258f;
    if (!sensorless_drive_step(&ref->sensorless_config,
                               &realtime->sensorless,
                               observer,
                               alpha,
                               beta,
                               ref->sensorless_speed_rad_s,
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
    sensorless_alpha_v = realtime->sensorless.output.alpha_v;
    sensorless_beta_v = realtime->sensorless.output.beta_v;
    if (ref->sensorless_config.startup && realtime->sensorless.hfi_active) {
        const HfiObserverOutput *hfi = &realtime->sensorless.output.hfi;
        filtered_phase_a[0] = hfi->fundamental_alpha_a;
        filtered_phase_a[1] =
            -0.5f * hfi->fundamental_alpha_a + 0.8660254037844386f * hfi->fundamental_beta_a;
        filtered_phase_a[2] =
            -0.5f * hfi->fundamental_alpha_a - 0.8660254037844386f * hfi->fundamental_beta_a;
        controller_phase_a = filtered_phase_a;
    }
    realtime->sample.output.sensorless_stage = realtime->sensorless.output.stage;
} else if (realtime->sensorless.position_ready || realtime->sensorless.elapsed_us) {
    sensorless_drive_reset(&realtime->sensorless);
    realtime->sample.sensorless = (SensorlessOutput){0};
    realtime->sample.output.sensorless_stage = 0;
    realtime->sample.output.sensorless_error = 0;
    realtime->encoder_feedback = (CurrentAngleFeedback){0};
}
