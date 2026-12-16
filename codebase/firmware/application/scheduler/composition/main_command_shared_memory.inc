        shared_memory_transport_receive(&shared_memory, &drive.config, now);
        DriveCommand command = host_dual_command(&host,
                                                 &host_mailbox,
                                                 &shared_memory.host,
                                                 &shared_memory.mailbox,
                                                 now,
                                                 &drive.config,
                                                 &drive.previous_output);
