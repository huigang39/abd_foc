#include "hardware_service.h"
#include <string.h>

_Static_assert(sizeof(HardwareCommand) <= CORE_EXCHANGE_WORDS * 4u, "hardware command capacity");
_Static_assert(sizeof(HardwareTelemetry) <= CORE_EXCHANGE_WORDS * 4u,
               "hardware telemetry capacity");

bool hardware_service_init(HardwareService *service,
                           HardwareTransport *transport,
                           const HardwareServiceOps *ops,
                           uint32_t timeout_us) {
    if (!service)
        return false;
    memset(service, 0, sizeof(*service));
    if (!transport || !ops || !ops->calibration_start || !ops->calibration_cancel ||
        !ops->calibration_status || !ops->encoder_statistics || !ops->torque_statistics ||
        !timeout_us || timeout_us >= 0x80000000u)
        return false;
    service->telemetry.session = atomic_load_explicit(&transport->session, memory_order_acquire);
    if (!service->telemetry.session)
        return false;
    service->transport = transport;
    service->ops = *ops;
    service->timeout_us = timeout_us;
    service->initialized = true;
    return true;
}

static void cancel(HardwareService *service) {
    if (!service->cancelled)
        service->ops.calibration_cancel(service->ops.context);
    service->cancelled = true;
    service->accepted = false;
}

void hardware_service_poll(HardwareService *service, uint32_t (*clock_us)(void)) {
    if (!service || !service->initialized || !clock_us)
        return;
    HardwareCommand command;
    const bool session_ready =
        atomic_load_explicit(&service->transport->session, memory_order_acquire) ==
        service->telemetry.session;
    const bool received = session_ready && core_exchange_receive(&service->transport->commands,
                                                                 &command,
                                                                 sizeof(command),
                                                                 &service->sequence);
    const uint32_t now_us = clock_us();
    if (received && command.session == service->telemetry.session) {
        const uint32_t advance =
            command.calibration_sequence - service->command.calibration_sequence;
        if (!service->received || advance < 0x80000000u) {
            const bool changed = !service->received || advance != 0;
            const bool consistent =
                changed || (command.calibrate == service->command.calibrate &&
                            command.calibration_target == service->command.calibration_target);
            if (!consistent) {
                service->command_fault = true;
            } else if (changed) {
                cancel(service);
                service->command_fault = false;
                service->telemetry.calibration = (HardwareCalibration){0};
                service->telemetry.calibration_sequence = command.calibration_sequence;
                if (command.calibrate) {
                    service->accepted = command.calibration_target <= 2u &&
                                        now_us - command.updated_us <= service->timeout_us &&
                                        service->ops.calibration_start(service->ops.context,
                                                                       command.calibration_target,
                                                                       now_us);
                    service->cancelled = !service->accepted;
                    if (!service->accepted)
                        service->telemetry.calibration = (HardwareCalibration){
                            .flags = HARDWARE_CALIBRATION_FAILED, .progress = 0xf4u << 24};
                }
            }
            if (consistent) {
                service->command = command;
                service->received = true;
            }
        }
    }
    service->telemetry.healthy = session_ready && service->received && !service->command_fault &&
                                 now_us - service->command.updated_us <= service->timeout_us;
    if (!service->telemetry.healthy) {
        const bool requested = service->received && service->command.calibrate;
        cancel(service);
        if (requested)
            service->telemetry.calibration =
                (HardwareCalibration){.flags = HARDWARE_CALIBRATION_FAILED,
                                      .progress = (service->command_fault ? 0xf4u : 0xe7u) << 24};
    } else if (service->accepted) {
        service->telemetry.calibration = service->ops.calibration_status(service->ops.context);
    }
    service->telemetry.encoder = service->ops.encoder_statistics(service->ops.context, now_us);
    service->telemetry.torque = service->ops.torque_statistics(service->ops.context, now_us);
    if (service->ops.foc_timing)
        service->telemetry.foc_timing = service->ops.foc_timing(service->ops.context, now_us);
    service->telemetry.updated_us = now_us;
    core_exchange_publish(
        &service->transport->telemetry, &service->telemetry, sizeof(service->telemetry));
}
