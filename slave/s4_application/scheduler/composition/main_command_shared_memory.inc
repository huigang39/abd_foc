shared_memory_transport_receive(&shared_memory, &drive.config, now);
DriveCommand command = host_dual_command(&host,
                                         &host_mailbox,
                                         &shared_memory.host,
                                         &shared_memory.mailbox,
                                         now,
                                         &drive.config,
                                         &drive.previous_output);
const uint8_t comm_source = host.owner                 ? (uint8_t)EVENT_COMM_JLINK
                            : shared_memory.host.owner ? (uint8_t)EVENT_COMM_SHARED_MEMORY
                                                       : (uint8_t)EVENT_COMM_NONE;
const uint32_t comm_owner = host.owner ? host.owner : shared_memory.host.owner;
