#ifndef ABD_ALGORITHMS_OBSERVER_TORQUE_PROCESSING_H
#define ABD_ALGORITHMS_OBSERVER_TORQUE_PROCESSING_H

#include "core_call.h"
#include "torque_dob.h"
#include "torque_harmonic.h"
#include "friction.h"

typedef enum {
    TORQUE_PROCESS_FILTER = 1,
    TORQUE_PROCESS_DOB,
    TORQUE_PROCESS_FRICTION,
    TORQUE_PROCESS_HARMONIC
} TorqueProcessingOperation;

typedef struct {
    TorqueFilterConfig config;
    TorqueFilterState state;
    float value, motor_speed, dt;
} TorqueFilterRequest;

typedef struct {
    TorqueFilterState state;
    float output;
} TorqueFilterResponse;

typedef struct {
    TorqueDobConfig config;
    TorqueFilterConfig filter;
    TorqueDobState state;
    float actual, sensor, output_speed, motor_speed, friction, limit, dt;
    uint32_t limited;
} TorqueDobRequest;

typedef struct {
    TorqueDobState state;
    float output;
} TorqueDobResponse;

typedef struct {
    FrictionConfig config;
    FrictionState state;
    float speed, dt;
    float reference;
    uint32_t reference_valid;
} TorqueFrictionRequest;

typedef struct {
    FrictionState state;
    float output;
} TorqueFrictionResponse;

typedef struct {
    TorqueHarmonicConfig config;
    float phase, speed, dt;
} TorqueHarmonicRequest;

bool torque_processing_execute(void *context,
                               uint32_t operation,
                               const void *input,
                               size_t input_bytes,
                               void *output,
                               size_t *output_bytes);

#endif
