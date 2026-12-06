/*******************************************************************************
 * File Name: cycfg_routing.h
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

#if !defined(CYCFG_ROUTING_H)
#define CYCFG_ROUTING_H

#include "cycfg_notices.h"

#if defined(__cplusplus)
extern "C" {
#endif /* defined(__cplusplus) */

#define ioss_0_port_1_pin_2_HSIOM P1_2_DEBUG600_CLK_SWJ_SWCLK_TCLK
#define ioss_0_port_1_pin_3_HSIOM P1_3_DEBUG600_SWJ_SWDIO_TMS
#define ioss_0_port_2_pin_2_HSIOM P2_2_PERI_TR_IO_OUTPUT8
#define ioss_0_port_2_pin_3_HSIOM P2_3_PERI_TR_IO_OUTPUT9
#define ioss_0_port_4_pin_0_HSIOM P4_0_PERI_TR_IO_OUTPUT14
#define ioss_0_port_4_pin_1_HSIOM P4_1_PERI_TR_IO_OUTPUT15
#define ioss_0_port_4_pin_2_HSIOM P4_2_PERI_TR_IO_OUTPUT16
#define ioss_0_port_4_pin_3_HSIOM P4_3_PERI_TR_IO_OUTPUT17
#define ioss_0_port_4_pin_4_HSIOM P4_4_PERI_TR_IO_OUTPUT18
#define ioss_0_port_4_pin_5_HSIOM P4_5_PERI_TR_IO_OUTPUT19
#define ioss_0_port_6_pin_0_HSIOM P6_0_SCB3_SPI_MOSI
#define ioss_0_port_6_pin_1_HSIOM P6_1_SCB3_SPI_MISO
#define ioss_0_port_6_pin_2_HSIOM P6_2_SCB3_SPI_CLK
#define ioss_0_port_6_pin_3_HSIOM P6_3_SCB3_SPI_SELECT0
#define ioss_0_port_7_pin_0_HSIOM P7_0_SCB2_UART_CTS
#define ioss_0_port_7_pin_1_HSIOM P7_1_SCB2_UART_TX
#define ioss_0_port_7_pin_2_HSIOM P7_2_SCB2_UART_RX
#define ioss_0_port_8_pin_2_HSIOM P8_2_CANFD0_TTCAN_RX0
#define ioss_0_port_8_pin_3_HSIOM P8_3_CANFD0_TTCAN_TX0
#define ioss_0_port_9_pin_0_HSIOM P9_0_SCB0_UART_CTS
#define ioss_0_port_9_pin_2_HSIOM P9_2_SCB0_UART_RX
#define ioss_0_port_9_pin_3_HSIOM P9_3_SCB0_UART_TX
#define pass_0_input_trigger_0_tr_a_in_0_TRIGGER_OUT TRIG_OUT_MUX_14_PASS_TR_A_IN0
#define pass_0_output_level_trigger_0_tr_level_out_0_TRIGGER_IN TRIG_IN_MUX_9_PASS_LEVEL0
#define PWM_ADC_reload_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN13
#define PWM_ADC_tr_out1_0_TRIGGER_IN_0 TRIG_IN_MUX_10_TCPWM0_GRP1_OUT1_3
#define PWM_ADC_tr_out1_0_TRIGGER_IN_1 TRIG_IN_MUX_14_TCPWM0_GRP1_OUT1_3
#define PWM_Encode_reload_0_TRIGGER_OUT TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT7_TR4_IN
#define PWM_START_tr_out0_0_TRIGGER_IN TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_4
#define PWM_START_tr_out1_0_TRIGGER_IN TRIG_IN_MUX_10_TCPWM0_GRP1_OUT1_4
#define PWM_SW1_capture0_0_TRIGGER_OUT TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT5_TR4_IN
#define PWM_SW1_tr_line_compl_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_261
#define PWM_SW1_tr_out0_0_TRIGGER_IN TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_5
#define PWM_SW3_capture0_0_TRIGGER_OUT TRIG_OUT_MUX_12_TCPWM0_GRP1_CNT6_TR4_IN
#define PWM_SW3_tr_line_compl_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_262
#define PWM_SW3_tr_out0_0_TRIGGER_IN TRIG_IN_MUX_12_TCPWM0_GRP1_OUT0_6
#define PWM_U_capture0_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN12
#define PWM_U_reload_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN13
#define PWM_U_stop_0_TRIGGER_OUT TRIG_OUT_MUX_9_TCPWM0_TR_IN3
#define PWM_U_tr_line_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_256
#define PWM_U_tr_line_compl_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_256
#define PWM_V_capture0_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN12
#define PWM_V_reload_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN13
#define PWM_V_stop_0_TRIGGER_OUT TRIG_OUT_MUX_9_TCPWM0_TR_IN3
#define PWM_V_tr_line_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_257
#define PWM_V_tr_line_compl_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_257
#define PWM_W_capture0_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN12
#define PWM_W_reload_0_TRIGGER_OUT TRIG_OUT_MUX_10_TCPWM0_TR_IN13
#define PWM_W_stop_0_TRIGGER_OUT TRIG_OUT_MUX_9_TCPWM0_TR_IN3
#define PWM_W_tr_line_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_258
#define PWM_W_tr_line_compl_0_TRIGGER_IN TRIG_IN_MUX_2_TCPWM0_GRP1_LINE_COMPL_258
#define PWMUH_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT15
#define PWMUL_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT14
#define PWMVH_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT17
#define PWMVL_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT16
#define PWMWH_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT19
#define PWMWL_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT18
#define SW1_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT9
#define SW3_digital_out_0_TRIGGER_OUT TRIG_OUT_MUX_2_HSIOM_TR_IO_OUTPUT8
#define TCPWM0_GRP1_CNT0_CAPTURE0_VALUE 0x11
#define TCPWM0_GRP1_CNT0_RELOAD_VALUE 0x12
#define TCPWM0_GRP1_CNT0_STOP_VALUE 0x8
#define TCPWM0_GRP1_CNT1_CAPTURE0_VALUE 0x11
#define TCPWM0_GRP1_CNT1_RELOAD_VALUE 0x12
#define TCPWM0_GRP1_CNT1_STOP_VALUE 0x8
#define TCPWM0_GRP1_CNT2_CAPTURE0_VALUE 0x11
#define TCPWM0_GRP1_CNT2_RELOAD_VALUE 0x12
#define TCPWM0_GRP1_CNT2_STOP_VALUE 0x8
#define TCPWM0_GRP1_CNT3_RELOAD_VALUE 0x12
#define TCPWM0_GRP1_CNT5_CAPTURE0_VALUE 0x4
#define TCPWM0_GRP1_CNT6_CAPTURE0_VALUE 0x4
#define TCPWM0_GRP1_CNT7_RELOAD_VALUE 0x4

void init_cycfg_routing(void);

#if defined(__cplusplus)
}
#endif /* defined(__cplusplus) */

#endif /* CYCFG_ROUTING_H */
