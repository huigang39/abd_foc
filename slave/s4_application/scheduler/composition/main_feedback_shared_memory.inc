        shared_memory.host.completed_calibrations = sdo.completed_calibrations;
        shared_memory_transport_feedback(
            &shared_memory, &drive.sample.frame, &drive.config, &feedback);
