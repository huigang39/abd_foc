#include "variable_monitor_runtime.h"
int main(void) {
    ethercat_task_init();
    for (;;) {
        ethercat_task_poll();
        variable_monitor_poll(1, ethercat_platform_now_us());
    }
}
