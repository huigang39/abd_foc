#ifndef ABD_APPLICATION_SCHEDULER_APPLICATION_RUNTIME_H
#define ABD_APPLICATION_SCHEDULER_APPLICATION_RUNTIME_H

#include "current_transport.h"
#include "hardware_transport.h"
#include "parameter_flash.h"

bool application_runtime_init(CurrentTransport *current,
                              HardwareTransport *hardware,
                              ParameterStorage storage,
                              uint32_t session,
                              uint32_t feedback_timeout_us,
                              uint32_t hardware_timeout_us,
                              uint32_t (*clock_us)(void),
                              void (*temperature_poll)(void),
                              void (*communication_poll)(void));
const struct DriveConfig *application_runtime_config(void);
void application_runtime_poll(void);
void application_runtime_resume(void);
void application_runtime_refresh_clock(void);
void application_runtime_maintenance(void);
void application_runtime_prepare_storage(void);

#endif
