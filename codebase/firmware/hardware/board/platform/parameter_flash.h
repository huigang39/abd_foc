#ifndef ABD_HARDWARE_BOARD_PLATFORM_PARAMETER_FLASH_H
#define ABD_HARDWARE_BOARD_PLATFORM_PARAMETER_FLASH_H

#include "parameter_store.h"
ParameterStorage parameter_flash_storage(void (*resume)(void));
bool parameter_flash_nmi(void);
bool parameter_flash_fault(uint32_t *frame);

#endif
