    else if (cmd->mode == CONTROL_MODE_PD) {
        drive_state->torque.reference_velocity_rad_s = halt ? 0 : cmd->velocity_rad_s;
        drive_state->torque.motion_reference_valid = true;
        velocity_controller_reset(&drive_state->velocity);
        const uint32_t pd_elapsed = control_clock_step(
            &drive_state->control_timing.pd, drive_config->loop_dividers.pd, elapsed_us);
        if (pd_elapsed) {
            const float kp = cmd->pd_override ? cmd->pd_kp : drive_config->pd_kp;
            const float kd = cmd->pd_override ? cmd->pd_kd : drive_config->pd_kd;
            effort = halt ? 0
                          : kp * (cmd->position_rad - drive_state->position_rad) +
                                kd * (cmd->velocity_rad_s - drive_state->previous_output.velocity_rad_s) +
                                cmd->effort;
            ok = drive_config->pd_enabled && drive_state->velocity_valid && isfinite(kp) && kp >= 0 &&
                 isfinite(kd) && kd >= 0;
        }
    } else {
        const uint32_t velocity_elapsed = control_clock_step(
            &drive_state->control_timing.velocity, drive_config->loop_dividers.velocity, elapsed_us);
        if (velocity_elapsed) {
            const float velocity_dt = (float)velocity_elapsed * 1e-6f;
            float velocity = halt ? 0 : cmd->velocity_rad_s;
            if (cmd->mode == CONTROL_MODE_PV) {
                velocity = motion_velocity(
                    motion_state, &drive_config->profile, cmd->velocity_rad_s, velocity_dt, halt);
                reached(drive_state,
                        fabsf((halt ? 0 : cmd->velocity_rad_s) -
                              drive_state->previous_output.velocity_rad_s) <=
                            drive_config->profile.velocity_window,
                        velocity_elapsed);
            } else if (cmd->mode == CONTROL_MODE_PP || cmd->mode == CONTROL_MODE_CSP) {
                const uint32_t position_elapsed =
                    control_clock_step(&drive_state->control_timing.position,
                                       drive_config->loop_dividers.position,
                                       velocity_elapsed);
                velocity = drive_state->control_timing.velocity_rad_s;
                if (position_elapsed) {
                    velocity = halt ? 0 : cmd->velocity_rad_s;
                    const float position_dt = (float)position_elapsed * 1e-6f;
                    double position = cmd->position_rad;
                    if (cmd->mode == CONTROL_MODE_PP) {
                        if (!(cmd->controlword & 0x10u))
                            motion_state->acknowledged = false;
                        if (start) {
                            drive_state->motion_requested = false;
                            motion_state->setpoint_sequence = request->setpoint_sequence;
                            const bool immediate = (request->controlword & 0x20u) != 0;
                            const bool relative = (request->controlword & 0x40u) != 0;
                            const double goal = request->position_rad +
                                               (relative ? (immediate ? drive_state->position_rad
                                                                      : motion_state->goal)
                                                         : 0);
                            if (!isfinite(goal)) {
                                fault_trip(
                                    drive_state, FAULT_NUMERIC, &drive_state->previous_output);
                                return;
                            }
                            if (!motion_state->busy || immediate) {
                                motion_state->goal = goal;
                                motion_state->busy = true;
                                motion_state->queued = false;
                                motion_state->acknowledged = true;
                            } else if (!motion_state->queued) {
                                motion_state->queued_goal = goal;
                                motion_state->queued = true;
                                motion_state->acknowledged = true;
                            }
                            motion_state->reached_us = 0;
                        }
                        motion_position(motion_state,
                                        &drive_config->profile,
                                        drive_config->profile.velocity_limit,
                                        position_dt,
                                        halt);
                        if (!motion_state->busy && motion_state->queued && !halt) {
                            motion_state->goal = motion_state->queued_goal;
                            motion_state->busy = true;
                            motion_state->queued = false;
                        }
                        position = motion_state->position;
                        velocity = motion_state->velocity + (halt ? 0.0f : cmd->velocity_rad_s);
                        if (motion_state->acknowledged && (cmd->controlword & 0x10u))
                            drive_state->previous_output.mode_status |= 0x1000u;
                        else
                            drive_state->previous_output.mode_status &= ~0x1000u;
                        reached(drive_state,
                                halt ? fabsf(drive_state->previous_output.velocity_rad_s) <=
                                           drive_config->profile.velocity_window
                                     : !motion_state->busy && !motion_state->queued &&
                                           fabs(motion_state->goal - drive_state->position_rad) <=
                                               drive_config->profile.position_window,
                                position_elapsed);
                    } else if (halt) {
                        position = drive_state->position_rad;
                        motion_state->position_integral = 0;
                    }
                    ok = motion_position_loop(&drive_config->position,
                                              motion_state,
                                              position,
                                              drive_state->position_rad,
                                              velocity,
                                              drive_state->previous_output.velocity_rad_s,
                                              drive_config->velocity.velocity_limit_rad_s,
                                              position_dt,
                                              &velocity);
                    drive_state->control_timing.velocity_rad_s = velocity;
                    if (cmd->mode == CONTROL_MODE_CSP)
                        drive_state->previous_output.mode_status |= 0x1000u;
                }
            }
            drive_state->control_timing.velocity_rad_s = velocity;
            drive_state->torque.reference_velocity_rad_s = velocity;
            drive_state->torque.motion_reference_valid = true;
            if (cmd->sensorless && !drive_config->sensorless.startup &&
                drive_state->sample.sensorless.stage >= 3u &&
                !drive_state->velocity.measurement_ready) {
                float seed = 0.0f;
                if (actuator_current_to_effort_fast(&drive_config->torque_calibration,
                                                    drive_state->sample.sensorless.seed_iq_a,
                                                    &seed)) {
                    const float lim = drive_config->velocity.velocity_limit_rad_s;
                    const float clamped_ref = fmaxf(-lim, fminf(lim, velocity));
                    drive_state->velocity.integral =
                        seed - drive_config->velocity.kp *
                                   (clamped_ref - drive_state->previous_output.velocity_rad_s);
                    drive_state->velocity.integral_comp = 0.0f;
                }
            }
            const float elec_scale = drive_config->pole_pairs * drive_config->ratio;
            const double vel_pos_rad =
                cmd->sensorless
                    ? (elec_scale > 0.0f
                           ? drive_state->sample.sensorless.position_rad / (double)elec_scale
                           : 0.0)
                    : (drive_config->velocity_output_axis
                           ? drive_state->sample.output_position_rad
                           : (drive_config->ratio > 0.0f
                                  ? drive_state->sample.motor_position_rad /
                                        (double)drive_config->ratio
                                  : 0.0));
            ok = ok && velocity_controller_step_position(&drive_config->velocity,
                                             &drive_state->velocity,
                                             velocity,
                                             drive_state->previous_output.velocity_rad_s,
                                             vel_pos_rad,
                                             velocity_dt,
                                             drive_state->velocity_valid,
                                             &effort);

            if (!halt)
                effort += cmd->effort;
        }
    }
