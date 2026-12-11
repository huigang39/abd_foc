        case 3:
            if (write) {
                const float hz = 1000000.0f / (float)drive_config.task_period_us[TASK_CONTROL];
                SpeedObserverState checked;
                if (!isfinite(v[0]) || v[0] <= 0.0f || v[0] >= hz * 0.5f) {
                    status = 3u;
                    break;
                }
                drive_config.speed_observer.bandwidth_hz = v[0];
                if (!speed_observer_init(&checked, &drive_config.speed_observer)) {
                    status = 3u;
                    break;
                }
            }
            host_state->parameter_values[0] = drive_config.speed_observer.bandwidth_hz;
            break;
        case 4:
            if (write) {
                for (unsigned i = 0; i < 3; i++)
                    if (!isfinite(v[i]) || v[i] < 0.0f || v[i] > 1000.0f)
                        status = 3u;
                if (status != 1u)
                    break;
                drive_config.speed.kp = v[0];
                drive_config.speed.ki = v[1];
                drive_config.speed.kd = v[2];
            }
            host_state->parameter_values[0] = drive_config.speed.kp;
            host_state->parameter_values[1] = drive_config.speed.ki;
            host_state->parameter_values[2] = drive_config.speed.kd;
            break;
