#ifndef ABD_HARDWARE_BOARD_PLATFORM_ETHERCAT_PLATFORM_H
#define ABD_HARDWARE_BOARD_PLATFORM_ETHERCAT_PLATFORM_H

#include <stdint.h>
#include <stdbool.h>
bool ethercat_platform_init(void);
uint32_t ethercat_platform_now_us(void);
uint32_t ethercat_platform_now_ms(void);
void ethercat_platform_flash_wait(void);
_Noreturn void ethercat_platform_halt(void);
_Noreturn void ethercat_platform_restart(void);

#endif
