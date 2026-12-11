    ethercat_alias_service(&ethercat_alias,
                           &parameters,
                           ETHERCAT_ALIAS,
                           disabled && !ETHERCAT_SHARED_STATUS->operational &&
                               !ethercat_host.calibration_requested);
