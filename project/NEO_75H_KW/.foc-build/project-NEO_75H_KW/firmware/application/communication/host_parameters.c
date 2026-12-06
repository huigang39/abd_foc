#include "host.h"
#include "calibration.h"
#include <math.h>

void host_parameters(HostState *host_state, DriveState *drive, const DriveConfig *limits) {
    if (!host_state || !drive || !limits || !drive->configured || !host_state->owner ||
        host_state->timed_out || host_state->command_bad || !host_state->parameter_request ||
        host_state->parameter_request == host_state->parameter_sequence)
        return;
    const bool write = host_state->parameter_operation == 2u;
    DriveConfig drive_config = drive->config;
    const float *v = host_state->parameter_input;
    uint32_t status = 1u;
    for (unsigned i = 0; i < 8; i++)
        host_state->parameter_values[i] = 0.0f;
    if (write &&
        (drive->calibrating || host_state->calibration_requested || host_state->reset_pending))
        status = 4u;
    if (status == 1u)
        switch (host_state->parameter_group) {
        case 1: {
            if (!isfinite(drive_config.current.inductance_d_h) ||
                drive_config.current.inductance_d_h <= 0.0f) {
                status = 3u;
                break;
            }
            if (write) {
                const float hz = 1000000.0f / ((float)drive_config.sample_period_us *
                                               (float)drive_config.current_divider);
                if (!isfinite(v[0]) || v[0] <= 0.0f || v[0] >= hz * 0.5f ||
                    (v[1] != 0.0f && v[1] != 1.0f) || !isfinite(v[2]) || v[2] < 0.0f ||
                    v[2] > 100.0f) {
                    status = 3u;
                    break;
                }
                const float omega = 6.28318530717958647692f * v[0];
                drive_config.current.kp_d = omega * drive_config.current.inductance_d_h;
                drive_config.current.kp_q = omega * drive_config.current.inductance_q_h;
                drive_config.current.ki = omega * drive_config.current.resistance_ohm;
                drive_config.current.feedforward = v[1] == 1.0f;
                drive_config.current.angle_delay_cycles = v[2];
                if (!current_controller_validate(&drive_config.current)) {
                    status = 3u;
                    break;
                }
            }
            host_state->parameter_values[0] =
                drive_config.current.kp_d /
                (6.28318530717958647692f * drive_config.current.inductance_d_h);
            host_state->parameter_values[1] = drive_config.current.feedforward ? 1.0f : 0.0f;
            host_state->parameter_values[2] = drive_config.current.angle_delay_cycles;
            break;
        }
        case 2:
            if (write) {
                if (!isfinite(v[0]) || v[0] <= drive_config.modulation.duty_min ||
                    v[0] > limits->modulation.duty_max) {
                    status = 3u;
                    break;
                }
                drive_config.modulation.duty_max = v[0];
            }
            host_state->parameter_values[0] = drive_config.modulation.duty_max;
            break;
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
        case 5:
            if (write) {
                if (!isfinite(v[0]) || v[0] <= 0.0f || v[0] > limits->current.current_limit_a) {
                    status = 3u;
                    break;
                }
                drive_config.calibration_current_a = v[0];
            }
            host_state->parameter_values[0] = drive_config.calibration_current_a;
            break;
        case 6:
            if (write) {
                if (host_state->enable_requested || drive->previous_output.gate_enabled ||
                    v[4] != drive_config.pole_pairs || v[5] != drive_config.ratio || v[6] != 1.0f ||
                    v[7] != 1.0f || !calibration_restore_alignment(drive, v[0], v[1], v[2], v[3])) {
                    status = 3u;
                    break;
                }
            }
            if (!drive->aligned || drive->calibrating) {
                status = 5u;
                break;
            }
            host_state->parameter_values[0] = drive->electrical_offset_rad;
            host_state->parameter_values[1] = drive->encoder_direction;
            host_state->parameter_values[2] = drive->output_encoder_direction;
            host_state->parameter_values[3] = drive->output_direction_ready ? 1.0f : 0.0f;
            host_state->parameter_values[4] = drive_config.pole_pairs;
            host_state->parameter_values[5] = drive_config.ratio;
            host_state->parameter_values[6] = 1.0f;
            host_state->parameter_values[7] = 1.0f;
            break;
        default:
            status = 2u;
            break;
        }
    if (status == 1u && write) {
        drive->config = drive_config;
        if (host_state->parameter_group == 3u) {
            drive->observer.config = drive_config.speed_observer;
            drive->observer.pole_rad_s =
                6.28318530717958647692f * drive_config.speed_observer.bandwidth_hz;
        }
    }

    host_state->parameter_status = status;
    host_state->parameter_sequence = host_state->parameter_request;
}
