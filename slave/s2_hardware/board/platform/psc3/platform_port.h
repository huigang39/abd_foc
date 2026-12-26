#ifndef PLATFORM_PORT_H
#define PLATFORM_PORT_H

#include "cy_pdl.h"
#define PLATFORM_IMAGE_ADDRESS 0x32000000u
#define PLATFORM_RAMFUNC __attribute__((section(".cy_ramfunc")))

#include "cortex_m_port.h"

#endif
