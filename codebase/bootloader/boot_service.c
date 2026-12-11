#include "boot_service.h"

static BootResult reload(BootService *service) {
    const BootConfiguration configuration = service->loader.configuration;
    const BootStorage storage = service->loader.storage;
    return boot_initialize(&service->loader, &configuration, storage);
}

static bool initialize_receiver(BootService *service) {
    return boot_foe_init(&service->foe,
                         &service->loader,
                         service->options.block_bytes,
                         service->options.transfer_timeout_us,
                         service->options.password);
}

BootResult boot_service_open(BootService *service,
                             const BootConfiguration *configuration,
                             BootStorage storage,
                             BootTrialShared *trial,
                             BootServiceOptions options,
                             bool retained,
                             uint32_t now_us) {
    if (!service)
        return BOOT_INVALID_STATE;
    *service = (BootService){
        .trial = trial, .options = options, .updated_us = now_us, .state = BOOT_SERVICE_FAILED};
    if (!trial || (uintptr_t)trial % _Alignof(BootTrialShared) || !options.inspect ||
        !options.start_delay_us || options.start_delay_us > INT32_MAX ||
        !initialize_receiver(service))
        return BOOT_INVALID_LAYOUT;
    if (!retained)
        boot_trial_clear(trial);
    BootResult result = boot_initialize(&service->loader, configuration, storage);
    if (retained && result == BOOT_OK) {
        const BootResult confirmed = boot_trial_confirm(&service->loader, trial);
        if (confirmed == BOOT_STORAGE_ERROR || confirmed == BOOT_READ_ONLY)
            return confirmed;
        if (service->loader.result != BOOT_OK)
            result = reload(service);
    }
    if (result != BOOT_OK && result != BOOT_RECOVERY)
        return result;
    boot_trial_clear(trial);
    service->initialized = true;
    service->state = result == BOOT_RECOVERY ? BOOT_SERVICE_RECOVERY : BOOT_SERVICE_WAITING;
    return result;
}

size_t boot_service_receive(BootService *service,
                            bool bootstrap,
                            uint32_t now_us,
                            const void *packet,
                            size_t bytes,
                            uint8_t response[6]) {
    if (!service || !service->initialized || service->busy ||
        service->state == BOOT_SERVICE_START || !packet || !response)
        return 0;
    service->busy = true;
    boot_foe_poll(&service->foe, now_us);
    if (!service->foe.active && !service->foe.complete && service->loader.result != BOOT_OK &&
        service->loader.result != BOOT_RECOVERY)
        (void)reload(service);
    const size_t count =
        boot_foe_receive(&service->foe, bootstrap, now_us, packet, bytes, response);
    service->updated_us = now_us;
    service->evaluated = false;
    service->state = service->foe.active ? BOOT_SERVICE_RECEIVING : BOOT_SERVICE_WAITING;
    service->busy = false;
    return count;
}

BootServiceState
boot_service_poll(BootService *service, bool bootstrap, bool mailbox_idle, uint32_t now_us) {
    if (!service || !service->initialized)
        return BOOT_SERVICE_FAILED;
    if (service->busy || service->state == BOOT_SERVICE_START)
        return service->state;
    boot_foe_poll(&service->foe, now_us);
    if (bootstrap || !mailbox_idle) {
        service->updated_us = now_us;
        service->evaluated = false;
        service->state = service->foe.active ? BOOT_SERVICE_RECEIVING
                         : bootstrap         ? BOOT_SERVICE_BOOTSTRAP
                                             : BOOT_SERVICE_WAITING;
        return service->state;
    }
    if (service->foe.active || service->foe.complete) {
        boot_receive_abort(&service->loader);
        (void)initialize_receiver(service);
        service->updated_us = now_us;
        service->evaluated = false;
        service->state = BOOT_SERVICE_WAITING;
    }
    if (service->evaluated ||
        (uint32_t)(now_us - service->updated_us) < service->options.start_delay_us)
        return service->state;
    service->busy = true;
    service->evaluated = true;
    BootResult result = reload(service);
    if (result == BOOT_OK)
        result = boot_resume(&service->loader);
    if (result == BOOT_OK &&
        !service->options.inspect(service->options.context, &service->loader)) {
        result = boot_reject_start(&service->loader);
        if (result == BOOT_OK &&
            !service->options.inspect(service->options.context, &service->loader))
            result = boot_reject_start(&service->loader);
    }
    if (result == BOOT_OK) {
        BootManifest manifest;
        result = boot_prepare_start(&service->loader, &manifest);
        if (result == BOOT_OK && !boot_trial_prepare(service->trial, &service->loader))
            result = BOOT_INVALID_STATE;
    }
    service->state = result == BOOT_OK         ? BOOT_SERVICE_START
                     : result == BOOT_RECOVERY ? BOOT_SERVICE_RECOVERY
                                               : BOOT_SERVICE_FAILED;
    service->busy = false;
    return service->state;
}
