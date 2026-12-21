#include "host.h"
#include "calibration.h"
#include <math.h>
#include <string.h>

static void apply_pdo_tuning(HostState *host_state, DriveState *drive, const DriveConfig *limits) {
    const uint32_t mask = host_state->pdo_tuning_mask;
    float staged[HOST_TUNING_SLOT_COUNT];
    for (unsigned i = 0u; i < HOST_TUNING_SLOT_COUNT; ++i)
        staged[i] = host_state->pdo_tuning_values[i];
    host_state->pdo_tuning_mask = 0u;
    if (!mask || (mask & ~HOST_TUNING_MASK_ALL) != 0u || drive->calibrating ||
        host_state->calibration_requested || host_state->reset_pending)
        return;

    DriveConfig next = drive->config;
    if (mask & HOST_TUNING_PD_KP) {
        if (!limits->pd_enabled || !isfinite(staged[0]) || staged[0] < 0.0f || staged[0] > 1000.0f)
            return;
        next.pd_kp = staged[0];
    }
    if (mask & HOST_TUNING_PD_KD) {
        if (!limits->pd_enabled || !isfinite(staged[1]) || staged[1] < 0.0f || staged[1] > 1000.0f)
            return;
        next.pd_kd = staged[1];
    }
    if (mask & (HOST_TUNING_VELOCITY_KP | HOST_TUNING_VELOCITY_KI)) {
#ifdef ABD_ALGORITHMS_CONTROL_LOOP_SPEED_CONTROLLER_H
        if (mask & HOST_TUNING_VELOCITY_KP) {
            if (!isfinite(staged[2]) || staged[2] < 0.0f || staged[2] > 1000.0f)
                return;
            next.speed.kp = staged[2];
        }
        if (mask & HOST_TUNING_VELOCITY_KI) {
            if (!isfinite(staged[3]) || staged[3] < 0.0f || staged[3] > 1000.0f)
                return;
            next.speed.ki = staged[3];
        }
#else
        return;
#endif
    }
    if (mask & HOST_TUNING_POSITION_KP) {
        const uint32_t pos_modes =
            CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_CSP);
        if (!(limits->supported_modes & pos_modes) || !isfinite(staged[4]) || staged[4] < 0.0f ||
            staged[4] > 1000.0f)
            return;
        next.position.kp = staged[4];
    }
    const bool want_torque_enable = (mask & HOST_TUNING_TORQUE_LOOP_ENABLE) != 0u;
    const bool want_torque_disable = (mask & HOST_TUNING_TORQUE_LOOP_DISABLE) != 0u;
    if (want_torque_enable && want_torque_disable)
        return;
    if (want_torque_enable || want_torque_disable) {
        if (!torque_controller_configured(&limits->torque.controller))
            return;
        next.torque.controller.enabled = want_torque_enable;
    }
    if (mask & (HOST_TUNING_TORQUE_KT | HOST_TUNING_TORQUE_KS | HOST_TUNING_TORQUE_KV)) {
        if (!torque_controller_configured(&limits->torque.controller))
            return;
        if (mask & HOST_TUNING_TORQUE_KT) {
            if (!isfinite(staged[5]) || staged[5] < 0.0f || staged[5] > 1000.0f)
                return;
            next.torque.controller.kt = staged[5];
        }
        if (mask & HOST_TUNING_TORQUE_KS) {
            if (!isfinite(staged[6]) || staged[6] < 0.0f || staged[6] > 100.0f)
                return;
            next.torque.controller.ks = staged[6];
        }
        if (mask & HOST_TUNING_TORQUE_KV) {
            if (!isfinite(staged[7]) || staged[7] < 0.0f || staged[7] > 1000.0f)
                return;
            next.torque.controller.kv = staged[7];
        }
        if (!torque_controller_validate(&next.torque.controller))
            return;
    }
    if (mask & HOST_TUNING_TORQUE_LIMIT) {
        if (!(torque_controller_configured(&limits->torque.controller) ||
              limits->torque_calibration.count != 0u) ||
            !isfinite(staged[8]) || staged[8] < 0.0f || staged[8] > 1e6f)
            return;
        next.torque.controller.limit_nm = staged[8];
        if (!torque_controller_validate(&next.torque.controller))
            return;
    }
    if (drive->config.torque.controller.enabled != next.torque.controller.enabled)
        torque_control_transition_loop(&drive->torque, &next.torque);
    drive->config = next;
}

void host_parameters(HostState *host_state, DriveState *drive, const DriveConfig *limits) {
    if (!host_state || !drive || !limits || !drive->configured || !host_state->owner ||
        host_state->timed_out || host_state->command_bad)
        return;
    if (host_state->pdo_tuning_mask)
        apply_pdo_tuning(host_state, drive, limits);
    if (!host_state->parameter_request ||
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
                if (!isfinite(v[0]) || v[0] <= drive_config.modulation.duty_min || v[0] > 1.0f) {
                    status = 3u;
                    break;
                }
                drive_config.modulation.duty_max = v[0];
            }
            host_state->parameter_values[0] = drive_config.modulation.duty_max;
            break;
#include "composition/host_parameters_motion_parameters.inc"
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
#include "composition/host_parameters_calibration_backup.inc"
        default:
            status = 2u;
            break;
        }
    if (status == 1u && write) {
        drive->config = drive_config;
#include "composition/host_parameters_feedback_update.inc"
    }

    host_state->parameter_status = status;
    host_state->parameter_sequence = host_state->parameter_request;
}
