    parameters_service(&parameters,
                       &drive,
                       &project_config,
                       &canfd_transport.param_mailbox,
                       1,
                       canfd_transport.host.owner,
                       applied_parameter_revision,
                       (canfd_transport.host.owner && !canfd_transport.host.timed_out &&
                        !canfd_transport.host.command_bad) ||
                           disabled,
                       disabled);
