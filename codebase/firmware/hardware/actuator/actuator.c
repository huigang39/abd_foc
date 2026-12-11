#include "actuator.h"
#include <math.h>
#include <stddef.h>

bool actuator_torque_validate(const TorqueCalibration *calibration) {
    if (calibration == NULL || calibration->count > ACTUATOR_TORQUE_POINTS)
        return false;
    if (!calibration->count)
        return true;
    bool measured = false;
    for (uint32_t i = 0; i < calibration->count; ++i) {
        const float x = calibration->current_a[i], y = calibration->torque_nm[i];
        if (!isfinite(x) || !isfinite(y) || (x == 0) != (y == 0) || (x < 0) != (y < 0) ||
            (i && (x <= calibration->current_a[i - 1u] || y <= calibration->torque_nm[i - 1u])))
            return false;
        measured |= x != 0;
    }
    return measured;
}

static float interpolate(const float *x, const float *y, uint32_t point_count, float value) {
    if (value == 0)
        return 0;
    uint32_t nonzero = 0, single = 0;
    for (uint32_t i = 0; i < point_count; ++i)
        if (x[i] != 0) {
            ++nonzero;
            single = i;
        }

    if (nonzero == 1)
        return (float)((double)value * y[single] / x[single]);
    const bool mirror = (value < 0 && x[0] >= 0) || (value > 0 && x[point_count - 1u] <= 0);
    if (mirror)
        value = -value;
    double previous_x = 0, previous_y = 0;
    float result = 0;
    for (uint32_t step = 0; step < point_count; ++step) {
        const uint32_t i = value > 0 ? step : point_count - 1u - step;
        if (x[i] == 0 || (x[i] > 0) != (value > 0))
            continue;
        result = y[i];
        if (fabsf(value) <= fabsf(x[i])) {
            const double weight = ((double)value - previous_x) / (x[i] - previous_x);
            result = (float)((1.0 - weight) * previous_y + weight * y[i]);
            break;
        }
        previous_x = x[i];
        previous_y = y[i];
    }
    return mirror ? -result : result;
}

bool actuator_effort_limits(const TorqueCalibration *calibration,
                            float limit,
                            float *low,
                            float *high) {
    if (!low || !high || !actuator_torque_validate(calibration) || !isfinite(limit) ||
        limit <= 0.0f)
        return false;
    *low = calibration->count
               ? interpolate(
                     calibration->current_a, calibration->torque_nm, calibration->count, -limit)
               : -limit;
    *high =
        calibration->count
            ? interpolate(calibration->current_a, calibration->torque_nm, calibration->count, limit)
            : limit;
    return isfinite(*low) && isfinite(*high) && *low < 0 && *high > 0;
}

bool actuator_effort_to_current(const TorqueCalibration *calibration,
                                float effort,
                                float limit,
                                float *iq) {
    if (iq)
        *iq = 0.0f;
    if (!iq || !actuator_torque_validate(calibration) || !isfinite(effort) || !isfinite(limit) ||
        limit <= 0.0f)
        return false;
    const float current =
        calibration->count
            ? interpolate(
                  calibration->torque_nm, calibration->current_a, calibration->count, effort)
            : effort;
    *iq = fmaxf(-limit, fminf(limit, current));
    return true;
}

bool actuator_current_to_effort(const TorqueCalibration *calibration,
                                float current,
                                float *effort) {
    if (!effort || !actuator_torque_validate(calibration) || !isfinite(current))
        return false;
    *effort = calibration->count
                  ? interpolate(
                        calibration->current_a, calibration->torque_nm, calibration->count, current)
                  : current;
    return isfinite(*effort);
}

float actuator_mechanical_angle(float angle_rad, float direction) {
    if (!isfinite(angle_rad))
        return 0.0f;
    const float tau = 6.28318530717958647692f;
    const float angle = fmodf(angle_rad * direction, tau);
    return angle < 0.0f ? angle + tau : angle;
}

float actuator_electrical_angle(float motor_angle_rad,
                                float direction,
                                float pole_pairs,
                                float electrical_offset_rad) {
    return remainderf(direction * motor_angle_rad * pole_pairs - electrical_offset_rad,
                      6.28318530717958647692f);
}

float actuator_output_from_motor(float value, float ratio) {
    return value / ratio;
}

float actuator_motor_from_output(float value, float ratio) {
    return value * ratio;
}

float actuator_electromagnetic_torque(float pole_pairs,
                                      float flux_wb,
                                      float inductance_d_h,
                                      float inductance_q_h,
                                      float id_a,
                                      float iq_a) {
    return 1.5f * pole_pairs * (flux_wb + (inductance_d_h - inductance_q_h) * id_a) * iq_a;
}
