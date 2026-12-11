        neo_shared_memory_receive(&neo_shared, &drive.config, now);
        DriveCommand command = host_dual_command(&host,
                                                 &host_mailbox,
                                                 &neo_shared.host,
                                                 &neo_shared.mailbox,
                                                 now,
                                                 &drive.config,
                                                 &drive.previous_output);
