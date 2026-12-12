        canfd_transport_poll(&canfd_transport, &parameters, &drive.config, now);
        DriveCommand command = host_dual_command(&host,
                                                 &host_mailbox,
                                                 &canfd_transport.host,
                                                 &canfd_transport.mailbox,
                                                 now,
                                                 &drive.config,
                                                 &drive.previous_output);
