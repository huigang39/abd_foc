        case 3:
            if (write) {
                const float hz = 1000000.0f / (float)drive_config.task_period_us[TASK_CONTROL];
                VelocityObserverState checked;
                if (!isfinite(v[0]) || v[0] <= 0.0f || v[0] >= hz * 0.5f) {
                    status = 3u;
                    break;
                }
                drive_config.velocity_observer.bandwidth_hz = v[0];
                if (!velocity_observer_init(&checked, &drive_config.velocity_observer)) {
                    status = 3u;
                    break;
                }
            }
            host_state->tuning_values[0] = drive_config.velocity_observer.bandwidth_hz;
            break;
        case 4:
            if (write) {
                for (unsigned i = 0; i < 3; i++)
                    if (!isfinite(v[i]) || v[i] < 0.0f || v[i] > 1000.0f)
                        status = 3u;
                if (status != 1u)
                    break;
                drive_config.velocity.kp = v[0];
                drive_config.velocity.ki = v[1];
                drive_config.velocity.kd = v[2];
            }
            host_state->tuning_values[0] = drive_config.velocity.kp;
            host_state->tuning_values[1] = drive_config.velocity.ki;
            host_state->tuning_values[2] = drive_config.velocity.kd;
            break;
