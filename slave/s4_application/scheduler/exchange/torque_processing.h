#ifndef TORQUE_PROCESSING_H
#define TORQUE_PROCESSING_H

#include "core_call.h"
#include "torque_dob.h"
#include "harmonic_reducer_torque_harmonic.h"
#include "friction.h"

typedef enum {
    TORQUE_PROCESS_FILTER = 1,
    TORQUE_PROCESS_DOB,
    TORQUE_PROCESS_FRICTION,
    TORQUE_PROCESS_HARMONIC_REDUCER_TORQUE_HARMONIC
} TorqueProcessingOperation;

typedef struct {
    TorqueFilterConfig config;
    TorqueFilterState state;
    float value, motor_velocity, dt;
} TorqueFilterRequest;

typedef struct {
    TorqueFilterState state;
    float output;
} TorqueFilterResponse;

typedef struct {
    TorqueDobConfig config;
    TorqueFilterConfig filter;
    TorqueDobState state;
    float actual, sensor, output_velocity, motor_velocity, friction, limit, dt;
    uint32_t limited;
} TorqueDobRequest;

typedef struct {
    TorqueDobState state;
    float output;
} TorqueDobResponse;

typedef struct {
    FrictionConfig config;
    FrictionState state;
    float velocity, dt;
    float reference;
    uint32_t reference_valid;
} TorqueFrictionRequest;

typedef struct {
    FrictionState state;
    float output;
} TorqueFrictionResponse;

typedef struct {
    HarmonicReducerTorqueHarmonicConfig config;
    float phase, velocity, output_phase, output_velocity, dt;
} HarmonicReducerTorqueHarmonicRequest;

bool torque_processing_execute(void *context,
                               uint32_t operation,
                               const void *input,
                               size_t input_bytes,
                               void *output,
                               size_t *output_bytes);

#endif
