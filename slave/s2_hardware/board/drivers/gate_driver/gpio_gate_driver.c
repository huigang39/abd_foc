#include "gate_driver.h"

#include "gpio.h"
#include "platform.h"

static GateDriverConfig config;
static bool started;

static bool gpio_gate_start(const GateDriverConfig *configuration) {
    started = false;
    if (!configuration || configuration->pin >= 32u)
        return false;
    if (!gpio_output_start(configuration->port, configuration->pin, !configuration->enable_high))
        return false;
    config = *configuration;
    started = true;
    return true;
}

PLATFORM_RAMFUNC static bool gpio_gate_set_enabled(bool enabled) {
    if (!started)
        return false;
    gpio_write(config.port, config.pin, enabled == config.enable_high);
    return enabled;
}

static bool gpio_gate_ready(void) {
    return started;
}

PLATFORM_RAMFUNC static bool gpio_gate_fault(void) {
    return false;
}

static void gpio_gate_service(uint32_t now_us) {
    (void)now_us;
}

const GateDriverOps gpio_gate_driver_ops = {
    .start = gpio_gate_start,
    .set_enabled = gpio_gate_set_enabled,
    .ready = gpio_gate_ready,
    .fault = gpio_gate_fault,
    .service = gpio_gate_service,
};
