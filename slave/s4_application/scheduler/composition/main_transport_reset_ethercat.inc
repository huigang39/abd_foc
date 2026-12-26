    ETHERCAT_SHARED_STATUS->ready = 0;
    ETHERCAT_SHARED_STATUS->operational = 0;
    ETHERCAT_SHARED_STATUS->transport_fault = 0;
    ETHERCAT_SHARED_DIAGNOSTICS->diagnostics_sequence = 1u;
    for (unsigned i = 0; i < 47; ++i)
        ETHERCAT_SHARED_DIAGNOSTICS->diagnostics[i] = 0u;
    platform_fence();
    ETHERCAT_SHARED_DIAGNOSTICS->diagnostics_sequence = 0u;
