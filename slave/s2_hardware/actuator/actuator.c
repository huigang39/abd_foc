#include "actuator.h"
#include <math.h>
#include <stddef.h>

#if defined(CORE_CM7) && !defined(COLD_ITCM_UNIT)
#define ACTUATOR_FAST_FUNC __attribute__((section(".ramfunc")))
#elif defined(__HPM5E3Y__) && !defined(COLD_ITCM_UNIT)
#define ACTUATOR_FAST_FUNC __attribute__((section(".fast")))
#elif defined(__ARM_ARCH_8M_MAIN__) && !defined(__APPLE__) && !defined(__linux__) &&               \
    !defined(_WIN32)
#define ACTUATOR_FAST_FUNC __attribute__((section(".cy_ramfunc")))
#else
#define ACTUATOR_FAST_FUNC
#endif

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

bool actuator_stall_validate(const StallCurve *curve) {
    if (curve == NULL || curve->count > ACTUATOR_STALL_POINTS)
        return false;
    if (!curve->count)
        return true;
    for (uint32_t i = 0; i < curve->count; ++i) {
        const float current = curve->current_a[i];
        const float duration = curve->duration_s[i];
        if (!isfinite(current) || current <= 0.0f || !isfinite(duration) || duration <= 0.0f)
            return false;
        if (i && (current <= curve->current_a[i - 1u] || duration > curve->duration_s[i - 1u]))
            return false;
    }
    return true;
}

float actuator_stall_duration_s(const StallCurve *curve, float current_abs_a) {
    if (curve == NULL || !curve->count || curve->count > ACTUATOR_STALL_POINTS ||
        !isfinite(current_abs_a) || current_abs_a < curve->current_a[0])
        return 0.0f;
    if (curve->count == 1u || current_abs_a >= curve->current_a[curve->count - 1u])
        return curve->duration_s[curve->count - 1u];
    for (uint32_t i = 1u; i < curve->count; ++i) {
        if (current_abs_a <= curve->current_a[i]) {
            const float x0 = curve->current_a[i - 1u];
            const float x1 = curve->current_a[i];
            const float y0 = curve->duration_s[i - 1u];
            const float y1 = curve->duration_s[i];
            const float weight = (current_abs_a - x0) / (x1 - x0);
            return y0 + weight * (y1 - y0);
        }
    }
    return curve->duration_s[curve->count - 1u];
}

ACTUATOR_FAST_FUNC static float
interpolate_branch(const float *x, const float *y, uint32_t count, float value) {
    const bool positive = value > 0.0f;
    const uint32_t end = positive ? count - 1u : 0u;
    if (fabsf(value) >= fabsf(x[end]))
        return y[end];

    uint32_t lower = 0u, upper = count;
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
    float inner_x = 0.0f, inner_y = 0.0f;
    if ((positive && lower && x[lower - 1u] > 0.0f) ||
        (!positive && lower < count && x[lower] < 0.0f)) {
        const uint32_t inner = positive ? lower - 1u : lower;
        inner_x = x[inner];
        inner_y = y[inner];
    }
    const float span = x[outer] - inner_x;
    if (span == 0.0f)
        return NAN;
    const float weight = (value - inner_x) / span;
    return inner_y + weight * (y[outer] - inner_y);
}

ACTUATOR_FAST_FUNC static float
interpolate(const float *x, const float *y, uint32_t count, float value) {
    if (value == 0.0f)
        return 0.0f;
    if (count == 1u || (count == 2u && (x[0] == 0.0f || x[1] == 0.0f))) {
        const uint32_t single = x[0] == 0.0f ? 1u : 0u;
        if (x[single] == 0.0f)
            return NAN;
        return value * (y[single] / x[single]);
    }
    const bool mirror = (value < 0.0f && x[0] >= 0.0f) || (value > 0.0f && x[count - 1u] <= 0.0f);
    return mirror ? -interpolate_branch(x, y, count, -value)
                  : interpolate_branch(x, y, count, value);
}

ACTUATOR_FAST_FUNC bool actuator_effort_limits_fast(const TorqueCalibration *calibration,
                                                    float limit,
                                                    float *low,
                                                    float *high) {
    if (!low || !high || !calibration || calibration->count > ACTUATOR_TORQUE_POINTS ||
        !isfinite(limit) || limit <= 0.0f)
        return false;
    *low = calibration->count
               ? interpolate(
                     calibration->current_a, calibration->torque_nm, calibration->count, -limit)
               : -limit;
    *high =
        calibration->count
            ? interpolate(calibration->current_a, calibration->torque_nm, calibration->count, limit)
            : limit;
    return isfinite(*low) && isfinite(*high) && *low < 0.0f && *high > 0.0f;
}

bool actuator_effort_limits(const TorqueCalibration *calibration,
                            float limit,
                            float *low,
                            float *high) {
    return actuator_torque_validate(calibration) &&
           actuator_effort_limits_fast(calibration, limit, low, high);
}

ACTUATOR_FAST_FUNC bool actuator_effort_to_current_fast(const TorqueCalibration *calibration,
                                                        float effort,
                                                        float limit,
                                                        float *iq) {
    if (iq)
        *iq = 0.0f;
    if (!iq || !calibration || calibration->count > ACTUATOR_TORQUE_POINTS || !isfinite(effort) ||
        !isfinite(limit) || limit <= 0.0f)
        return false;
    const float current =
        calibration->count
            ? interpolate(
                  calibration->torque_nm, calibration->current_a, calibration->count, effort)
            : effort;
    if (!isfinite(current))
        return false;
    *iq = fmaxf(-limit, fminf(limit, current));
    return true;
}

bool actuator_effort_to_current(const TorqueCalibration *calibration,
                                float effort,
                                float limit,
                                float *iq) {
    if (iq)
        *iq = 0.0f;
    return actuator_torque_validate(calibration) &&
           actuator_effort_to_current_fast(calibration, effort, limit, iq);
}

ACTUATOR_FAST_FUNC bool actuator_current_to_effort_fast(const TorqueCalibration *calibration,
                                                        float current,
                                                        float *effort) {
    if (!effort || !calibration || calibration->count > ACTUATOR_TORQUE_POINTS ||
        !isfinite(current))
        return false;
    *effort = calibration->count
                  ? interpolate(
                        calibration->current_a, calibration->torque_nm, calibration->count, current)
                  : current;
    return isfinite(*effort);
}

bool actuator_current_to_effort(const TorqueCalibration *calibration,
                                float current,
                                float *effort) {
    return actuator_torque_validate(calibration) &&
           actuator_current_to_effort_fast(calibration, current, effort);
}

ACTUATOR_FAST_FUNC float actuator_electrical_angle(float motor_angle_rad,
                                                   float direction,
                                                   float pole_pairs,
                                                   float electrical_offset_rad) {
    static const float tau = 6.28318530717958647692f;
    static const float inverse_tau = 1.0f / 6.28318530717958647692f;
    static const float tau_high = 6.28125f;
    static const float tau_low = 6.28318530717958647692f - 6.28125f;
    const float angle = direction * motor_angle_rad * pole_pairs - electrical_offset_rad;
    if (fabsf(angle) <= 3.14159265358979323846f)
        return angle;
    if (fabsf(angle) < 3200.0f) {
        const float turns = (float)(int)(angle * inverse_tau + copysignf(0.5f, angle));
        const float wrapped = (angle - turns * tau_high) - turns * tau_low;
        if (fabsf(wrapped) < 3.14159265358979323846f)
            return wrapped == 0.0f ? copysignf(0.0f, angle) : wrapped;
    }
    return remainderf(angle, tau);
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
