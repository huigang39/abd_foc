#ifndef ABD_BOOTLOADER_BOOT_SERVICE_H
#define ABD_BOOTLOADER_BOOT_SERVICE_H

#include "boot_foe.h"
#include "boot_trial.h"

typedef enum {
    BOOT_SERVICE_WAITING,
    BOOT_SERVICE_BOOTSTRAP,
    BOOT_SERVICE_RECEIVING,
    BOOT_SERVICE_RECOVERY,
    BOOT_SERVICE_START,
    BOOT_SERVICE_FAILED
} BootServiceState;

typedef struct {
    size_t block_bytes;
    uint32_t transfer_timeout_us, start_delay_us, password;
    void *context;
    bool (*inspect)(void *, Bootloader *);
} BootServiceOptions;

typedef struct {
    Bootloader loader;
    BootFoe foe;
    BootTrialShared *trial;
    BootServiceOptions options;
    uint32_t updated_us;
    BootServiceState state;
    bool initialized, evaluated, busy;
} BootService;

BootResult boot_service_open(BootService *service,
                             const BootConfiguration *configuration,
                             BootStorage storage,
                             BootTrialShared *trial,
                             BootServiceOptions options,
                             bool retained,
                             uint32_t now_us);
size_t boot_service_receive(BootService *service,
                            bool bootstrap,
                            uint32_t now_us,
                            const void *packet,
                            size_t bytes,
                            uint8_t response[6]);
BootServiceState
boot_service_poll(BootService *service, bool bootstrap, bool mailbox_idle, uint32_t now_us);

#endif
