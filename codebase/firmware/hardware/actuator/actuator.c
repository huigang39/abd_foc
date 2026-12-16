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

static float interpolate_branch(const float *x, const float *y, uint32_t count, float value) {
    const bool positive = value > 0;
    const uint32_t end = positive ? count - 1u : 0u;
    if (fabsf(value) >= fabsf(x[end]))
        return y[end];

    uint32_t lower = 0, upper = count;
    while (lower < upper) {
        const uint32_t mid = lower + (upper - lower) / 2u;
        if (x[mid] < value)
            lower = mid + 1u;
        else
            upper = mid;
    }
    if (lower < count && x[lower] == value)
        return y[lower];
    const uint32_t outer = positive ? lower : lower - 1u;
    double inner_x = 0, inner_y = 0;
    if ((positive && lower && x[lower - 1u] > 0) ||
        (!positive && lower < count && x[lower] < 0)) {
        const uint32_t inner = positive ? lower - 1u : lower;
        inner_x = x[inner];
        inner_y = y[inner];
    }
    const double weight = ((double)value - inner_x) / (x[outer] - inner_x);
    return (float)((1.0 - weight) * inner_y + weight * y[outer]);
}

static float interpolate(const float *x, const float *y, uint32_t count, float value) {
    if (value == 0)
        return 0;
    if (count == 1u || (count == 2u && (x[0] == 0 || x[1] == 0))) {
        const uint32_t single = x[0] == 0 ? 1u : 0u;
        return (float)((double)value * y[single] / x[single]);
    }
    const bool mirror = (value < 0 && x[0] >= 0) || (value > 0 && x[count - 1u] <= 0);
    return mirror ? -interpolate_branch(x, y, count, -value)
                  : interpolate_branch(x, y, count, value);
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
