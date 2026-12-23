    const DriveFrame *sample_frame = &drive_state->sample.frame;
    const DriveOutput *sample_output = &drive_state->sample.output;
    const bool valid = drive_config->velocity_output_axis ? sample_output->output_position_valid
                                                       : sample_output->motor_position_valid;
    const float angle = drive_config->velocity_output_axis
                            ? sample_frame->output_angle_rad * drive_state->output_encoder_direction
                            : sample_frame->motor_angle_rad * drive_state->encoder_direction;
    const int8_t direction = drive_config->velocity_output_axis ? drive_state->output_encoder_direction
                                                            : drive_state->encoder_direction;
    if (direction != drive_state->feedback_direction) {
        velocity_observer_reset(&drive_state->observer);
        drive_state->feedback_direction = direction;
    }
    const VelocityObserverOutput velocity =
        velocity_observer_sample(&drive_state->observer, angle, sample_frame->motor_sample_us,
                              sample_frame->now_us, valid);
    drive_state->velocity_valid = velocity.valid;
    const bool use_output_position =
        drive_config->position_output_axis || drive_config->position.full_closed_loop;
    const bool position_valid = use_output_position
                                    ? sample_output->output_position_valid
                                    : sample_output->motor_position_valid;
    const double measured_position = use_output_position
                                        ? drive_state->sample.output_position_rad
                                        : drive_state->sample.motor_position_rad / drive_config->ratio;
    drive_state->position_rad = measured_position;
    drive_state->position_ready = position_valid;
    drive_state->previous_output.position_valid = position_valid;
    drive_state->previous_output.position_rad = drive_state->position_rad;
    drive_state->previous_output.velocity_rad_s =
        velocity.valid
            ? velocity.velocity_rad_s / (drive_config->velocity_output_axis ? 1.0f : drive_config->ratio)
            : 0;
    drive_state->torque.pll_velocity_ready = !drive_config->velocity_output_axis && velocity.valid;
    drive_state->torque.pll_velocity_rad_s =
        drive_state->torque.pll_velocity_ready ? velocity.velocity_rad_s / drive_config->ratio : 0;
    if (cmd->sensorless) {
        const SensorlessOutput *estimated = &drive_state->sample.sensorless;
        const double position = estimated->position_rad / (drive_config->pole_pairs * drive_config->ratio);
        if (!drive_state->sensorless_active || estimated->stage == 0)
            drive_state->sensorless_position_offset = drive_state->position_rad - position;
        drive_state->position_rad = position + drive_state->sensorless_position_offset;
        drive_state->position_ready = drive_state->velocity_valid = estimated->valid;
        drive_state->previous_output.position_valid = estimated->valid;
        drive_state->previous_output.position_rad = drive_state->position_rad;
        drive_state->previous_output.velocity_rad_s = estimated->velocity_rad_s /
            (drive_config->pole_pairs * drive_config->ratio);
        if (estimated->stage >= 3 && drive_state->sensorless_stage < 3) {
            float seed = 0;
            if (actuator_current_to_effort(&drive_config->torque_calibration, estimated->seed_iq_a, &seed))
                drive_state->velocity.integral = seed - drive_config->velocity.kp *
                    (cmd->velocity_rad_s - drive_state->previous_output.velocity_rad_s);
        }
        drive_state->sensorless_stage = estimated->stage;
    } else {
        if (drive_state->sensorless_active && position_valid && drive_state->position_origin_ready) {
            const double prev_raw = drive_state->previous_output.position_rad -
                drive_config->position_offset_rad - drive_state->position_turn_offset_rad;
            if (isfinite(prev_raw))
                drive_state->position_turn_offset_rad += prev_raw - drive_state->position_rad;
        }
        drive_state->sensorless_stage = 0;
    }
    drive_state->sensorless_active = cmd->sensorless;
    const bool feedback_ready =
        drive_state->previous_output.position_valid && drive_state->velocity_valid;
