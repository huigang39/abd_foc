float velocity = 0.0f;
double phase = 0.0;
if (state->config.method == 1u) {
    if (!usable) {
        state->elapsed_since_valid_s = interval;
        return output(state, false);
    }
    const float measured_velocity = (float)(wrap_phase(measured - state->phase_rad) / interval);
    const float alpha = -expm1f(-pole * interval);
    velocity = state->velocity_rad_s + alpha * (measured_velocity - state->velocity_rad_s);
    phase = wrap_phase(measured);
} else {
    const double advance = (double)state->velocity_rad_s * input.dt_s;
    if (!isfinite(advance)) {
        velocity_observer_reset(state);
        return usable ? acquire(state, wrap_phase(measured)) : output(state, false);
    }
    const double predicted = wrap_phase(state->phase_rad + advance);
    if (!usable) {
        state->phase_rad = predicted;
        state->elapsed_since_valid_s = interval;
        return output(state, false);
    }
    const float error = (float)wrap_phase(measured - predicted);
    float exponent = pole * interval;
    if (!isfinite(exponent) || exponent > 80.0f)
        exponent = 80.0f;
    const float one_minus_p = -expm1f(-exponent);
    const float alpha = one_minus_p * (2.0f - one_minus_p);
    const float velocity_gain = (one_minus_p / interval) * one_minus_p;
    velocity = state->velocity_rad_s + velocity_gain * error;
    phase = wrap_phase(predicted + (double)alpha * error);
}
