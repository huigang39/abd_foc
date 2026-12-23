    if (config->supported_modes & 2u)
        capabilities |= HOST_CAPABILITY_VELOCITY;
    if (config->pd_enabled && (config->supported_modes & 4u))
        capabilities |= HOST_CAPABILITY_PD;
