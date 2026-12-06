    else if (cmd->mode == CONTROL_MODE_PD) {
        drive_state->torque.reference_speed_rad_s = halt ? 0 : cmd->speed_rad_s;
        drive_state->torque.motion_reference_valid = true;
        speed_controller_reset(&drive_state->speed);
        const uint32_t pd_elapsed = control_clock_step(
            &drive_state->control_timing.pd, drive_config->loop_dividers.pd, elapsed_us);
        if (pd_elapsed) {
            const float kp = cmd->pd_override ? cmd->pd_kp : drive_config->pd_kp;
            const float kd = cmd->pd_override ? cmd->pd_kd : drive_config->pd_kd;
            effort = halt ? 0
                          : kp * (cmd->position_rad - drive_state->position_rad) +
                                kd * (cmd->speed_rad_s - drive_state->previous_output.speed_rad_s) +
                                cmd->effort;
            ok = drive_config->pd_enabled && drive_state->speed_valid && isfinite(kp) && kp >= 0 &&
                 isfinite(kd) && kd >= 0;
        }
    } else {
        const uint32_t speed_elapsed = control_clock_step(
            &drive_state->control_timing.speed, drive_config->loop_dividers.speed, elapsed_us);
        if (speed_elapsed) {
            const float speed_dt = (float)speed_elapsed * 1e-6f;
            float velocity = halt ? 0 : cmd->speed_rad_s;
            if (cmd->mode == CONTROL_MODE_PV) {
                motion_state->velocity = motion_ramp(motion_state->velocity,
                                                     velocity,
                                                     drive_config->profile.acceleration,
                                                     drive_config->profile.deceleration,
                                                     speed_dt);
                velocity = motion_state->velocity;
                reached(drive_state,
                        fabsf((halt ? 0 : cmd->speed_rad_s) -
                              drive_state->previous_output.speed_rad_s) <=
                            drive_config->profile.velocity_window,
                        speed_elapsed);
            } else if (cmd->mode == CONTROL_MODE_PP || cmd->mode == CONTROL_MODE_CSP) {
                const uint32_t position_elapsed =
                    control_clock_step(&drive_state->control_timing.position,
                                       drive_config->loop_dividers.position,
                                       speed_elapsed);
                velocity = drive_state->control_timing.velocity;
                if (position_elapsed) {
                    velocity = halt ? 0 : cmd->speed_rad_s;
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
                        velocity = motion_state->velocity + (halt ? 0.0f : cmd->speed_rad_s);
                        if (motion_state->acknowledged && (cmd->controlword & 0x10u))
                            drive_state->previous_output.mode_status |= 0x1000u;
                        else
                            drive_state->previous_output.mode_status &= ~0x1000u;
                        reached(drive_state,
                                halt ? fabsf(drive_state->previous_output.speed_rad_s) <=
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
                                              drive_state->previous_output.speed_rad_s,
                                              drive_config->speed.speed_limit_rad_s,
                                              position_dt,
                                              &velocity);
                    drive_state->control_timing.velocity = velocity;
                    if (cmd->mode == CONTROL_MODE_CSP)
                        drive_state->previous_output.mode_status |= 0x1000u;
                }
            }
            drive_state->control_timing.velocity = velocity;
            drive_state->torque.reference_speed_rad_s = velocity;
            drive_state->torque.motion_reference_valid = true;
            ok = ok && speed_controller_step_position(&drive_config->speed,
                                             &drive_state->speed,
                                             velocity,
                                             drive_state->previous_output.speed_rad_s,
                                             cmd->sensorless ? drive_state->sample.sensorless.position_rad /
                                                 (drive_config->pole_pairs * drive_config->ratio) : drive_config->speed_output_axis
                                                 ? drive_state->sample.output_position_rad
                                                 : drive_state->sample.motor_position_rad / drive_config->ratio,
                                             speed_dt,
                                             drive_state->speed_valid,
                                             &effort);

            if (!halt)
                effort += cmd->effort;
        }
    }
