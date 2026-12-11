#ifndef ABD_BOOTLOADER_BOOT_TRIAL_H
#define ABD_BOOTLOADER_BOOT_TRIAL_H

#include "bootloader.h"
#include <stdatomic.h>

enum {
    BOOT_TRIAL_TAG = 0x42545231u,
    BOOT_TRIAL_TICKET_BYTES = 220
};

typedef enum {
    BOOT_TRIAL_NONE,
    BOOT_TRIAL_WAITING,
    BOOT_TRIAL_RESET_REQUIRED,
    BOOT_TRIAL_REJECTED
} BootTrialState;

typedef struct {
    _Alignas(32) _Atomic uint32_t tag;
    uint8_t ticket[BOOT_TRIAL_TICKET_BYTES];
    _Atomic uint32_t ready[BOOT_MAX_IMAGES];
} BootTrialShared;

_Static_assert(sizeof(BootTrialShared) == 256, "Boot confirmation mailbox size");
_Static_assert(offsetof(BootTrialShared, ready) == 224, "Boot confirmation response offset");
_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "Boot confirmation requires lock-free words");

void boot_trial_clear(BootTrialShared *shared);
bool boot_trial_prepare(BootTrialShared *shared, const Bootloader *loader);
BootTrialState boot_trial_ready(BootTrialShared *shared,
                                const BootConfiguration *configuration,
                                uint32_t core,
                                uint32_t image_address,
                                bool healthy);
BootResult boot_trial_confirm(Bootloader *loader, BootTrialShared *shared);

#endif
