/*******************************************************************************
 * File Name: cycfg_pins.h
 *
 * Description:
 * Pin configuration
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

#if !defined(CYCFG_PINS_H)
#define CYCFG_PINS_H

#include "cycfg_notices.h"
#include "cy_gpio.h"
#include "cycfg_routing.h"

#if defined (CY_USING_HAL)
#include "cyhal_hwmgr.h"
#endif /* defined (CY_USING_HAL) */

#if defined (CY_USING_HAL_LITE)
#include "cyhal_hw_types.h"
#endif /* defined (CY_USING_HAL_LITE) */

#if defined(__cplusplus)
extern "C" {
#endif /* defined(__cplusplus) */

#define LED1_ENABLED 1U
#define LED1_PORT GPIO_PRT0
#define LED1_PORT_NUM 0U
#define LED1_PIN 0U
#define LED1_NUM 0U
#define LED1_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define LED1_INIT_DRIVESTATE 1
#ifndef ioss_0_port_0_pin_0_HSIOM
    #define ioss_0_port_0_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define LED1_HSIOM ioss_0_port_0_pin_0_HSIOM
#define LED1_IRQ ioss_interrupts_sec_gpio_0_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define LED1_HAL_PORT_PIN P0_0
#define LED1 P0_0
#define LED1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define LED1_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define LED1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SWDCK_ENABLED 1U
#define SWDCK_PORT GPIO_PRT1
#define SWDCK_PORT_NUM 1U
#define SWDCK_PIN 2U
#define SWDCK_NUM 2U
#define SWDCK_DRIVEMODE CY_GPIO_DM_PULLDOWN
#define SWDCK_INIT_DRIVESTATE 1
#ifndef ioss_0_port_1_pin_2_HSIOM
    #define ioss_0_port_1_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define SWDCK_HSIOM ioss_0_port_1_pin_2_HSIOM
#define SWDCK_IRQ ioss_interrupts_sec_gpio_1_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SWDCK_HAL_PORT_PIN P1_2
#define SWDCK P1_2
#define SWDCK_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SWDCK_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define SWDCK_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLDOWN
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SWDIO_ENABLED 1U
#define SWDIO_PORT GPIO_PRT1
#define SWDIO_PORT_NUM 1U
#define SWDIO_PIN 3U
#define SWDIO_NUM 3U
#define SWDIO_DRIVEMODE CY_GPIO_DM_PULLUP
#define SWDIO_INIT_DRIVESTATE 1
#ifndef ioss_0_port_1_pin_3_HSIOM
    #define ioss_0_port_1_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define SWDIO_HSIOM ioss_0_port_1_pin_3_HSIOM
#define SWDIO_IRQ ioss_interrupts_sec_gpio_1_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SWDIO_HAL_PORT_PIN P1_3
#define SWDIO P1_3
#define SWDIO_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SWDIO_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define SWDIO_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLUP
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define START_ENABLED 1U
#define START_PORT GPIO_PRT2
#define START_PORT_NUM 2U
#define START_PIN 0U
#define START_NUM 0U
#define START_DRIVEMODE CY_GPIO_DM_PULLUP
#define START_INIT_DRIVESTATE 1
#ifndef ioss_0_port_2_pin_0_HSIOM
    #define ioss_0_port_2_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define START_HSIOM ioss_0_port_2_pin_0_HSIOM
#define START_IRQ ioss_interrupts_sec_gpio_2_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define START_HAL_PORT_PIN P2_0
#define START P2_0
#define START_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define START_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define START_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLUP
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define STOP_ENABLED 1U
#define STOP_PORT GPIO_PRT2
#define STOP_PORT_NUM 2U
#define STOP_PIN 1U
#define STOP_NUM 1U
#define STOP_DRIVEMODE CY_GPIO_DM_PULLUP
#define STOP_INIT_DRIVESTATE 1
#ifndef ioss_0_port_2_pin_1_HSIOM
    #define ioss_0_port_2_pin_1_HSIOM HSIOM_SEL_GPIO
#endif
#define STOP_HSIOM ioss_0_port_2_pin_1_HSIOM
#define STOP_IRQ ioss_interrupts_sec_gpio_2_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define STOP_HAL_PORT_PIN P2_1
#define STOP P2_1
#define STOP_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define STOP_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define STOP_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLUP
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SW3_ENABLED 1U
#define SW3_PORT GPIO_PRT2
#define SW3_PORT_NUM 2U
#define SW3_PIN 2U
#define SW3_NUM 2U
#define SW3_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define SW3_INIT_DRIVESTATE 1
#ifndef ioss_0_port_2_pin_2_HSIOM
    #define ioss_0_port_2_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define SW3_HSIOM ioss_0_port_2_pin_2_HSIOM
#define SW3_IRQ ioss_interrupts_sec_gpio_2_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SW3_HAL_PORT_PIN P2_2
#define SW3 P2_2
#define SW3_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SW3_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define SW3_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SW1_ENABLED 1U
#define SW1_PORT GPIO_PRT2
#define SW1_PORT_NUM 2U
#define SW1_PIN 3U
#define SW1_NUM 3U
#define SW1_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define SW1_INIT_DRIVESTATE 1
#ifndef ioss_0_port_2_pin_3_HSIOM
    #define ioss_0_port_2_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define SW1_HSIOM ioss_0_port_2_pin_3_HSIOM
#define SW1_IRQ ioss_interrupts_sec_gpio_2_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SW1_HAL_PORT_PIN P2_3
#define SW1 P2_3
#define SW1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SW1_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define SW1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMUL_ENABLED 1U
#define PWMUL_PORT GPIO_PRT4
#define PWMUL_PORT_NUM 4U
#define PWMUL_PIN 0U
#define PWMUL_NUM 0U
#define PWMUL_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMUL_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_0_HSIOM
    #define ioss_0_port_4_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMUL_HSIOM ioss_0_port_4_pin_0_HSIOM
#define PWMUL_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMUL_HAL_PORT_PIN P4_0
#define PWMUL P4_0
#define PWMUL_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMUL_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMUL_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMUH_ENABLED 1U
#define PWMUH_PORT GPIO_PRT4
#define PWMUH_PORT_NUM 4U
#define PWMUH_PIN 1U
#define PWMUH_NUM 1U
#define PWMUH_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMUH_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_1_HSIOM
    #define ioss_0_port_4_pin_1_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMUH_HSIOM ioss_0_port_4_pin_1_HSIOM
#define PWMUH_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMUH_HAL_PORT_PIN P4_1
#define PWMUH P4_1
#define PWMUH_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMUH_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMUH_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMVL_ENABLED 1U
#define PWMVL_PORT GPIO_PRT4
#define PWMVL_PORT_NUM 4U
#define PWMVL_PIN 2U
#define PWMVL_NUM 2U
#define PWMVL_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMVL_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_2_HSIOM
    #define ioss_0_port_4_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMVL_HSIOM ioss_0_port_4_pin_2_HSIOM
#define PWMVL_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMVL_HAL_PORT_PIN P4_2
#define PWMVL P4_2
#define PWMVL_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMVL_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMVL_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMVH_ENABLED 1U
#define PWMVH_PORT GPIO_PRT4
#define PWMVH_PORT_NUM 4U
#define PWMVH_PIN 3U
#define PWMVH_NUM 3U
#define PWMVH_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMVH_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_3_HSIOM
    #define ioss_0_port_4_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMVH_HSIOM ioss_0_port_4_pin_3_HSIOM
#define PWMVH_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMVH_HAL_PORT_PIN P4_3
#define PWMVH P4_3
#define PWMVH_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMVH_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMVH_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMWL_ENABLED 1U
#define PWMWL_PORT GPIO_PRT4
#define PWMWL_PORT_NUM 4U
#define PWMWL_PIN 4U
#define PWMWL_NUM 4U
#define PWMWL_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMWL_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_4_HSIOM
    #define ioss_0_port_4_pin_4_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMWL_HSIOM ioss_0_port_4_pin_4_HSIOM
#define PWMWL_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMWL_HAL_PORT_PIN P4_4
#define PWMWL P4_4
#define PWMWL_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMWL_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMWL_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define PWMWH_ENABLED 1U
#define PWMWH_PORT GPIO_PRT4
#define PWMWH_PORT_NUM 4U
#define PWMWH_PIN 5U
#define PWMWH_NUM 5U
#define PWMWH_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define PWMWH_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_5_HSIOM
    #define ioss_0_port_4_pin_5_HSIOM HSIOM_SEL_GPIO
#endif
#define PWMWH_HSIOM ioss_0_port_4_pin_5_HSIOM
#define PWMWH_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define PWMWH_HAL_PORT_PIN P4_5
#define PWMWH P4_5
#define PWMWH_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define PWMWH_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define PWMWH_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SW2_ENABLED 1U
#define SW2_PORT GPIO_PRT4
#define SW2_PORT_NUM 4U
#define SW2_PIN 7U
#define SW2_NUM 7U
#define SW2_DRIVEMODE CY_GPIO_DM_PULLUP
#define SW2_INIT_DRIVESTATE 1
#ifndef ioss_0_port_4_pin_7_HSIOM
    #define ioss_0_port_4_pin_7_HSIOM HSIOM_SEL_GPIO
#endif
#define SW2_HSIOM ioss_0_port_4_pin_7_HSIOM
#define SW2_IRQ ioss_interrupts_sec_gpio_4_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SW2_HAL_PORT_PIN P4_7
#define SW2 P4_7
#define SW2_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SW2_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define SW2_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLUP
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define MOSI1_ENABLED 1U
#define MOSI1_PORT GPIO_PRT6
#define MOSI1_PORT_NUM 6U
#define MOSI1_PIN 0U
#define MOSI1_NUM 0U
#define MOSI1_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define MOSI1_INIT_DRIVESTATE 0
#ifndef ioss_0_port_6_pin_0_HSIOM
    #define ioss_0_port_6_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define MOSI1_HSIOM ioss_0_port_6_pin_0_HSIOM
#define MOSI1_IRQ ioss_interrupts_sec_gpio_6_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define MOSI1_HAL_PORT_PIN P6_0
#define MOSI1 P6_0
#define MOSI1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define MOSI1_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define MOSI1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define MISO1_ENABLED 1U
#define MISO1_PORT GPIO_PRT6
#define MISO1_PORT_NUM 6U
#define MISO1_PIN 1U
#define MISO1_NUM 1U
#define MISO1_DRIVEMODE CY_GPIO_DM_HIGHZ
#define MISO1_INIT_DRIVESTATE 0
#ifndef ioss_0_port_6_pin_1_HSIOM
    #define ioss_0_port_6_pin_1_HSIOM HSIOM_SEL_GPIO
#endif
#define MISO1_HSIOM ioss_0_port_6_pin_1_HSIOM
#define MISO1_IRQ ioss_interrupts_sec_gpio_6_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define MISO1_HAL_PORT_PIN P6_1
#define MISO1 P6_1
#define MISO1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define MISO1_HAL_DIR CYHAL_GPIO_DIR_INPUT 
#define MISO1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_NONE
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define SCK1_ENABLED 1U
#define SCK1_PORT GPIO_PRT6
#define SCK1_PORT_NUM 6U
#define SCK1_PIN 2U
#define SCK1_NUM 2U
#define SCK1_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define SCK1_INIT_DRIVESTATE 1
#ifndef ioss_0_port_6_pin_2_HSIOM
    #define ioss_0_port_6_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define SCK1_HSIOM ioss_0_port_6_pin_2_HSIOM
#define SCK1_IRQ ioss_interrupts_sec_gpio_6_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define SCK1_HAL_PORT_PIN P6_2
#define SCK1 P6_2
#define SCK1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define SCK1_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define SCK1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define CS1_ENABLED 1U
#define CS1_PORT GPIO_PRT6
#define CS1_PORT_NUM 6U
#define CS1_PIN 3U
#define CS1_NUM 3U
#define CS1_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define CS1_INIT_DRIVESTATE 1
#ifndef ioss_0_port_6_pin_3_HSIOM
    #define ioss_0_port_6_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define CS1_HSIOM ioss_0_port_6_pin_3_HSIOM
#define CS1_IRQ ioss_interrupts_sec_gpio_6_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define CS1_HAL_PORT_PIN P6_3
#define CS1 P6_3
#define CS1_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define CS1_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define CS1_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART2_485_DR_ENABLED 1U
#define UART2_485_DR_PORT GPIO_PRT7
#define UART2_485_DR_PORT_NUM 7U
#define UART2_485_DR_PIN 0U
#define UART2_485_DR_NUM 0U
#define UART2_485_DR_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define UART2_485_DR_INIT_DRIVESTATE 1
#ifndef ioss_0_port_7_pin_0_HSIOM
    #define ioss_0_port_7_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define UART2_485_DR_HSIOM ioss_0_port_7_pin_0_HSIOM
#define UART2_485_DR_IRQ ioss_interrupts_sec_gpio_7_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART2_485_DR_HAL_PORT_PIN P7_0
#define UART2_485_DR P7_0
#define UART2_485_DR_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART2_485_DR_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define UART2_485_DR_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART2_485_TX_ENABLED 1U
#define UART2_485_TX_PORT GPIO_PRT7
#define UART2_485_TX_PORT_NUM 7U
#define UART2_485_TX_PIN 1U
#define UART2_485_TX_NUM 1U
#define UART2_485_TX_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define UART2_485_TX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_7_pin_1_HSIOM
    #define ioss_0_port_7_pin_1_HSIOM HSIOM_SEL_GPIO
#endif
#define UART2_485_TX_HSIOM ioss_0_port_7_pin_1_HSIOM
#define UART2_485_TX_IRQ ioss_interrupts_sec_gpio_7_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART2_485_TX_HAL_PORT_PIN P7_1
#define UART2_485_TX P7_1
#define UART2_485_TX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART2_485_TX_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define UART2_485_TX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART2_485_RX_ENABLED 1U
#define UART2_485_RX_PORT GPIO_PRT7
#define UART2_485_RX_PORT_NUM 7U
#define UART2_485_RX_PIN 2U
#define UART2_485_RX_NUM 2U
#define UART2_485_RX_DRIVEMODE CY_GPIO_DM_HIGHZ
#define UART2_485_RX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_7_pin_2_HSIOM
    #define ioss_0_port_7_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define UART2_485_RX_HSIOM ioss_0_port_7_pin_2_HSIOM
#define UART2_485_RX_IRQ ioss_interrupts_sec_gpio_7_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART2_485_RX_HAL_PORT_PIN P7_2
#define UART2_485_RX P7_2
#define UART2_485_RX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART2_485_RX_HAL_DIR CYHAL_GPIO_DIR_INPUT 
#define UART2_485_RX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_NONE
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define DV_EN_ENABLED 1U
#define DV_EN_PORT GPIO_PRT8
#define DV_EN_PORT_NUM 8U
#define DV_EN_PIN 0U
#define DV_EN_NUM 0U
#define DV_EN_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define DV_EN_INIT_DRIVESTATE 1
#ifndef ioss_0_port_8_pin_0_HSIOM
    #define ioss_0_port_8_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define DV_EN_HSIOM ioss_0_port_8_pin_0_HSIOM
#define DV_EN_IRQ ioss_interrupts_sec_gpio_8_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define DV_EN_HAL_PORT_PIN P8_0
#define DV_EN P8_0
#define DV_EN_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define DV_EN_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define DV_EN_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define CAN_STB_ENABLED 1U
#define CAN_STB_PORT GPIO_PRT8
#define CAN_STB_PORT_NUM 8U
#define CAN_STB_PIN 1U
#define CAN_STB_NUM 1U
#define CAN_STB_DRIVEMODE CY_GPIO_DM_PULLUP_IN_OFF
#define CAN_STB_INIT_DRIVESTATE 0
#ifndef ioss_0_port_8_pin_1_HSIOM
    #define ioss_0_port_8_pin_1_HSIOM HSIOM_SEL_GPIO
#endif
#define CAN_STB_HSIOM ioss_0_port_8_pin_1_HSIOM
#define CAN_STB_IRQ ioss_interrupts_sec_gpio_8_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define CAN_STB_HAL_PORT_PIN P8_1
#define CAN_STB P8_1
#define CAN_STB_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define CAN_STB_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define CAN_STB_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_PULLUP
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define CAN_RX_ENABLED 1U
#define CAN_RX_PORT GPIO_PRT8
#define CAN_RX_PORT_NUM 8U
#define CAN_RX_PIN 2U
#define CAN_RX_NUM 2U
#define CAN_RX_DRIVEMODE CY_GPIO_DM_HIGHZ
#define CAN_RX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_8_pin_2_HSIOM
    #define ioss_0_port_8_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define CAN_RX_HSIOM ioss_0_port_8_pin_2_HSIOM
#define CAN_RX_IRQ ioss_interrupts_sec_gpio_8_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define CAN_RX_HAL_PORT_PIN P8_2
#define CAN_RX P8_2
#define CAN_RX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define CAN_RX_HAL_DIR CYHAL_GPIO_DIR_INPUT 
#define CAN_RX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_NONE
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define CAN_TX_ENABLED 1U
#define CAN_TX_PORT GPIO_PRT8
#define CAN_TX_PORT_NUM 8U
#define CAN_TX_PIN 3U
#define CAN_TX_NUM 3U
#define CAN_TX_DRIVEMODE CY_GPIO_DM_STRONG
#define CAN_TX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_8_pin_3_HSIOM
    #define ioss_0_port_8_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define CAN_TX_HSIOM ioss_0_port_8_pin_3_HSIOM
#define CAN_TX_IRQ ioss_interrupts_sec_gpio_8_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define CAN_TX_HAL_PORT_PIN P8_3
#define CAN_TX P8_3
#define CAN_TX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define CAN_TX_HAL_DIR CYHAL_GPIO_DIR_BIDIRECTIONAL 
#define CAN_TX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART_485_DR_ENABLED 1U
#define UART_485_DR_PORT GPIO_PRT9
#define UART_485_DR_PORT_NUM 9U
#define UART_485_DR_PIN 0U
#define UART_485_DR_NUM 0U
#define UART_485_DR_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define UART_485_DR_INIT_DRIVESTATE 1
#ifndef ioss_0_port_9_pin_0_HSIOM
    #define ioss_0_port_9_pin_0_HSIOM HSIOM_SEL_GPIO
#endif
#define UART_485_DR_HSIOM ioss_0_port_9_pin_0_HSIOM
#define UART_485_DR_IRQ ioss_interrupts_sec_gpio_9_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART_485_DR_HAL_PORT_PIN P9_0
#define UART_485_DR P9_0
#define UART_485_DR_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART_485_DR_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define UART_485_DR_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART_485_RX_ENABLED 1U
#define UART_485_RX_PORT GPIO_PRT9
#define UART_485_RX_PORT_NUM 9U
#define UART_485_RX_PIN 2U
#define UART_485_RX_NUM 2U
#define UART_485_RX_DRIVEMODE CY_GPIO_DM_HIGHZ
#define UART_485_RX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_9_pin_2_HSIOM
    #define ioss_0_port_9_pin_2_HSIOM HSIOM_SEL_GPIO
#endif
#define UART_485_RX_HSIOM ioss_0_port_9_pin_2_HSIOM
#define UART_485_RX_IRQ ioss_interrupts_sec_gpio_9_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART_485_RX_HAL_PORT_PIN P9_2
#define UART_485_RX P9_2
#define UART_485_RX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART_485_RX_HAL_DIR CYHAL_GPIO_DIR_INPUT 
#define UART_485_RX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_NONE
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

#define UART_485_TX_ENABLED 1U
#define UART_485_TX_PORT GPIO_PRT9
#define UART_485_TX_PORT_NUM 9U
#define UART_485_TX_PIN 3U
#define UART_485_TX_NUM 3U
#define UART_485_TX_DRIVEMODE CY_GPIO_DM_STRONG_IN_OFF
#define UART_485_TX_INIT_DRIVESTATE 1
#ifndef ioss_0_port_9_pin_3_HSIOM
    #define ioss_0_port_9_pin_3_HSIOM HSIOM_SEL_GPIO
#endif
#define UART_485_TX_HSIOM ioss_0_port_9_pin_3_HSIOM
#define UART_485_TX_IRQ ioss_interrupts_sec_gpio_9_IRQn

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
#define UART_485_TX_HAL_PORT_PIN P9_3
#define UART_485_TX P9_3
#define UART_485_TX_HAL_IRQ CYHAL_GPIO_IRQ_NONE
#define UART_485_TX_HAL_DIR CYHAL_GPIO_DIR_OUTPUT 
#define UART_485_TX_HAL_DRIVEMODE CYHAL_GPIO_DRIVE_STRONG
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t LED1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t LED1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SWDCK_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SWDCK_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SWDIO_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SWDIO_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t START_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t START_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t STOP_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t STOP_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SW3_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SW3_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SW1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SW1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMUL_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMUL_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMUH_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMUH_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMVL_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMVL_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMVH_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMVH_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMWL_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMWL_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t PWMWH_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t PWMWH_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SW2_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SW2_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t MOSI1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t MOSI1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t MISO1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t MISO1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t SCK1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t SCK1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t CS1_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t CS1_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART2_485_DR_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART2_485_DR_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART2_485_TX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART2_485_TX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART2_485_RX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART2_485_RX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t DV_EN_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t DV_EN_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t CAN_STB_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t CAN_STB_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t CAN_RX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t CAN_RX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t CAN_TX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t CAN_TX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART_485_DR_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART_485_DR_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART_485_RX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART_485_RX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

extern const cy_stc_gpio_pin_config_t UART_485_TX_config;

#if defined (CY_USING_HAL) || (CY_USING_HAL_LITE)
extern const cyhal_resource_inst_t UART_485_TX_obj;
#endif /* defined (CY_USING_HAL) || (CY_USING_HAL_LITE) */

void init_cycfg_pins(void);
void reserve_cycfg_pins(void);

#if defined(__cplusplus)
}
#endif /* defined(__cplusplus) */

#endif /* CYCFG_PINS_H */
