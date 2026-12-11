#include "platform.h"
#include "parameter_flash.h"
#include "board_protection.h"
extern void Reset_Handler(void);
extern int main(void);

uint32_t platform_entry(void) {
    return (uint32_t)(uintptr_t)Reset_Handler;
}

uint32_t platform_clock_hz(void) {
    return SystemCoreClock;
}

bool platform_watchdog_start(void) {
    Cy_WDT_Unlock();
    Cy_WDT_Disable();
    Cy_WDT_SetMatch(8191u);
    Cy_WDT_Enable();
    Cy_WDT_Lock();
    return Cy_WDT_IsEnabled();
}

void platform_watchdog_feed(void) {
    Cy_WDT_ClearWatchdog();
}

#if !defined(__ARMCC_VERSION)

void _start(void) {
    (void)main();
    board_emergency_stop();
    for (;;)
        __WFI();
}
#else
__asm(".global __use_no_semihosting\n");
__asm(".global __ARM_use_no_argv\n");

void _sys_exit(int status) {
    (void)status;
    board_emergency_stop();
    for (;;)
        __WFI();
}

void _ttywrch(int character) {
    (void)character;
}

char *_sys_command_string(char *command, int length) {
    (void)length;
    return command;
}
#endif

void BusFault_Handler(void) {
    board_emergency_stop();
}

void MemManage_Handler(void) {
    board_emergency_stop();
}

void UsageFault_Handler(void) {
    board_emergency_stop();
}

ParameterStorage parameter_flash_storage(void (*resume)(void)) {
    (void)resume;
    return (ParameterStorage){0};
}

bool parameter_flash_nmi(void) {
    return false;
}

bool parameter_flash_fault(uint32_t *frame) {
    (void)frame;
    return false;
}
