        canfd_transport.host.completed_calibrations = sdo.completed_calibrations;
        canfd_transport_feedback(
            &canfd_transport, &drive.sample.frame, &drive.config, &feedback, now);
