    if (!usable) {
        state->elapsed_since_valid_s = interval;
        return output(state, false);
    }
    const float measured_velocity = (float)(wrap_phase(measured - state->phase_rad) / interval);
    const float alpha = -expm1f(-pole * interval);
    const float velocity =
        state->velocity_rad_s + alpha * (measured_velocity - state->velocity_rad_s);
    const double phase = wrap_phase(measured);
