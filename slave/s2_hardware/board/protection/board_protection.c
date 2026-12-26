#include "board_protection.h"
#include "board_peripherals.h"
#include "platform.h"

void board_emergency_stop(void) {
    (void)platform_irq_save();
    board_gate_off();
    for (;;) {
        platform_wait_for_interrupt();
    }
}
