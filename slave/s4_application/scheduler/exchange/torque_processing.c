#include "torque_processing.h"
#include <string.h>

_Static_assert(sizeof(TorqueFilterRequest) <= CORE_CALL_WORDS * 4u, "filter call capacity");
_Static_assert(sizeof(TorqueDobRequest) <= CORE_CALL_WORDS * 4u, "observer call capacity");
_Static_assert(sizeof(TorqueFrictionRequest) <= CORE_CALL_WORDS * 4u, "friction call capacity");
_Static_assert(sizeof(HarmonicReducerTorqueHarmonicRequest) <= CORE_CALL_WORDS * 4u,
               "harmonic call capacity");

bool torque_processing_execute(void *context,
                               uint32_t operation,
                               const void *input,
                               size_t input_bytes,
                               void *output,
                               size_t *output_bytes) {
    (void)context;
    if (!input || !output || !output_bytes)
        return false;
    switch (operation) {
    case TORQUE_PROCESS_FILTER: {
        TorqueFilterRequest request;
        TorqueFilterResponse response;
        if (input_bytes != sizeof(request) || *output_bytes < sizeof(response))
            return false;
        memcpy(&request, input, sizeof(request));
        response.state = request.state;
        if (!torque_filter_validate(&request.config) || !torque_filter_step(&request.config,
                                                                            &response.state,
                                                                            request.value,
                                                                            request.motor_velocity,
                                                                            request.dt,
                                                                            &response.output))
            return false;
        memcpy(output, &response, sizeof(response));
        *output_bytes = sizeof(response);
        return true;
    }
    case TORQUE_PROCESS_DOB: {
        TorqueDobRequest request;
        TorqueDobResponse response;
        if (input_bytes != sizeof(request) || *output_bytes < sizeof(response))
            return false;
        memcpy(&request, input, sizeof(request));
        response.state = request.state;
        if (request.limited > 1 || !torque_dob_validate(&request.config) ||
            !torque_filter_validate(&request.filter) ||
            !torque_dob_step(&request.config,
                             &request.filter,
                             &response.state,
                             request.actual,
                             request.sensor,
                             request.output_velocity,
                             request.motor_velocity,
                             request.friction,
                             request.limit,
                             request.limited != 0,
                             request.dt,
                             &response.output))
            return false;
        memcpy(output, &response, sizeof(response));
        *output_bytes = sizeof(response);
        return true;
    }
    case TORQUE_PROCESS_FRICTION: {
        TorqueFrictionRequest request;
        TorqueFrictionResponse response;
        if (input_bytes != sizeof(request) || *output_bytes < sizeof(response))
            return false;
        memcpy(&request, input, sizeof(request));
        response.state = request.state;
        if (request.reference_valid > 1 || !friction_validate(&request.config) ||
            !friction_step(&request.config,
                           &response.state,
                           request.velocity,
                           request.reference,
                           request.reference_valid != 0,
                           request.dt,
                           &response.output))
            return false;
        memcpy(output, &response, sizeof(response));
        *output_bytes = sizeof(response);
        return true;
    }
    case TORQUE_PROCESS_HARMONIC_REDUCER_TORQUE_HARMONIC: {
        HarmonicReducerTorqueHarmonicRequest request;
        float response;
        if (input_bytes != sizeof(request) || *output_bytes < sizeof(response))
            return false;
        memcpy(&request, input, sizeof(request));
        if (!harmonic_reducer_torque_harmonic_validate(&request.config) ||
            !harmonic_reducer_torque_harmonic_correction(&request.config,
                                                         request.phase,
                                                         request.velocity,
                                                         request.output_phase,
                                                         request.output_velocity,
                                                         request.dt,
                                                         &response))
            return false;
        memcpy(output, &response, sizeof(response));
        *output_bytes = sizeof(response);
        return true;
    }
    default:
        return false;
    }
}
