#include "gate_driver.h"
#include "platform.h"

static const GateDriverOps *active_driver;

bool gate_driver_start(const GateDriverConfig *config) {
    active_driver = 0;
    if (!config || config->model >= gate_driver_driver_count)
        return false;
    const GateDriverOps *driver = gate_driver_drivers[config->model];
    if (!driver || !driver->start || !driver->start(config))
        return false;
    active_driver = driver;
    return true;
}

PLATFORM_RAMFUNC bool gate_driver_set_enabled(bool enabled) {
    return active_driver && active_driver->set_enabled && active_driver->set_enabled(enabled);
}

bool gate_driver_ready(void) {
    return active_driver && active_driver->ready && active_driver->ready();
}

PLATFORM_RAMFUNC bool gate_driver_fault(void) {
    return !active_driver || (active_driver->fault && active_driver->fault());
}

void gate_driver_service(uint32_t now_us) {
    if (active_driver && active_driver->service)
        active_driver->service(now_us);
}
