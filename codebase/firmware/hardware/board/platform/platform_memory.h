#ifndef ABD_HARDWARE_BOARD_PLATFORM_PLATFORM_MEMORY_H
#define ABD_HARDWARE_BOARD_PLATFORM_PLATFORM_MEMORY_H

typedef enum {
    PLATFORM_ETHERCAT_MAILBOX,
    PLATFORM_ETHERCAT_STATUS,
    PLATFORM_ECAT_ALIAS,
    PLATFORM_ETHERCAT_DIAGNOSTICS
} PlatformSharedRegion;

volatile void *platform_shared_region(PlatformSharedRegion region);

#endif
