#include "s_curve.h"
#include <math.h>

static void append(SCurve *curve, double duration, double end_rate) {
    if (duration > 0.0 && isfinite(duration) && isfinite(end_rate) && curve->count < S_CURVE_PHASES)
        curve->phases[curve->count++] = (CurvePhase){duration, end_rate};
}

static void begin(SCurve *curve, double value, double target) {
    if (!curve->count) {
        curve->value = value;
        curve->rate = 0;
    }
    curve->target = target;
    curve->index = 0;
    curve->count = 0;
}

static double advance(SCurve *curve, double dt) {
    double distance = 0;
    while (dt > 0 && curve->index < curve->count) {
        CurvePhase *phase = &curve->phases[curve->index];
        const double t = fmin(dt, phase->duration);
        const double change = phase->end_rate - curve->rate;
        const double delta =
            t == phase->duration || change == 0 ? change : change * (t / phase->duration);
        distance += (curve->value + (0.5 * curve->rate + delta / 6.0) * t) * t;
        curve->value += (curve->rate + 0.5 * delta) * t;
        phase->duration -= t;
        dt -= t;
        if (phase->duration == 0) {
            curve->rate = phase->end_rate;
            ++curve->index;
        } else {
            curve->rate += delta;
        }
    }
    if (curve->index == curve->count)
        curve->count = 0;
    return distance;
}

static double rate_limit(double value, double rate, double up, double down) {
    return value * rate >= 0 ? up : down;
}

static void ramp(SCurve *curve, double delta, double rate, double limit, double smoothing) {
    if (delta == 0)
        return;
    const double jerk = limit / smoothing;
    const double initial = fabs(rate);
    const double peak = fmin(limit, sqrt(jerk * fabs(delta) + 0.5 * initial * initial));
    const double signed_peak = copysign(peak, delta);
    append(curve, (peak - initial) / jerk, signed_peak);
    if (peak == limit)
        append(curve,
               (fabs(delta) - (peak * peak - 0.5 * initial * initial) / jerk) / peak,
               signed_peak);
    append(curve, peak / jerk, 0);
}

static void plan_ramp(SCurve *curve, double target, double up, double down, double smoothing) {
    double value = curve->value, rate = curve->rate;
    if (rate != 0) {
        const double t = fabs(rate) * smoothing / rate_limit(value, rate, up, down);
        const double release = 0.5 * rate * t;
        const double next = value * target < 0 ? 0 : target;
        if ((next - value - release) * rate <= 0) {
            append(curve, t, 0);
            value += release;
            rate = 0;
        }
    }
    if (value * target < 0) {
        ramp(curve, -value, rate, down, smoothing);
        value = 0;
        rate = 0;
    }
    ramp(curve, target - value, rate, fabs(target) > fabs(value) ? up : down, smoothing);
}

float s_curve_ramp(SCurve *curve,
                   float value,
                   float target,
                   float acceleration,
                   float deceleration,
                   double smoothing,
                   float dt) {
    if (!curve || !isfinite(value) || !isfinite(target) || !isfinite(acceleration) ||
        acceleration <= 0.0f || !isfinite(deceleration) || deceleration <= 0.0f ||
        !isfinite(smoothing) || smoothing <= 0.0 || !isfinite(dt) || dt < 0.0f)
        return value;
    if (!curve->count && value == target)
        return target;
    if (!curve->count || curve->target != target) {
        begin(curve, value, target);
        plan_ramp(curve, target, acceleration, deceleration, smoothing);
    }
    advance(curve, dt);
    return curve->count ? (float)curve->value : target;
}

static double duration(double delta, double limit, double smoothing) {
    return fabs(delta) / limit + smoothing;
}

static void transition(SCurve *curve, double delta, double time, double smoothing) {
    const double edge = fmin(smoothing, 0.5 * time);
    if (!(time > edge))
        return;
    const double rate = delta / (time - edge);
    if (!isfinite(rate))
        return;
    append(curve, edge, rate);
    append(curve, time - 2.0 * edge, rate);
    append(curve, edge, 0.0);
}

static void plan_position(
    SCurve *curve, double distance, double limit, double up, double down, double smoothing) {
    double v = curve->value;
    if (curve->rate != 0) {
        const double t = fabs(curve->rate) * smoothing / rate_limit(v, curve->rate, up, down);
        append(curve, t, 0);
        distance -= (v + curve->rate * t / 3.0) * t;
        v += 0.5 * curve->rate * t;
    }
    if (v != 0) {
        const double stop = duration(v, down, smoothing);
        const double brake_distance = v * stop * 0.5;
        if (v * distance <= 0 || fabs(v) > limit || fabs(distance) < fabs(brake_distance)) {
            transition(curve, -v, stop, smoothing);
            distance -= brake_distance;
            v = 0;
        } else if (fabs(distance) <= fabs(brake_distance) + fabs(v) * smoothing) {
            append(curve, (distance - brake_distance) / v, 0);
            transition(curve, -v, stop, smoothing);
            return;
        }
    }
    if (distance == 0)
        return;
    const double velocity = fabs(v);
    const double k = 1.0 / up + 1.0 / down;
    const double span = 2 * fabs(distance) + velocity * (velocity / up - smoothing);
    const double peak = fmin(limit, span / (sqrt(smoothing * smoothing + k * span) + smoothing));
    const double rise = duration(peak - velocity, up, smoothing);
    const double fall = duration(peak, down, smoothing);
    const double travel = 0.5 * ((velocity + peak) * rise + peak * fall);
    const double cruise = copysign(peak, distance);
    transition(curve, cruise - v, rise, smoothing);
    append(curve, (fabs(distance) - travel) / peak, 0);
    transition(curve, -cruise, fall, smoothing);
}

bool s_curve_position(SCurve *curve,
                      double *position,
                      float *velocity,
                      double goal,
                      float limit,
                      float acceleration,
                      float deceleration,
                      double smoothing,
                      float dt) {
    if (!curve || !position || !velocity || !isfinite(*position) || !isfinite(*velocity) ||
        !isfinite(goal) || !isfinite(limit) || limit <= 0.0f || !isfinite(acceleration) ||
        acceleration <= 0.0f || !isfinite(deceleration) || deceleration <= 0.0f ||
        !isfinite(smoothing) || smoothing <= 0.0 || !isfinite(dt) || dt < 0.0f)
        return false;
    if (!curve->count && *position == goal && *velocity == 0)
        return true;
    if (!curve->count || curve->target != goal) {
        begin(curve, *velocity, goal);
        plan_position(curve, goal - *position, limit, acceleration, deceleration, smoothing);
    }
    *position += advance(curve, dt);
    if (!curve->count) {
        *position = goal;
        *velocity = 0;
        return true;
    }
    *velocity = (float)curve->value;
    return false;
}
