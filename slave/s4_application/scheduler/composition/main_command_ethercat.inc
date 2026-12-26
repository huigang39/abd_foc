DriveCommand command = host_dual_command(&host,
                                         &host_mailbox,
                                         &ethercat_host,
                                         ETHERCAT_MAILBOX,
                                         now,
                                         &drive.config,
                                         &drive.previous_output);
const uint8_t comm_source = host.owner            ? (uint8_t)EVENT_COMM_JLINK
                            : ethercat_host.owner ? (uint8_t)EVENT_COMM_ETHERCAT
                                                  : (uint8_t)EVENT_COMM_NONE;
const uint32_t comm_owner = host.owner ? host.owner : ethercat_host.owner;
