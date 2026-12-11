#ifndef ABD_HARDWARE_BOARD_PLATFORM_CORE_SHARED_H
#define ABD_HARDWARE_BOARD_PLATFORM_CORE_SHARED_H

#include "core_session.h"
#include "core_call.h"
#include "core_maintenance.h"
#include "current_transport.h"
#include "hardware_transport.h"

#define CORE_SHARED_CAPACITY 16384u

typedef struct {
    CoreSessionTransport session;
    CurrentTransport current;
    HardwareTransport hardware;
    CoreCallTransport algorithms;
    CoreMaintenanceTransport maintenance;
} CoreShared;

_Static_assert(sizeof(CoreShared) == 11404u, "shared control transport ABI");
_Static_assert(sizeof(CoreShared) <= CORE_SHARED_CAPACITY, "shared control transport capacity");

#endif
