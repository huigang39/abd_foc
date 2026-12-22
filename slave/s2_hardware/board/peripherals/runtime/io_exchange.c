#include "io_exchange.h"

bool io_exchange(HardwareTransport *transport,
                 const IoCommand *command,
                 IoStatus *status,
                 uint32_t now_us,
                 uint32_t timeout_us) {
    if (!transport || !status)
        return false;
    if (command)
        (void)core_exchange_publish(&transport->commands, command, sizeof(*command));
    HardwareTelemetry telemetry = {0};
    uint32_t sequence = 0u;
    if (!core_exchange_receive(&transport->telemetry, &telemetry, sizeof(telemetry), &sequence)) {
        status->received = false;
        status->healthy = false;
        status->protection_tripped = false;
        return false;
    }
    status->telemetry = telemetry;
    status->received = true;
    const uint32_t age = now_us - telemetry.updated_us;
    status->healthy = telemetry.healthy && (timeout_us == 0u || age <= timeout_us);
    status->protection_tripped = telemetry.foc_timing.overruns > 0u;
    return true;
}
