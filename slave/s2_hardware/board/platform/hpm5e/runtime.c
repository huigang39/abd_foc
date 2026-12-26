#include "hpm_clock_drv.h"
#include "hpm_ewdg_drv.h"
#include "hpm_otp_table.h"
#include "hpm_soc.h"
#include "platform.h"
#include "board_protection.h"

extern uint32_t _start[];

uint32_t platform_entry(void) {
    return (uint32_t)(uintptr_t)_start;
}

uint32_t platform_uid(uint8_t output[16]) {
    for (unsigned i = 0u; i < 4u; ++i) {
        const uint32_t word = HPM_OTP->SHADOW[OTP_TABLE_UUID_OFFSET + i];
        output[4u * i + 0u] = (uint8_t)(word & 0xffu);
        output[4u * i + 1u] = (uint8_t)((word >> 8) & 0xffu);
        output[4u * i + 2u] = (uint8_t)((word >> 16) & 0xffu);
        output[4u * i + 3u] = (uint8_t)((word >> 24) & 0xffu);
    }
    return 16u;
}

const void *platform_boot_handoff(void) {
    return (const void *)(uintptr_t)0xF0207F00u;
}

uint32_t platform_clock_hz(void) {
    return clock_get_frequency(clock_cpu0);
}

bool platform_watchdog_start(void) {
    clock_add_to_group(clock_watchdog0, 0);
    ewdg_config_t c;
    ewdg_get_default_config(HPM_EWDG0, &c);
    clock_set_wdg_source(clock_watchdog0, clk_wdg_src_osc32k);
    c.cnt_src_freq = clock_get_frequency(clock_watchdog0);
    c.enable_watchdog = true;
    c.ctrl_config.keep_running_in_debug_mode = true;
    c.ctrl_config.use_lowlevel_timeout = false;
    c.ctrl_config.timeout_interrupt_us = 200000;
    c.ctrl_config.timeout_reset_us = 250000;
    c.int_rst_config.enable_timeout_reset = true;
    return ewdg_init(HPM_EWDG0, &c) == status_success;
}

void platform_watchdog_feed(void) {
    (void)ewdg_refresh(HPM_EWDG0);
}

long exception_handler(long cause, long epc) {
    (void)cause;
    (void)epc;
    board_emergency_stop();
    return 0;
}
