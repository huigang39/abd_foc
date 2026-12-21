#include "gate_driver.h"

#include "gpio.h"
#include "platform.h"

static GateDriverConfig config;
static bool started;

bool gate_driver_start(const GateDriverConfig *configuration) {
    started = false;
    if (!configuration || configuration->pin >= 16u)
        return false;
    if (!gpio_output_start(configuration->port, configuration->pin, !configuration->enable_high))
        return false;
    config = *configuration;
    started = true;
    return true;
}

PLATFORM_RAMFUNC bool gate_driver_set_enabled(bool enabled) {
    if (!started)
        return false;
    gpio_write(config.port, config.pin, enabled == config.enable_high);
    return enabled;
}

bool gate_driver_ready(void) {
    return started;
}

PLATFORM_RAMFUNC bool gate_driver_fault(void) {
    return false;
}

void gate_driver_service(uint32_t now_us) {
    (void)now_us;
}
