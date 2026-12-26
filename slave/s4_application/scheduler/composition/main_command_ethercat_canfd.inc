canfd_transport_poll(&canfd_transport, &sdo, &drive.config, now);
const HostPort ports[] = {{&host, &host_mailbox},
                          {&ethercat_host, ETHERCAT_MAILBOX},
                          {&canfd_transport.host, &canfd_transport.mailbox}};
DriveCommand command = host_group_command(
    ports, sizeof ports / sizeof ports[0], now, &drive.config, &drive.previous_output);
const uint8_t comm_source = host.owner                   ? (uint8_t)EVENT_COMM_JLINK
                            : ethercat_host.owner        ? (uint8_t)EVENT_COMM_ETHERCAT
                            : canfd_transport.host.owner ? (uint8_t)EVENT_COMM_CANFD
                                                         : (uint8_t)EVENT_COMM_NONE;
const uint32_t comm_owner = host.owner            ? host.owner
                            : ethercat_host.owner ? ethercat_host.owner
                                                  : canfd_transport.host.owner;
