#ifndef ABD_APPLICATION_SCHEDULER_ALGORITHM_EXCHANGE_H
#define ABD_APPLICATION_SCHEDULER_ALGORITHM_EXCHANGE_H

#include "torque_processing.h"

bool algorithm_exchange_init(CoreCallTransport *transport,
                             uint32_t deadline_us,
                             uint32_t (*clock_us)(void),
                             void (*notify)(void *context),
                             void *context);
bool algorithm_filter_step(const TorqueFilterConfig *config,
                           TorqueFilterState *state,
                           float value,
                           float motor_speed,
                           float dt,
                           float *output);
bool algorithm_dob_step(const TorqueDobConfig *config,
                        const TorqueFilterConfig *filter,
                        TorqueDobState *state,
                        float actual,
                        float sensor,
                        float output_speed,
                        float motor_speed,
                        float friction,
                        float limit,
                        bool limited,
                        float dt,
                        float *output);
bool algorithm_friction_step(const FrictionConfig *config,
                             FrictionState *state,
                             float speed,
                             float reference,
                             bool reference_valid,
                             float dt,
                             float *output);
bool algorithm_harmonic_correction(const TorqueHarmonicConfig *config,
                                   float phase,
                                   float speed,
                                   float output_phase,
                                   float output_speed,
                                   float dt,
                                   float *output);

#endif
