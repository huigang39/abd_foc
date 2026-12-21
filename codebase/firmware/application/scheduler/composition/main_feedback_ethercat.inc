        ethercat_host.completed_calibrations = parameters.completed_calibrations;
        if (!ethercat_host.parameter_sequence)
            ethercat_host.parameter_values[5] = calibration_telemetry_angle(&drive);
        host_feedback(&ethercat_host,
                      ETHERCAT_MAILBOX,
                      &drive.sample.frame,
                      &drive.config,
                      &feedback);
