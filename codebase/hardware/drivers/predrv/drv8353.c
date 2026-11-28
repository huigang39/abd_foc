#include "predrv.h"

#include "gpio.h"

static PredrvConfig config;
static bool started;

bool predrv_start(const PredrvConfig *configuration) {
    started = false;
    if (!configuration || configuration->pin >= 16u) return false;
    if (!gpio_output_start(configuration->port, configuration->pin, !configuration->enable_high)) return false;
    config = *configuration;
    started = true;
    return true;
}

void predrv_set_enabled(bool enabled) {
    if (!started) return;
    gpio_write(config.port, config.pin, enabled == config.enable_high);
}
