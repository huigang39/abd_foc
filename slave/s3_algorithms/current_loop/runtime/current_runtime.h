#ifndef CURRENT_RUNTIME_H
#define CURRENT_RUNTIME_H

#include "current_transport.h"

typedef struct {
    float adc_current_scale_a[3];
    uint32_t offset_samples;
    uint32_t sample_period_us;
    uint32_t current_divider;
    uint32_t control_interval_limit_us;
    uint32_t foc_max_overruns;
    float adc_offset_tolerance;
    float adc_rail;
    float deadtime_fraction;
} CurrentRuntimeOverrides;

bool current_runtime_init(CurrentTransport *transport,
                          uint32_t deadline_us,
                          uint32_t budget_us,
                          uint32_t (*clock_us)(void),
                          const CurrentRuntimeOverrides *overrides);
void current_runtime_notify(void *context);
bool current_runtime_execute(const CurrentRequest *request, CurrentResponse *response);
bool current_runtime_execute_direct(const DriveFrame *frame,
                                    const DriveSetpoint *setpoint,
                                    uint32_t session,
                                    uint32_t cycle,
                                    uint32_t diagnostics_request,
                                    uint32_t timebase_revision,
                                    bool force_disable,
                                    CurrentResponse *response,
                                    bool copy_sample,
                                    bool ref_updated);
const DriveSample *current_runtime_sample(void);
void current_runtime_stop(void);
bool current_runtime_resume(void);

#endif
