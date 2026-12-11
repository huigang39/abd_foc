        DriveCommand command = host_dual_command(&host,
                                                 &host_mailbox,
                                                 &ethercat_host,
                                                 ETHERCAT_MAILBOX,
                                                 now,
                                                 &drive.config,
                                                 &drive.previous_output);
