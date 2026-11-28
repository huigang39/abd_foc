#ifndef ECAT_SHARED_H
#define ECAT_SHARED_H
#include "host.h"

#define ECAT_MAILBOX ((volatile HostMailbox *)0x38000400u)
typedef struct { uint32_t operational, transport_fault, ready; } EcatStatus;
#define ABD_SHARED ((volatile EcatStatus *)0x38000600u)
#endif
