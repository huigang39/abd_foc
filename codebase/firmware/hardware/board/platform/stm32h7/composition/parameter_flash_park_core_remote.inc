    if (!PARK_REQUEST) {
        park_started = HAL_GetTick();
        PARK_REQUEST = 1;
        __DMB();
    }
    if (PARK_ACK == 1)
        return 1;
    return (uint32_t)(HAL_GetTick() - park_started) > 100u ? -1 : 0;
