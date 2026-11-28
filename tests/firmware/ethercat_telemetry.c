#include "ecat_bridge.h"
#include <assert.h>
#include <stdio.h>

int main(void) {
    HostState state;
    HostMailbox mailbox;
    host_init(&state, &mailbox);
    DriveConfig config = {.current = {.current_limit_a = 2}, .ratio = 51};
    DriveFrame frame = {.motor_valid = true, .motor_angle_rad = 1, .bus_v = 48};
    DriveOutput out = {.offset_ready = true, .alignment_ready = true, .iq_a = 0.42f};
    AbdCommand pending = {.mode = -10, .sequence = 7, .iq = 0.8f};
    AbdFeedback feedback;
    ecat_publish(&mailbox, 123, &pending, 1);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.command_echo.magic == 0);
    DriveCommand command = host_command(&state, &mailbox, 1000, &config, &out);
    assert(command.valid && command.iq_a == 0.8f);
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.command_echo.magic == 0x31444d43u);
    assert(feedback.command_echo.iq_a == 0.8f && feedback.feedback.iq == 0.42f);
    assert(feedback.command_echo.mode == -10 && feedback.command_echo.flags == 3);
    assert(feedback.command_echo.commit == mailbox.commit);
    pending.iq = 1.2f;
    pending.controlword = 6;
    pending.sequence++;
    ecat_publish(&mailbox, 123, &pending, 1);
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.command_echo.iq_a == 0.8f && feedback.command_echo.controlword == 0);
    command = host_command(&state, &mailbox, 2000, &config, &out);
    assert(command.valid);
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.command_echo.iq_a == 1.2f && feedback.command_echo.controlword == 6);
    const uint32_t accepted = feedback.command_echo.commit;
    pending.iq = 3.0f;
    pending.sequence++;
    ecat_publish(&mailbox, 123, &pending, 1);
    command = host_command(&state, &mailbox, 3000, &config, &out);
    assert(!command.valid);
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.command_echo.iq_a == 1.2f && feedback.command_echo.commit == accepted);
    assert(feedback.command_echo.flags == 1);
    AbdFeedback previous = feedback;
    mailbox.publication |= 1u;
    mailbox.command_echo.iq_a = 99;
    assert(!ecat_read_feedback(&mailbox, &feedback));
    assert(memcmp(&previous, &feedback, sizeof(feedback)) == 0);
    out.faults = FAULT_CALIBRATION_OUTPUT | FAULT_CALIBRATION_COHERENCE;
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(mailbox.feedback.faults == out.faults);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.feedback.faults == out.faults);
    config.fault_enabled_mask = FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE;
    out.faults = FAULT_MOTOR_TEMPERATURE;
    out.warnings = config.fault_enabled_mask;
    host_feedback(&state, &mailbox, &frame, &config, &out);
    assert(ecat_read_feedback(&mailbox, &feedback));
    assert(feedback.feedback.faults == FAULT_MOTOR_TEMPERATURE);
    assert(feedback.feedback.statusword == (8u | 0xc080u));
    assert((feedback.command_echo.reserved_word & 0x0600u) == 0x0600u);
    puts("EtherCAT MCU command echo, rejection and coherent feedback: PASS");
    return 0;
}
