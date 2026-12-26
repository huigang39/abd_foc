#include "board_peripherals.h"
#include "ethercat_platform.h"
#include "hpm_mchtmr_drv.h"
#include "hpm_ppor_drv.h"
#include "hpm_soc.h"
#include "platform.h"
#include "platform_memory.h"

volatile void *platform_shared_region(PlatformSharedRegion region) {
    static const uintptr_t addresses[] = {0xF0200400u, 0xF0200600u, 0xF0200620u, 0xF0200700u};
    return (unsigned)region < sizeof(addresses) / sizeof(addresses[0])
               ? (volatile void *)addresses[region]
               : (volatile void *)0;
}

bool ethercat_platform_init(void) {
    return true;
}

uint32_t ethercat_platform_uid(uint8_t output[16]) {
    return platform_uid(output);
}

uint32_t ethercat_platform_now_us(void) {
    return board_now_us();
}

uint32_t ethercat_platform_now_ms(void) {
    return (uint32_t)(mchtmr_get_count(HPM_MCHTMR) / 24000ull);
}

void ethercat_platform_flash_wait(void) {
}

_Noreturn void ethercat_platform_halt(void) {
    board_gate_off();
    (void)platform_irq_save();
    for (;;)
        platform_wait_for_interrupt();
}

_Noreturn void ethercat_platform_restart(void) {
    board_gate_off();
    ppor_reset_mask_set_source_enable(HPM_PPOR, ppor_reset_software);
    ppor_sw_reset(HPM_PPOR, 24u);
    for (;;) {
    }
}
