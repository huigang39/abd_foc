DriveCommand command =
    host_command(&host, &host_mailbox, now, &drive.config, &drive.previous_output);
const uint8_t comm_source = host.owner ? (uint8_t)EVENT_COMM_JLINK : (uint8_t)EVENT_COMM_NONE;
const uint32_t comm_owner = host.owner;
