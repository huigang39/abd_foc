    ethercat_alias_init(&ethercat_alias, &parameters, ETHERCAT_ALIAS);
    platform_fence();
    ETHERCAT_SHARED_STATUS->ready = 1;
    platform_fence();
