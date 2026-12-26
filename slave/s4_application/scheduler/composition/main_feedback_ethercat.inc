        ethercat_host.completed_calibrations = sdo.completed_calibrations;
        if (!ethercat_host.tuning_sequence)
            ethercat_host.tuning_values[5] = calibration_telemetry_angle(&drive);
        host_feedback(&ethercat_host,
                      ETHERCAT_MAILBOX,
                      &drive.sample.frame,
                      &drive.config,
                      &feedback);
