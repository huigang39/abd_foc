#include "host.h"
#include <assert.h>
#include <stdio.h>
int main(void) {
    DriveConfig config = {.calibration_enabled = false};
    DriveFrame frame = {0}; DriveOutput out = {0};
    HostState host; HostMailbox mailbox;
    host_init(&host, &mailbox);
    host_feedback(&host, &mailbox, &frame, &config, &out);
    assert(!(mailbox.command_echo.reserved_word & HOST_CAPABILITY_CALIBRATION_BACKUP));
    assert(!(mailbox.command_echo.reserved_word & HOST_CAPABILITY_ELECTRICAL_ZERO));
    assert(mailbox.command_echo.reserved_word & HOST_CAPABILITY_PARAMETERS);
    DriveState drive = {.configured = true, .config = config};
    host.owner = 1; host.parameter_request = 1; host.parameter_operation = 1; host.parameter_group = 6;
    host_parameters(&host, &drive, &config);
    assert(host.parameter_status == 2 && host.parameter_sequence == 1);
    puts("HPM host: RAM parameters available; calibration and backup unavailable");
}
