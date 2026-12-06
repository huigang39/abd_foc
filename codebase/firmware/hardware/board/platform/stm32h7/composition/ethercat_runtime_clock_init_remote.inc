    if ((RCC->CFGR & RCC_CFGR_SWS) != RCC_CFGR_SWS_PLL1)
        return false;
    if (HAL_Init() != HAL_OK)
        return false;
