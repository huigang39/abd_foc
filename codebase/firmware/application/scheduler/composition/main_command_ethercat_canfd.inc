        canfd_transport_poll(&canfd_transport, &parameters, &drive.config, now);
        const HostPort ports[] = {
            {&host, &host_mailbox},
            {&ethercat_host, ETHERCAT_MAILBOX},
            {&canfd_transport.host, &canfd_transport.mailbox}
        };
        DriveCommand command = host_group_command(ports, sizeof ports / sizeof ports[0],
                                                   now, &drive.config, &drive.previous_output);
