canfd_transport_poll(&canfd_transport, &sdo, &drive.config, now);
DriveCommand command = host_dual_command(&host,
                                         &host_mailbox,
                                         &canfd_transport.host,
                                         &canfd_transport.mailbox,
                                         now,
                                         &drive.config,
                                         &drive.previous_output);
const uint8_t comm_source = host.owner                   ? (uint8_t)EVENT_COMM_JLINK
                            : canfd_transport.host.owner ? (uint8_t)EVENT_COMM_CANFD
                                                         : (uint8_t)EVENT_COMM_NONE;
const uint32_t comm_owner = host.owner ? host.owner : canfd_transport.host.owner;
