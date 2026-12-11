#include "composition/ethercat_runtime.inc"

_Noreturn void ethercat_platform_restart(void) {
    NVIC_SystemReset();
}
