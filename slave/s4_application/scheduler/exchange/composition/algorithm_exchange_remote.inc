static CoreCallClient algorithm_client;

bool algorithm_exchange_init(CoreCallTransport *transport,
                             uint32_t deadline_us,
                             uint32_t (*clock_us)(void),
                             void (*notify)(void *context),
                             void *context) {
    return core_call_client_init(
        &algorithm_client, transport, deadline_us, clock_us, notify, context);
}

bool algorithm_filter_step(const TorqueFilterConfig *config,
                           TorqueFilterState *state,
                           float value,
                           float motor_velocity,
                           float dt,
                           float *output) {
    if (!output)
        return false;
    *output = 0;
    if (!config || !state)
        return false;
    const TorqueFilterRequest request = {.config = *config,
                                         .state = *state,
                                         .value = value,
                                         .motor_velocity = motor_velocity,
                                         .dt = dt};
    TorqueFilterResponse response;
    if (core_call_invoke(&algorithm_client,
                         TORQUE_PROCESS_FILTER,
                         &request,
                         sizeof(request),
                         &response,
                         sizeof(response)) != CORE_CALL_OK)
        return false;
    *state = response.state;
    *output = response.output;
    return true;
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
    if (!output)
        return false;
    *output = 0;
    if (!config || !filter || !state)
        return false;
    const TorqueDobRequest request = {.config = *config,
                                      .filter = *filter,
                                      .state = *state,
                                      .actual = actual,
                                      .sensor = sensor,
                                      .output_velocity = output_velocity,
                                      .motor_velocity = motor_velocity,
                                      .friction = friction,
                                      .limit = limit,
                                      .limited = limited ? 1u : 0u,
                                      .dt = dt};
    TorqueDobResponse response;
    if (core_call_invoke(&algorithm_client,
                         TORQUE_PROCESS_DOB,
                         &request,
                         sizeof(request),
                         &response,
                         sizeof(response)) != CORE_CALL_OK)
        return false;
    *state = response.state;
    *output = response.output;
    return true;
}

bool algorithm_friction_step(const FrictionConfig *config,
                             FrictionState *state,
                             float velocity,
                             float reference,
                             bool reference_valid,
                             float dt,
                             float *output) {
    if (!output)
        return false;
    *output = 0;
    if (!config || !state)
        return false;
    const TorqueFrictionRequest request = {.config = *config,
                                           .state = *state,
                                           .velocity = velocity,
                                           .dt = dt,
                                           .reference = reference,
                                           .reference_valid = reference_valid};
    TorqueFrictionResponse response;
    if (core_call_invoke(&algorithm_client,
                         TORQUE_PROCESS_FRICTION,
                         &request,
                         sizeof(request),
                         &response,
                         sizeof(response)) != CORE_CALL_OK)
        return false;
    *state = response.state;
    *output = response.output;
    return true;
}

bool algorithm_harmonic_reducer_torque_harmonic_correction(
    const HarmonicReducerTorqueHarmonicConfig *config,
    float phase,
    float velocity,
    float output_phase,
    float output_velocity,
    float dt,
    float *output) {
    if (!output)
        return false;
    *output = 0;
    if (!config)
        return false;
    const HarmonicReducerTorqueHarmonicRequest request = {.config = *config,
                                                          .phase = phase,
                                                          .velocity = velocity,
                                                          .output_phase = output_phase,
                                                          .output_velocity = output_velocity,
                                                          .dt = dt};
    return core_call_invoke(&algorithm_client,
                            TORQUE_PROCESS_HARMONIC_REDUCER_TORQUE_HARMONIC,
                            &request,
                            sizeof(request),
                            output,
                            sizeof(*output)) == CORE_CALL_OK;
}
