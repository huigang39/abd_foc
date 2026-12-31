bool algorithm_exchange_init(CoreCallTransport *transport,
                             uint32_t deadline_us,
                             uint32_t (*clock_us)(void),
                             void (*notify)(void *context),
                             void *context) {
    (void)deadline_us;
    (void)clock_us;
    (void)notify;
    (void)context;
    return transport == 0;
}

bool algorithm_filter_step(const TorqueFilterConfig *config,
                           TorqueFilterState *state,
                           float value,
                           float motor_velocity,
                           float dt,
                           float *output) {
    return torque_filter_step(config, state, value, motor_velocity, dt, output);
}

bool algorithm_dob_step(const TorqueDobConfig *config,
                        const TorqueFilterConfig *filter,
                        TorqueDobState *state,
                        float actual,
                        float sensor,
                        float output_velocity,
                        float motor_velocity,
                        float friction,
                        float limit,
                        bool limited,
                        float dt,
                        float *output) {
    return torque_dob_step(config,
                           filter,
                           state,
                           actual,
                           sensor,
                           output_velocity,
                           motor_velocity,
                           friction,
                           limit,
                           limited,
                           dt,
                           output);
}

bool algorithm_friction_step(const FrictionConfig *config,
                             FrictionState *state,
                             float velocity,
                             float reference,
                             bool reference_valid,
                             float dt,
                             float *output) {
    return friction_step(config, state, velocity, reference, reference_valid, dt, output);
}

bool algorithm_harmonic_reducer_torque_harmonic_correction(
    const HarmonicReducerTorqueHarmonicConfig *config,
    float phase,
    float velocity,
    float output_phase,
    float output_velocity,
    float dt,
    float *output) {
    return harmonic_reducer_torque_harmonic_correction(
        config, phase, velocity, output_phase, output_velocity, dt, output);
}
