#ifndef PLATFORM_PORT_H
#define PLATFORM_PORT_H

#include "stm32h7xx.h"
#define PLATFORM_IMAGE_ADDRESS 0x08000000u
#if __CORTEX_M == 7U && !defined(COLD_ITCM_UNIT)
#define PLATFORM_RAMFUNC __attribute__((section(".ramfunc")))
#else
#define PLATFORM_RAMFUNC
#endif

#include "cortex_m_port.h"

#endif
