#ifndef ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_PARK_H
#define ABD_HARDWARE_BOARD_PLATFORM_STM32H7_BOOT_PARK_H

#include "boot_start.h"
#include <stdatomic.h>

enum {
    BOOT_PARK_TAG = 0x42504b31u,
    BOOT_PARK_WAIT = 1,
    BOOT_PARK_RELEASE = 2,
    BOOT_PARK_ABORT = 3,
    BOOT_PARK_READY = 1,
    BOOT_PARK_LEAVING = 2,
    BOOT_PARK_FAILED = 3
};

typedef struct {
    _Alignas(32) _Atomic uint32_t tag;
    _Atomic uint32_t ticket, owner, command, peer_state, peer_ticket;
    BootStartEntry entry;
} BootParkShared;

typedef struct {
    BootParkShared *shared;
    BootStartPlan plan;
    BootRegion peer_application;
    uint32_t ticket, started_us, timeout_us;
    bool initialized;
} BootPark;

_Static_assert(sizeof(BootParkShared) == 64, "Boot parking mailbox size");

bool boot_park_begin(BootPark *park,
                     BootParkShared *shared,
                     const BootConfiguration *configuration,
                     uint32_t ticket,
                     uint32_t now_us,
                     uint32_t timeout_us);
bool boot_park_poll(BootPark *park, uint32_t now_us);
bool boot_park_quiescent(void *context);
bool boot_park_release(BootPark *park,
                       const BootStartEntry *entry,
                       bool (*shutdown)(void *),
                       void *context);
void boot_park_io_notify(void);
_Noreturn void boot_park_io_wait(BootParkShared *shared,
                                const BootConfiguration *configuration);

#endif
