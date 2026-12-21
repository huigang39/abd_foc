#ifndef ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_RUNTIME_H
#define ABD_ALGORITHMS_CURRENT_LOOP_CURRENT_RUNTIME_H

#include "current_transport.h"

bool current_runtime_init(CurrentTransport *transport,
                          uint32_t deadline_us,
                          uint32_t budget_us,
                          uint32_t (*clock_us)(void),
                          const float adc_scale[3],
                          uint32_t offset_samples);
void current_runtime_notify(void *context);
bool current_runtime_execute(const CurrentRequest *request, CurrentResponse *response);
void current_runtime_stop(void);
bool current_runtime_resume(void);

#endif
