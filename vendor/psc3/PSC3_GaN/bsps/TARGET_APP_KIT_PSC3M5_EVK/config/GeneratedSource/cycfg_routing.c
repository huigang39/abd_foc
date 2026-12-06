/*******************************************************************************
 * File Name: cycfg_routing.c
 *
 * Description:
 * Establishes all necessary connections between hardware elements.
 * This file was automatically generated and should not be modified.
 * Configurator Backend 3.50.0
 * device-db 4.41.0.11271
 * mtb-pdl-cat1 3.14.0.38372
 *
 *******************************************************************************
 * Copyright 2026 Cypress Semiconductor Corporation (an Infineon company) or
 * an affiliate of Cypress Semiconductor Corporation.
 * SPDX-License-Identifier: Apache-2.0
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 ******************************************************************************/

#include "cycfg_routing.h"
#include "cy_trigmux.h"
#include "stdbool.h"
#include "cy_device_headers.h"

void init_cycfg_routing(void)
{
    Cy_TrigMux_Connect(TRIG_IN_MUX_10_TCPWM0_GRP1_OUT1_3, TRIG_OUT_MUX_10_TCPWM0_TR_IN12, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_10_TCPWM0_GRP1_OUT1_4, TRIG_OUT_MUX_10_TCPWM0_TR_IN13, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_4, TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT7_TR4_IN, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_5, TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT5_TR4_IN, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_6, TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT6_TR4_IN, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_14_TCPWM0_GRP1_OUT1_3, TRIG_OUT_MUX_14_PASS_TR_A_IN0, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_256, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT15, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_257, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT17, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_258, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT19, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_256, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT14, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_257, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT16, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_258, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT18, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_261, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT9, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_262, TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT8, false, TRIGGER_TYPE_LEVEL);
    Cy_TrigMux_Connect(TRIG_IN_MUX_9_PASS_LEVEL0, TRIG_OUT_MUX_9_TCPWM0_TR_IN3, false, TRIGGER_TYPE_LEVEL);
}
