#ifndef APPLICATION_RUNTIME_H
#define APPLICATION_RUNTIME_H

#include "current_transport.h"
#include "hardware_transport.h"
#include "flash_storage.h"
#include "boot_handoff.h"

bool application_runtime_init(CurrentTransport *current,
                              HardwareTransport *hardware,
                              FlashStorage storage,
                              uint32_t session,
                              uint32_t feedback_timeout_us,
                              uint32_t hardware_timeout_us,
                              uint32_t (*clock_us)(void),
                              void (*temperature_poll)(void),
                              void (*communication_poll)(void));
void application_runtime_accept_boot_handoff(const BootHandoff *handoff);
BootReason application_runtime_boot_reason(void);
uint32_t application_runtime_image_version(void);
const struct DriveConfig *application_runtime_config(void);
void application_runtime_poll(void);
bool application_runtime_set_feedback_reader(CurrentFeedbackReader reader);
void application_runtime_resume(void);
void application_runtime_refresh_clock(void);
void application_runtime_maintenance(void);
void application_runtime_prepare_storage(void);

#endif
