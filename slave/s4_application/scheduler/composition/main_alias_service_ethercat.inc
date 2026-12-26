    ethercat_alias_service(&ethercat_alias,
                           &sdo,
                           ETHERCAT_ALIAS,
                           disabled && !ETHERCAT_SHARED_STATUS->operational &&
                               !ethercat_host.calibration_requested);
