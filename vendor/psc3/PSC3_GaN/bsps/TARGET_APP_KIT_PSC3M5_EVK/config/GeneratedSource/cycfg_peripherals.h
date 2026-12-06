/*******************************************************************************
 * File Name: cycfg_peripherals.h
 *
 * Description:
 * Analog configuration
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

#if !defined(CYCFG_PERIPHERALS_H)
#define CYCFG_PERIPHERALS_H

#include "cycfg_notices.h"
#include "cy_canfd.h"
#include "cy_sysclk.h"
#include "cy_hppass.h"
#include "cy_sysint.h"
#include "cy_scb_uart.h"
#include "cy_scb_spi.h"
#include "cy_tcpwm_pwm.h"
#include "cycfg_routing.h"

#if defined (CY_USING_HAL)
#include "cyhal_hwmgr.h"
#include "cyhal.h"
#endif /* defined (CY_USING_HAL) */

#if defined (COMPONENT_MTB_HAL)
#include "mtb_hal.h"
#include "mtb_hal_hw_types.h"
#include "cycfg_clocks.h"
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (CY_USING_HAL_LITE)
#include "cyhal_hw_types.h"
#endif /* defined (CY_USING_HAL_LITE) */

#if defined(__cplusplus)
extern "C" {
#endif /* defined(__cplusplus) */

#define CAN_0_ENABLED 1U
#define CAN_0_HW CANFD0
#define CAN_0_CHANNEL CANFD0_CH0
#define CAN_0_STD_ID_FILTER_ID_0 0
#define CAN_0_EXT_ID_FILTER_ID_0 0
#define CAN_0_DATA_0 0
#define CAN_0_DATA_1 1
#define CAN_0_DATA_2 2
#define CAN_0_DATA_3 3
#define CAN_0_DATA_4 4
#define CAN_0_DATA_5 5
#define CAN_0_DATA_6 6
#define CAN_0_DATA_7 7
#define CAN_0_DATA_8 8
#define CAN_0_DATA_9 9
#define CAN_0_DATA_10 10
#define CAN_0_DATA_11 11
#define CAN_0_DATA_12 12
#define CAN_0_DATA_13 13
#define CAN_0_DATA_14 14
#define CAN_0_DATA_15 15
#define CAN_0_IRQ_0 canfd_0_interrupts0_0_IRQn
#define CAN_0_IRQ_1 canfd_0_interrupts1_0_IRQn
#define CAN_0_CHANNEL_NUM 0U
#define debug600_0_ENABLED 1U
#define pass_0_ENABLED 1U
#define pass_0_ac_0_ENABLED 1U
#define pass_0_ac_0_stt_0_vstate_0_ENABLED 1U
#define pass_0_csg_0_ENABLED 1U
#define CURRENT_CSG_ENABLED 1U
#define CURRENT_CSG_SLICE_IDX 1U
#define pass_0_input_trigger_0_ENABLED 1U
#define pass_0_input_trigger_0_IDX 0U
#define pass_0_output_level_trigger_0_ENABLED 1U
#define pass_0_output_level_trigger_0_IDX 0U
#define pass_0_sar_0_ENABLED 1U
#define pass_0_sar_0_VREF 3300U
#define I_U_ENABLED 1U
#define I_U_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(0U)
#define I_U_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_0
#define I_U_CHAN_IDX 0U
#define AN_A0_CHAN_IDX 0U
#define I_V_ENABLED 1U
#define I_V_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(1U)
#define I_V_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_1
#define I_V_CHAN_IDX 1U
#define AN_A1_CHAN_IDX 1U
#define I_W_ENABLED 1U
#define I_W_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(2U)
#define I_W_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_2
#define I_W_CHAN_IDX 2U
#define AN_A2_CHAN_IDX 2U
#define VDC_ENABLED 1U
#define VDC_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(3U)
#define VDC_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_3
#define VDC_CHAN_IDX 3U
#define AN_A3_CHAN_IDX 3U
#define TEMP_ENABLED 1U
#define TEMP_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(4U)
#define TEMP_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_4
#define TEMP_CHAN_IDX 4U
#define AN_A4_CHAN_IDX 4U
#define IN_ENABLED 1U
#define IN_RSLT_PTR CY_HPPASS_SAR_CHAN_RSLT_PTR(9U)
#define IN_FIR_CHAN_IDX CY_HPPASS_FIR_CHAN_9
#define IN_CHAN_IDX 9U
#define AN_B1_CHAN_IDX 9U
#define pass_0_sar_0_dir_sampler_0_ENABLED 1U
#define pass_0_sar_0_dir_sampler_1_ENABLED 1U
#define pass_0_sar_0_dir_sampler_2_ENABLED 1U
#define pass_0_sar_0_dir_sampler_3_ENABLED 1U
#define pass_0_sar_0_dir_sampler_4_ENABLED 1U
#define pass_0_sar_0_dir_sampler_9_ENABLED 1U
#define pass_0_sar_0_seq_0_grp_0_ENABLED 1U
#define pass_0_sar_0_seq_0_grp_1_ENABLED 1U
#define UART_485_ENABLED 1U
#define UART_485_HW SCB0
#define UART_485_IRQ scb_0_interrupt_IRQn
#define UART2_485_ENABLED 1U
#define UART2_485_HW SCB2
#define UART2_485_IRQ scb_2_interrupt_IRQn
#define SPI1_ENABLED 1U
#define SPI1_HW SCB3
#define SPI1_IRQ scb_3_interrupt_IRQn
#define PWM_U_ENABLED 1U
#define PWM_U_HW TCPWM0
#define PWM_U_NUM 256UL
#define PWM_V_ENABLED 1U
#define PWM_V_HW TCPWM0
#define PWM_V_NUM 257UL
#define PWM_W_ENABLED 1U
#define PWM_W_HW TCPWM0
#define PWM_W_NUM 258UL
#define PWM_ADC_ENABLED 1U
#define PWM_ADC_HW TCPWM0
#define PWM_ADC_NUM 259UL
#define PWM_START_ENABLED 1U
#define PWM_START_HW TCPWM0
#define PWM_START_NUM 260UL
#define PWM_SW1_ENABLED 1U
#define PWM_SW1_HW TCPWM0
#define PWM_SW1_NUM 261UL
#define PWM_SW3_ENABLED 1U
#define PWM_SW3_HW TCPWM0
#define PWM_SW3_NUM 262UL
#define PWM_Encode_ENABLED 1U
#define PWM_Encode_HW TCPWM0
#define PWM_Encode_NUM 263UL
#define PWM_Encode_IRQ tcpwm_0_interrupts_263_IRQn

extern void canfd_rx_callback(bool rxFIFOMsg, uint8_t msgBufOrRxFIFONum, cy_stc_canfd_rx_buffer_t* basemsg);
extern const cy_stc_canfd_bitrate_t CAN_0_nominalBitrateConfig;
extern const cy_stc_canfd_bitrate_t CAN_0_dataBitrateConfig;
extern const cy_stc_canfd_transceiver_delay_compensation_t CAN_0_tdcConfig;
extern const cy_stc_id_filter_t CAN_0_stdIdFilter_0;
extern const cy_stc_id_filter_t CAN_0_stdIdFilters[];
extern const cy_stc_canfd_sid_filter_config_t CAN_0_sidFiltersConfig;
extern const cy_stc_canfd_f0_t CAN_0_extIdFilterF0Config_0;
extern const cy_stc_canfd_f1_t CAN_0_extIdFilterF1Config_0;
extern const cy_stc_extid_filter_t CAN_0_extIdFilter_0;
extern const cy_stc_extid_filter_t CAN_0_extIdFilters[];
extern const cy_stc_canfd_extid_filter_config_t CAN_0_extIdFiltersConfig;
extern const cy_stc_canfd_global_filter_config_t CAN_0_globalFilterConfig;
extern const cy_en_canfd_fifo_config_t CAN_0_rxFifo0Config;
extern const cy_en_canfd_fifo_config_t CAN_0_rxFifo1Config;
extern const cy_stc_canfd_config_t CAN_0_config;
extern cy_stc_canfd_t0_t CAN_0_T0RegisterBuffer_0;
extern cy_stc_canfd_t1_t CAN_0_T1RegisterBuffer_0;
extern uint32_t CAN_0_dataBuffer_0[];
extern cy_stc_canfd_tx_buffer_t CAN_0_txBuffer_0;

#if defined (CY_USING_HAL)
extern const cyhal_resource_inst_t CAN_0_obj;
#endif /* defined (CY_USING_HAL) */

extern const cy_stc_hppass_cfg_t pass_0_config;

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t pass_0_adc_hal_obj;
extern const cyhal_adc_configurator_t pass_0_adc_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_ADC)
extern const mtb_hal_adc_configurator_t pass_0_adc_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_ADC) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t pass_0_csg1_hal_obj;
extern const cyhal_comp_configurator_t pass_0_csg1_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_COMP)
extern const mtb_hal_comp_configurator_t pass_0_csg1_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_COMP) */

extern const cy_stc_hppass_ac_stt_t pass_0_ac_0_stt_0_config[];
extern cy_stc_hppass_lut_t lut_0_config;
extern cy_stc_hppass_lut_t lut_1_config;
extern const cy_stc_hppass_csg_t pass_0_csg_0_config;
extern const cy_stc_hppass_slice_t CURRENT_CSG_config;
extern const cy_stc_hppass_sar_t pass_0_sar_0_config;
extern const cy_stc_hppass_sar_chan_t I_U_config;
extern const cy_stc_hppass_sar_chan_t I_V_config;
extern const cy_stc_hppass_sar_chan_t I_W_config;
extern const cy_stc_hppass_sar_chan_t VDC_config;
extern const cy_stc_hppass_sar_chan_t TEMP_config;
extern const cy_stc_hppass_sar_chan_t IN_config;
extern const cy_stc_hppass_sar_grp_t pass_0_sar_0_seq_0_grp_0_config;
extern const cy_stc_hppass_sar_grp_t pass_0_sar_0_seq_0_grp_1_config;
extern const cy_stc_scb_uart_config_t UART_485_config;

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART_485_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t UART_485_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_uart_configurator_t UART_485_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t UART_485_clock_ref;
extern const mtb_hal_clock_t UART_485_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_UART)
extern const mtb_hal_uart_configurator_t UART_485_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_UART) */

extern const cy_stc_scb_uart_config_t UART2_485_config;

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART2_485_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t UART2_485_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_uart_configurator_t UART2_485_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t UART2_485_clock_ref;
extern const mtb_hal_clock_t UART2_485_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_UART)
extern const mtb_hal_uart_configurator_t UART2_485_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_UART) */

extern const cy_stc_scb_spi_config_t SPI1_config;

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SPI1_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t SPI1_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_spi_configurator_t SPI1_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t SPI1_clock_ref;
extern const mtb_hal_clock_t SPI1_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_SPI)
extern const mtb_hal_spi_configurator_t SPI1_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_SPI) */

extern const cy_stc_tcpwm_pwm_config_t PWM_U_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_U_clock_ref;
extern const mtb_hal_clock_t PWM_U_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_U_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_U_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_U_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_U_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_V_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_V_clock_ref;
extern const mtb_hal_clock_t PWM_V_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_V_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_V_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_V_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_V_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_W_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_W_clock_ref;
extern const mtb_hal_clock_t PWM_W_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_W_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_W_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_W_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_W_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_ADC_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_ADC_clock_ref;
extern const mtb_hal_clock_t PWM_ADC_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_ADC_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_ADC_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_ADC_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_ADC_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_START_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_START_clock_ref;
extern const mtb_hal_clock_t PWM_START_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_START_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_START_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_START_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_START_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_SW1_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_SW1_clock_ref;
extern const mtb_hal_clock_t PWM_SW1_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_SW1_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_SW1_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_SW1_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_SW1_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_SW3_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_SW3_clock_ref;
extern const mtb_hal_clock_t PWM_SW3_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_SW3_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_SW3_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_SW3_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_SW3_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

extern const cy_stc_tcpwm_pwm_config_t PWM_Encode_config;

#if defined (COMPONENT_MTB_HAL)
extern const mtb_hal_peri_div_t PWM_Encode_clock_ref;
extern const mtb_hal_clock_t PWM_Encode_hal_clock;
#endif /* defined (COMPONENT_MTB_HAL) */

#if defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM)
extern const mtb_hal_pwm_configurator_t PWM_Encode_hal_config;
#endif /* defined (COMPONENT_MTB_HAL) && (MTB_HAL_DRIVER_AVAILABLE_PWM) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWM_Encode_obj;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

#if defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL)
extern const cyhal_clock_t PWM_Encode_clock;
#endif /* defined(CY_USING_HAL_LITE) || defined (CY_USING_HAL) */

#if defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE)
extern const cyhal_pwm_configurator_t PWM_Encode_hal_config;
#endif /* defined (CY_USING_HAL) || defined(CY_USING_HAL_LITE) */

void pass_0_start(void);
void init_cycfg_peripherals(void);
void reserve_cycfg_peripherals(void);

#if defined(__cplusplus)
}
#endif /* defined(__cplusplus) */

#endif /* CYCFG_PERIPHERALS_H */
