/***************************************************************************//**
* \file cyip_btss.h
*
* \brief
* BTSS IP definitions
*
********************************************************************************
* \copyright
* (c) (2016-2024), Cypress Semiconductor Corporation (an Infineon company) or
* an affiliate of Cypress Semiconductor Corporation.
*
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
*******************************************************************************/

#ifndef _CYIP_BTSS_H_
#define _CYIP_BTSS_H_

#include "cyip_headers.h"

/*******************************************************************************
*                                     BTSS
*******************************************************************************/

#define BTSS_DATA_RAM_IPC_SECTION_SIZE          0x000186A0UL
#define BTSS_DRIVER_SECTION_SIZE                0x000186A0UL
#define BTSS_FWONLY_SECTION_SIZE                0x000186A0UL
#define BTSS_SECURE_SECTION_SIZE                0x000186A0UL
#define BTSS_SECTION_SIZE                       0x01000000UL

/**
  * \brief N/A (BTSS_DATA_RAM_IPC)
  */
typedef struct {
   __IM uint32_t RESERVED[131072];
  __IOM uint32_t MXIPC_0_ACQUIRE;               /*!< 0x00080000 N/A */
  __IOM uint32_t MXIPC_0_RELEASE;               /*!< 0x00080004 N/A */
  __IOM uint32_t MXIPC_0_NOTIFY;                /*!< 0x00080008 N/A */
  __IOM uint32_t MXIPC_0_DATA0;                 /*!< 0x0008000C N/A */
  __IOM uint32_t MXIPC_0_DATA1;                 /*!< 0x00080010 N/A */
   __IM uint32_t RESERVED1[2];
   __IM uint32_t MXIPC_0_LOCK_STATUS;           /*!< 0x0008001C N/A */
  __IOM uint32_t MXIPC_1_ACQUIRE;               /*!< 0x00080020 N/A */
  __IOM uint32_t MXIPC_1_RELEASE;               /*!< 0x00080024 N/A */
  __IOM uint32_t MXIPC_1_NOTIFY;                /*!< 0x00080028 N/A */
  __IOM uint32_t MXIPC_1_DATA0;                 /*!< 0x0008002C N/A */
  __IOM uint32_t MXIPC_1_DATA1;                 /*!< 0x00080030 N/A */
   __IM uint32_t RESERVED2[2];
   __IM uint32_t MXIPC_1_LOCK_STATUS;           /*!< 0x0008003C N/A */
  __IOM uint32_t MXIPC_2_ACQUIRE;               /*!< 0x00080040 N/A */
  __IOM uint32_t MXIPC_2_RELEASE;               /*!< 0x00080044 N/A */
  __IOM uint32_t MXIPC_2_NOTIFY;                /*!< 0x00080048 N/A */
  __IOM uint32_t MXIPC_2_DATA0;                 /*!< 0x0008004C N/A */
  __IOM uint32_t MXIPC_2_DATA1;                 /*!< 0x00080050 N/A */
   __IM uint32_t RESERVED3[2];
   __IM uint32_t MXIPC_2_LOCK_STATUS;           /*!< 0x0008005C N/A */
  __IOM uint32_t MXIPC_3_ACQUIRE;               /*!< 0x00080060 N/A */
  __IOM uint32_t MXIPC_3_RELEASE;               /*!< 0x00080064 N/A */
  __IOM uint32_t MXIPC_3_NOTIFY;                /*!< 0x00080068 N/A */
  __IOM uint32_t MXIPC_3_DATA0;                 /*!< 0x0008006C N/A */
  __IOM uint32_t MXIPC_3_DATA1;                 /*!< 0x00080070 N/A */
   __IM uint32_t RESERVED4[2];
   __IM uint32_t MXIPC_3_LOCK_STATUS;           /*!< 0x0008007C N/A */
   __IM uint32_t RESERVED5[992];
  __IOM uint32_t MXIPC_INTR_0;                  /*!< 0x00081000 N/A */
  __IOM uint32_t MXIPC_INTR_0_SET;              /*!< 0x00081004 N/A */
  __IOM uint32_t MXIPC_INTR_0_MASK;             /*!< 0x00081008 N/A */
   __IM uint32_t MXIPC_INTR_0_MASKED;           /*!< 0x0008100C N/A */
   __IM uint32_t RESERVED6[4];
  __IOM uint32_t MXIPC_INTR_1;                  /*!< 0x00081020 N/A */
  __IOM uint32_t MXIPC_INTR_1_SET;              /*!< 0x00081024 N/A */
  __IOM uint32_t MXIPC_INTR_1_MASK;             /*!< 0x00081028 N/A */
   __IM uint32_t MXIPC_INTR_1_MASKED;           /*!< 0x0008102C N/A */
} BTSS_DATA_RAM_IPC_Type;                       /*!< Size = 528432 (0x81030) */

/**
  * \brief N/A (BTSS_DRIVER)
  */
typedef struct {
  __IOM uint32_t GPIODATA;                      /*!< 0x00000000 N/A */
  __IOM uint32_t GPIODATA_0;                    /*!< 0x00000004 N/A */
  __IOM uint32_t GPIODATA_1;                    /*!< 0x00000008 N/A */
   __IM uint32_t RESERVED;
  __IOM uint32_t GPIODATA_2;                    /*!< 0x00000010 N/A */
   __IM uint32_t RESERVED1[3];
  __IOM uint32_t GPIODATA_3;                    /*!< 0x00000020 N/A */
   __IM uint32_t RESERVED2[7];
  __IOM uint32_t GPIODATA_4;                    /*!< 0x00000040 N/A */
   __IM uint32_t RESERVED3[15];
  __IOM uint32_t GPIODATA_5;                    /*!< 0x00000080 N/A */
   __IM uint32_t RESERVED4[31];
  __IOM uint32_t GPIODATA_6;                    /*!< 0x00000100 N/A */
   __IM uint32_t RESERVED5[63];
  __IOM uint32_t GPIODATA_7;                    /*!< 0x00000200 N/A */
   __IM uint32_t RESERVED6[127];
  __IOM uint32_t GPIODIR;                       /*!< 0x00000400 N/A */
  __IOM uint32_t GPIOIS;                        /*!< 0x00000404 N/A */
  __IOM uint32_t GPIOIBE;                       /*!< 0x00000408 N/A */
  __IOM uint32_t GPIOIEV;                       /*!< 0x0000040C N/A */
  __IOM uint32_t GPIOIE;                        /*!< 0x00000410 N/A */
  __IOM uint32_t GPIORIS;                       /*!< 0x00000414 N/A */
  __IOM uint32_t GPIOMIS;                       /*!< 0x00000418 N/A */
  __IOM uint32_t GPIOIC;                        /*!< 0x0000041C N/A */
  __IOM uint32_t GPIOAFSEL;                     /*!< 0x00000420 N/A */
   __IM uint32_t RESERVED7[119];
  __IOM uint32_t GPIOITCR;                      /*!< 0x00000600 N/A */
  __IOM uint32_t GPIOITIP1;                     /*!< 0x00000604 N/A */
  __IOM uint32_t GPIOITIP2;                     /*!< 0x00000608 N/A */
  __IOM uint32_t GPIOITOP1;                     /*!< 0x0000060C N/A */
  __IOM uint32_t GPIOITOP2;                     /*!< 0x00000610 N/A */
  __IOM uint32_t GPIOITOP3;                     /*!< 0x00000614 N/A */
   __IM uint32_t RESERVED8[626];
  __IOM uint32_t GPIOPERIPHID0;                 /*!< 0x00000FE0 N/A */
   __IM uint32_t GPIOPERIPHID1;                 /*!< 0x00000FE4 N/A */
   __IM uint32_t GPIOPERIPHID2;                 /*!< 0x00000FE8 N/A */
  __IOM uint32_t GPIOPERIPHID3;                 /*!< 0x00000FEC N/A */
  __IOM uint32_t GPIOPCELLID0;                  /*!< 0x00000FF0 N/A */
  __IOM uint32_t GPIOPCELLID1;                  /*!< 0x00000FF4 N/A */
  __IOM uint32_t GPIOPCELLID2;                  /*!< 0x00000FF8 N/A */
  __IOM uint32_t GPIOPCELLID3;                  /*!< 0x00000FFC N/A */
   __IM uint32_t RESERVED9[15360];
  __IOM uint32_t TIMER1VALUE_MON;               /*!< 0x00010000 N/A */
  __IOM uint32_t TIMER2VALUE_MON;               /*!< 0x00010004 N/A */
  __IOM uint32_t VERSION;                       /*!< 0x00010008 N/A */
  __IOM uint32_t CR_GATE_OFF_BT_FW;             /*!< 0x0001000C N/A */
  __IOM uint32_t IDENTITY;                      /*!< 0x00010010 N/A */
   __IM uint32_t RESERVED10[16763];
  __IOM uint32_t CFG;                           /*!< 0x00020600 N/A */
  __IOM uint32_t TRANSMISSIONLENGTH;            /*!< 0x00020604 N/A */
  __IOM uint32_t TXFIFOLEVEL;                   /*!< 0x00020608 N/A */
  __IOM uint32_t TXAELEVEL;                     /*!< 0x0002060C N/A */
   __IM uint32_t RESERVED11;
  __IOM uint32_t RXLENGTH;                      /*!< 0x00020614 N/A */
  __IOM uint32_t RXFIFOLEVEL;                   /*!< 0x00020618 N/A */
  __IOM uint32_t RXAFLEVEL;                     /*!< 0x0002061C N/A */
   __IM uint32_t RESERVED12;
  __IOM uint32_t INTSTATUS;                     /*!< 0x00020624 N/A */
  __IOM uint32_t INTENABLE;                     /*!< 0x00020628 N/A */
  __IOM uint32_t STATUS;                        /*!< 0x0002062C N/A */
  __IOM uint32_t CLOCKCFG;                      /*!< 0x00020630 N/A */
  __IOM uint32_t DBICLENGTH;                    /*!< 0x00020634 N/A */
  __IOM uint32_t QSPILENGTH;                    /*!< 0x00020638 N/A */
  __IOM uint32_t AHBMASTER;                     /*!< 0x0002063C N/A */
  __IOM uint32_t AHBMASTER_CODE;                /*!< 0x00020640 N/A */
  __IOM uint32_t TXTEST;                        /*!< 0x00020644 N/A */
   __IM uint32_t RESERVED13[14];
  __IOM uint32_t RXFIFO0;                       /*!< 0x00020680 N/A */
  __IOM uint32_t RXFIFO1;                       /*!< 0x00020684 N/A */
  __IOM uint32_t RXFIFO2;                       /*!< 0x00020688 N/A */
  __IOM uint32_t RXFIFO3;                       /*!< 0x0002068C N/A */
  __IOM uint32_t RXFIFO4;                       /*!< 0x00020690 N/A */
  __IOM uint32_t RXFIFO5;                       /*!< 0x00020694 N/A */
  __IOM uint32_t RXFIFO6;                       /*!< 0x00020698 N/A */
  __IOM uint32_t RXFIFO7;                       /*!< 0x0002069C N/A */
  __IOM uint32_t RXFIFO8;                       /*!< 0x000206A0 N/A */
  __IOM uint32_t RXFIFO9;                       /*!< 0x000206A4 N/A */
  __IOM uint32_t RXFIFO10;                      /*!< 0x000206A8 N/A */
  __IOM uint32_t RXFIFO11;                      /*!< 0x000206AC N/A */
  __IOM uint32_t RXFIFO12;                      /*!< 0x000206B0 N/A */
  __IOM uint32_t RXFIFO13;                      /*!< 0x000206B4 N/A */
  __IOM uint32_t RXFIFO14;                      /*!< 0x000206B8 N/A */
  __IOM uint32_t RXFIFO15;                      /*!< 0x000206BC N/A */
  __IOM uint32_t TXFIFO0;                       /*!< 0x000206C0 N/A */
  __IOM uint32_t TXFIFO1;                       /*!< 0x000206C4 N/A */
  __IOM uint32_t TXFIFO2;                       /*!< 0x000206C8 N/A */
  __IOM uint32_t TXFIFO3;                       /*!< 0x000206CC N/A */
  __IOM uint32_t TXFIFO4;                       /*!< 0x000206D0 N/A */
  __IOM uint32_t TXFIFO5;                       /*!< 0x000206D4 N/A */
  __IOM uint32_t TXFIFO6;                       /*!< 0x000206D8 N/A */
  __IOM uint32_t TXFIFO7;                       /*!< 0x000206DC N/A */
  __IOM uint32_t TXFIFO8;                       /*!< 0x000206E0 N/A */
  __IOM uint32_t TXFIFO9;                       /*!< 0x000206E4 N/A */
  __IOM uint32_t TXFIFO10;                      /*!< 0x000206E8 N/A */
  __IOM uint32_t TXFIFO11;                      /*!< 0x000206EC N/A */
  __IOM uint32_t TXFIFO12;                      /*!< 0x000206F0 N/A */
  __IOM uint32_t TXFIFO13;                      /*!< 0x000206F4 N/A */
  __IOM uint32_t TXFIFO14;                      /*!< 0x000206F8 N/A */
  __IOM uint32_t TXFIFO15;                      /*!< 0x000206FC N/A */
  __IOM uint32_t RXFIFO_DATA;                   /*!< 0x00020700 N/A */
  __IOM uint32_t TXFIFO_DATA;                   /*!< 0x00020704 N/A */
   __IM uint32_t RESERVED14[2];
  __IOM uint32_t UMB_CTL;                       /*!< 0x00020710 N/A */
  __IOM uint32_t UMB_1BYTE_ADR;                 /*!< 0x00020714 N/A */
  __IOM uint32_t UMB_2BYTE_ADR;                 /*!< 0x00020718 N/A */
  __IOM uint32_t UMB_3BYTE_ADR;                 /*!< 0x0002071C N/A */
  __IOM uint32_t UMB_4BYTE_ADR;                 /*!< 0x00020720 N/A */
  __IOM uint32_t TXGO_MODE;                     /*!< 0x00020724 N/A */
} BTSS_DRIVER_Type;                             /*!< Size = 132904 (0x20728) */

/**
  * \brief N/A (BTSS_FWONLY)
  */
typedef struct {
  __IOM uint32_t TIMER1LOAD;                    /*!< 0x00000000 N/A */
  __IOM uint32_t TIMER1VALUE;                   /*!< 0x00000004 N/A */
  __IOM uint32_t TIMER1CONTROL;                 /*!< 0x00000008 N/A */
  __IOM uint32_t TIMER1INTCLR;                  /*!< 0x0000000C N/A */
  __IOM uint32_t TIMER1RIS;                     /*!< 0x00000010 N/A */
  __IOM uint32_t TIMER1MIS;                     /*!< 0x00000014 N/A */
  __IOM uint32_t TIMER1BGLOAD;                  /*!< 0x00000018 N/A */
  __IOM uint32_t TIMER1TEST;                    /*!< 0x0000001C N/A */
  __IOM uint32_t TIMER2LOAD;                    /*!< 0x00000020 N/A */
  __IOM uint32_t TIMER2VALUE;                   /*!< 0x00000024 N/A */
  __IOM uint32_t TIMER2CONTROL;                 /*!< 0x00000028 N/A */
  __IOM uint32_t TIMER2INTCLR;                  /*!< 0x0000002C N/A */
  __IOM uint32_t TIMER2RIS;                     /*!< 0x00000030 N/A */
  __IOM uint32_t TIMER2MIS;                     /*!< 0x00000034 N/A */
  __IOM uint32_t TIMER2BGLOAD;                  /*!< 0x00000038 N/A */
  __IOM uint32_t TIMER2TEST;                    /*!< 0x0000003C N/A */
   __IM uint32_t RESERVED[944];
  __IOM uint32_t TIMERITCR;                     /*!< 0x00000F00 N/A */
  __IOM uint32_t TIMERITOP;                     /*!< 0x00000F04 N/A */
   __IM uint32_t RESERVED1[54];
  __IOM uint32_t TPERIPHID0;                    /*!< 0x00000FE0 N/A */
  __IOM uint32_t TPERIPHID1;                    /*!< 0x00000FE4 N/A */
  __IOM uint32_t TPERIPHID2;                    /*!< 0x00000FE8 N/A */
  __IOM uint32_t TPERIPHID3;                    /*!< 0x00000FEC N/A */
  __IOM uint32_t TPCELLID0;                     /*!< 0x00000FF0 N/A */
  __IOM uint32_t TPCELLID1;                     /*!< 0x00000FF4 N/A */
  __IOM uint32_t TPCELLID2;                     /*!< 0x00000FF8 N/A */
  __IOM uint32_t TPCELLID3;                     /*!< 0x00000FFC N/A */
   __IM uint32_t RESERVED2[15360];
  __IOM uint32_t CR_JTMODE_STATUS;              /*!< 0x00010000 N/A */
   __IM uint32_t RESERVED3[11];
  __IOM uint32_t CR_LPO_TIM_CTL;                /*!< 0x00010030 N/A */
  __IOM uint32_t CR_ERR_EST_CNT;                /*!< 0x00010034 N/A */
  __IOM uint32_t CR_ERR_RESULT;                 /*!< 0x00010038 N/A */
  __IOM uint32_t CR_ERR_EN;                     /*!< 0x0001003C N/A */
  __IOM uint32_t CR_ERR_OVR_VAL;                /*!< 0x00010040 N/A */
  __IOM uint32_t CR_ERR_FORMAT;                 /*!< 0x00010044 N/A */
   __IM uint32_t RESERVED4[2];
  __IOM uint32_t CR_HIDOFF_DUR_TRK_CTL;         /*!< 0x00010050 N/A */
   __IM uint32_t SR_HIDOFF_NATPCLK_SNAP;        /*!< 0x00010054 N/A */
  __IOM uint32_t SR_HIDOFF_NATCLK_SNAP;         /*!< 0x00010058 N/A */
   __IM uint32_t SR_HIDOFF_AUTOPCLK_SNAP;       /*!< 0x0001005C N/A */
  __IOM uint32_t SR_HIDOFF_AUTOCLK_SNAP;        /*!< 0x00010060 N/A */
  __IOM uint32_t RTCCLK_SNAPPED_1;              /*!< 0x00010064 N/A */
  __IOM uint32_t SR_HIDOFF_TIMER1_SNAP0;        /*!< 0x00010068 N/A */
  __IOM uint32_t SR_HIDOFF_TIMER2_SNAP0;        /*!< 0x0001006C N/A */
   __IM uint32_t RESERVED5[2];
   __IM uint32_t SR_HIDOFF_NATPSLOT_SNAP;       /*!< 0x00010078 N/A */
  __IOM uint32_t SR_HIDOFF_NATSLOT_SNAP;        /*!< 0x0001007C N/A */
   __IM uint32_t SR_HIDOFF_AUTOPSLOT_SNAP;      /*!< 0x00010080 N/A */
  __IOM uint32_t SR_HIDOFF_AUTOSLOT_SNAP;       /*!< 0x00010084 N/A */
  __IOM uint32_t SR_NATIVE_CLK_32BITS_SNAP;     /*!< 0x00010088 N/A */
  __IOM uint32_t CR_PALDO_EN;                   /*!< 0x0001008C N/A */
   __IM uint32_t RESERVED6[4];
  __IOM uint32_t NFC_SCRATCH_PAD1;              /*!< 0x000100A0 N/A */
   __IM uint32_t RESERVED7[11];
  __IOM uint32_t CR_SCOPE_GATE_CTL;             /*!< 0x000100D0 N/A */
   __IM uint32_t RESERVED8[74];
  __IOM uint32_t WLAN_MEM_SEL;                  /*!< 0x000101FC N/A */
   __IM uint32_t RESERVED9[32];
  __IOM uint32_t CR_ROMODE_CFG;                 /*!< 0x00010280 N/A */
   __IM uint32_t RESERVED10[799];
  __IOM uint32_t FW_CFG_FW_LOCK;                /*!< 0x00010F00 N/A */
   __IM uint32_t RESERVED11[59];
  __IOM uint32_t FW_CFG_SPARE_0;                /*!< 0x00010FF0 N/A */
  __IOM uint32_t FW_CFG_SPARE_1;                /*!< 0x00010FF4 N/A */
   __IM uint32_t RESERVED12[15362];
  __IOM uint32_t BT_AES_DAY_CNT;                /*!< 0x00020000 N/A */
  __IOM uint32_t PC_MATCH;                      /*!< 0x00020004 N/A */
  __IOM uint32_t PCX_PSLOTOFF;                  /*!< 0x00020008 N/A */
  __IOM uint32_t PCX_SLOTOFF;                   /*!< 0x0002000C N/A */
  __IOM uint32_t DC_PG_SLOTOFF;                 /*!< 0x00020010 N/A */
  __IOM uint32_t TX_PACKET_START_SLOT_CLK_CAP;  /*!< 0x00020014 N/A */
  __IOM uint32_t TX_PACKET_START_PSLOT_PCLK_CAP; /*!< 0x00020018 N/A */
  __IOM uint32_t TX_PACKET_END_SLOT_CLK_CAP;    /*!< 0x0002001C N/A */
  __IOM uint32_t TX_PACKET_END_PSLOT_PCLK_CAP;  /*!< 0x00020020 N/A */
  __IOM uint32_t RX_PACKET_START_SLOT_CLK_CAP;  /*!< 0x00020024 N/A */
  __IOM uint32_t RX_PACKET_START_PSLOT_PCLK_CAP; /*!< 0x00020028 N/A */
  __IOM uint32_t RX_PACKET_END_SLOT_CLK_CAP;    /*!< 0x0002002C N/A */
  __IOM uint32_t RX_PACKET_END_PSLOT_PCLK_CAP;  /*!< 0x00020030 N/A */
  __IOM uint32_t DC_NBTC_PCLK;                  /*!< 0x00020034 N/A */
  __IOM uint32_t DC_NBTC_CLK;                   /*!< 0x00020038 N/A */
  __IOM uint32_t DC_NBTC_PSLOT;                 /*!< 0x0002003C N/A */
   __IM uint32_t PCX_PCX2_PSLOT;                /*!< 0x00020040 N/A */
  __IOM uint32_t PCX_SLOT;                      /*!< 0x00020044 N/A */
  __IOM uint32_t DC_NBTC_SLOT;                  /*!< 0x00020048 N/A */
  __IOM uint32_t PCX_SLOT_NO_OFFSET;            /*!< 0x0002004C N/A */
  __IOM uint32_t PCX2_SLOT;                     /*!< 0x00020050 N/A */
  __IOM uint32_t PARK_CTL;                      /*!< 0x00020054 N/A */
  __IOM uint32_t PCX_TIMER_CTL;                 /*!< 0x00020058 N/A */
  __IOM uint32_t MOD_CALC_CTL;                  /*!< 0x0002005C N/A */
  __IOM uint32_t B_IN_AMODB1;                   /*!< 0x00020060 N/A */
  __IOM uint32_t A_IN_AMODB1;                   /*!< 0x00020064 N/A */
  __IOM uint32_t B_IN_AMODB2;                   /*!< 0x00020068 N/A */
  __IOM uint32_t A_IN_AMODB2;                   /*!< 0x0002006C N/A */
  __IOM uint32_t PCX_TIMER_VAL;                 /*!< 0x00020070 N/A */
  __IOM uint32_t DC_N_PSLOT_OFT;                /*!< 0x00020074 N/A */
  __IOM uint32_t DC_N_SLOT_OFT;                 /*!< 0x00020078 N/A */
  __IOM uint32_t PC_ACSCD_LO;                   /*!< 0x0002007C N/A */
  __IOM uint32_t PC_ACSCD_HI;                   /*!< 0x00020080 N/A */
  __IOM uint32_t EXT_SYNCH_RECV_CTRL;           /*!< 0x00020084 N/A */
  __IOM uint32_t EXT_SYNCH_RECV_RISE_CLK;       /*!< 0x00020088 N/A */
  __IOM uint32_t EXT_SYNCH_RECV_FALL_CLK;       /*!< 0x0002008C N/A */
  __IOM uint32_t EXT_SYNCH_TRIGGER_BT_CLK;      /*!< 0x00020090 N/A */
   __IM uint32_t EXT_SYNCH_TRIGGER_BT_PCLK;     /*!< 0x00020094 N/A */
  __IOM uint32_t EXT_SYNCH_RECV_RISE_SLOT;      /*!< 0x00020098 N/A */
  __IOM uint32_t EXT_SYNCH_RECV_FALL_SLOT;      /*!< 0x0002009C N/A */
   __IM uint32_t RESERVED13[2];
  __IOM uint32_t PC_CLK_REACHED;                /*!< 0x000200A8 N/A */
  __IOM uint32_t TASK_IND2;                     /*!< 0x000200AC N/A */
  __IOM uint32_t CIPHER_CALC_CFG_0;             /*!< 0x000200B0 N/A */
  __IOM uint32_t LCU_DEBUG_CTRL;                /*!< 0x000200B4 N/A */
  __IOM uint32_t DC_WIN_PKT2;                   /*!< 0x000200B8 N/A */
  __IOM uint32_t PCX_LAST_SYNCTR;               /*!< 0x000200BC N/A */
   __IM uint32_t RESERVED14;
  __IOM uint32_t PCX_PBTCLK;                    /*!< 0x000200C4 N/A */
  __IOM uint32_t PCX_BTCLK;                     /*!< 0x000200C8 N/A */
  __IOM uint32_t PCX_BTCLK_NO_OFFSET;           /*!< 0x000200CC N/A */
  __IOM uint32_t PCX2_PBTCLK;                   /*!< 0x000200D0 N/A */
  __IOM uint32_t PCX2_BTCLK;                    /*!< 0x000200D4 N/A */
  __IOM uint32_t FW_CLK_GATE_EN;                /*!< 0x000200D8 N/A */
  __IOM uint32_t TX_PACKET_START_NCLK_32BITS_CAP; /*!< 0x000200DC N/A */
  __IOM uint32_t TX_PACKET_END_NCLK_32BITS_CAP; /*!< 0x000200E0 N/A */
  __IOM uint32_t RX_PACKET_START_NCLK_32BITS_CAP; /*!< 0x000200E4 N/A */
  __IOM uint32_t RX_PACKET_END_NCLK_32BITS_CAP; /*!< 0x000200E8 N/A */
  __IOM uint32_t RX_FSM_CLOSE_NCLK_32BITS_CAP;  /*!< 0x000200EC N/A */
  __IOM uint32_t RX_FSM_CLOSE_SLOT_CLK_CAP;     /*!< 0x000200F0 N/A */
  __IOM uint32_t RX_FSM_CLOSE_PSLOT_PCLK_CAP;   /*!< 0x000200F4 N/A */
   __IM uint32_t AMODB1;                        /*!< 0x000200F8 N/A */
   __IM uint32_t AMODB2;                        /*!< 0x000200FC N/A */
   __IM uint32_t RESERVED15[192];
  __IOM uint32_t TX_POWER;                      /*!< 0x00020400 N/A */
  __IOM uint32_t TX_POWER_SEL1;                 /*!< 0x00020404 N/A */
  __IOM uint32_t TX_POWER_SEL2;                 /*!< 0x00020408 N/A */
  __IOM uint32_t TASK_IND;                      /*!< 0x0002040C N/A */
  __IOM uint32_t REMOTE_COUNTER;                /*!< 0x00020410 N/A */
  __IOM uint32_t COUNTR_THRELD;                 /*!< 0x00020414 N/A */
  __IOM uint32_t RTX_FIFO_CTL;                  /*!< 0x00020418 N/A */
  __IOM uint32_t DI_TEST_CTL;                   /*!< 0x0002041C N/A */
  __IOM uint32_t DI_RF_CTL0;                    /*!< 0x00020420 N/A */
  __IOM uint32_t DI_RF_CTL1;                    /*!< 0x00020424 N/A */
  __IOM uint32_t DI_TMODE_CTL;                  /*!< 0x00020428 N/A */
  __IOM uint32_t DI_TMODE_RX_HF;                /*!< 0x0002042C N/A */
  __IOM uint32_t DI_TMODE_TX_HF;                /*!< 0x00020430 N/A */
  __IOM uint32_t DI_TX_PATTERN;                 /*!< 0x00020434 N/A */
  __IOM uint32_t DI_TX_PATTERN_SEL;             /*!< 0x00020438 N/A */
  __IOM uint32_t DC_SRI_JTAG_ACCESS;            /*!< 0x0002043C N/A */
  __IOM uint32_t PHY_STATUS_INT_EN;             /*!< 0x00020440 N/A */
  __IOM uint32_t FSM_INTRP_ENABLE;              /*!< 0x00020444 N/A */
  __IOM uint32_t ECI_STATUS_INT_EN;             /*!< 0x00020448 N/A */
  __IOM uint32_t ECI_DUAL_EDGE;                 /*!< 0x0002044C N/A */
  __IOM uint32_t ECI_EDGTR_MODE;                /*!< 0x00020450 N/A */
  __IOM uint32_t ECI_INT_MASK;                  /*!< 0x00020454 N/A */
  __IOM uint32_t ECI_STATUS_INT_EN_B;           /*!< 0x00020458 N/A */
  __IOM uint32_t ECI_DUAL_EDGE_B;               /*!< 0x0002045C N/A */
  __IOM uint32_t ECI_EDGTR_MODE_B;              /*!< 0x00020460 N/A */
  __IOM uint32_t ECI_INT_MASK_B;                /*!< 0x00020464 N/A */
  __IOM uint32_t GCI_REG_TIMEOUT;               /*!< 0x00020468 N/A */
  __IOM uint32_t DC_SRI_RF_CTL0;                /*!< 0x0002046C N/A */
  __IOM uint32_t DC_SRI_RF_CTL1;                /*!< 0x00020470 N/A */
  __IOM uint32_t DC_T_PA_DOWN;                  /*!< 0x00020474 N/A */
  __IOM uint32_t DC_FHOUT;                      /*!< 0x00020478 N/A */
  __IOM uint32_t DC_FK_REMAP;                   /*!< 0x0002047C N/A */
  __IOM uint32_t DC_MISC_CTL;                   /*!< 0x00020480 N/A */
  __IOM uint32_t DC_X_CLK;                      /*!< 0x00020484 N/A */
  __IOM uint32_t ENCRYPTION_KEY0;               /*!< 0x00020488 N/A */
  __IOM uint32_t ENCRYPTION_KEY1;               /*!< 0x0002048C N/A */
  __IOM uint32_t ENCRYPTION_KEY2;               /*!< 0x00020490 N/A */
  __IOM uint32_t ENCRYPTION_KEY3;               /*!< 0x00020494 N/A */
  __IOM uint32_t SCOPE_CFG_2;                   /*!< 0x00020498 N/A */
  __IOM uint32_t SCOPE_CFG_0;                   /*!< 0x0002049C N/A */
  __IOM uint32_t SCOPE_CFG_1;                   /*!< 0x000204A0 N/A */
  __IOM uint32_t LCU_DEBUG_STAT;                /*!< 0x000204A4 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY0;            /*!< 0x000204A8 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY1;            /*!< 0x000204AC N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY2;            /*!< 0x000204B0 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY3;            /*!< 0x000204B4 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY4;            /*!< 0x000204B8 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY5;            /*!< 0x000204BC N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY6;            /*!< 0x000204C0 N/A */
  __IOM uint32_t LCU_DEBUG_HISTORY7;            /*!< 0x000204C4 N/A */
  __IOM uint32_t DC_NCLK_CTL;                   /*!< 0x000204C8 N/A */
  __IOM uint32_t SLOT_CTL;                      /*!< 0x000204CC N/A */
   __IM uint32_t RESERVED16[3];
  __IOM uint32_t PCX_CKOFF;                     /*!< 0x000204DC N/A */
   __IM uint32_t RESERVED17;
  __IOM uint32_t DC_PCXCLKDIFF;                 /*!< 0x000204E4 N/A */
  __IOM uint32_t DC_PCX_PCLKDIFF;               /*!< 0x000204E8 N/A */
  __IOM uint32_t DC_SLOT_OFFSET;                /*!< 0x000204EC N/A */
  __IOM uint32_t TX_RX_ANYTHING_TIME;           /*!< 0x000204F0 N/A */
  __IOM uint32_t DC_SMPL_CTL;                   /*!< 0x000204F4 N/A */
  __IOM uint32_t SR_OP_STATE;                   /*!< 0x000204F8 N/A */
  __IOM uint32_t DI_LCU_SUBSTATE0;              /*!< 0x000204FC N/A */
  __IOM uint32_t DI_LCU_SUBSTATE1;              /*!< 0x00020500 N/A */
  __IOM uint32_t WIMAX_CAP_PCLK;                /*!< 0x00020504 N/A */
  __IOM uint32_t PC0_HS_CAP_CLK;                /*!< 0x00020508 N/A */
  __IOM uint32_t PC1_HS_CAP_CLK;                /*!< 0x0002050C N/A */
  __IOM uint32_t PC2_HS_CAP_CLK;                /*!< 0x00020510 N/A */
  __IOM uint32_t PC3_HS_CAP_CLK;                /*!< 0x00020514 N/A */
  __IOM uint32_t PC4_HS_CAP_CLK;                /*!< 0x00020518 N/A */
  __IOM uint32_t DC_HOPST;                      /*!< 0x0002051C N/A */
  __IOM uint32_t DC_N_CLK_OFT;                  /*!< 0x00020520 N/A */
  __IOM uint32_t DC_N_PCLK_OFT;                 /*!< 0x00020524 N/A */
  __IOM uint32_t DC_WIN_PKT0;                   /*!< 0x00020528 N/A */
  __IOM uint32_t DC_WIN_PKT1;                   /*!< 0x0002052C N/A */
  __IOM uint32_t DC_WIN_PKT3;                   /*!< 0x00020530 N/A */
  __IOM uint32_t DC_WIN_TXCONFX;                /*!< 0x00020534 N/A */
  __IOM uint32_t TXCONFX_ST;                    /*!< 0x00020538 N/A */
  __IOM uint32_t DC_ICOEX;                      /*!< 0x0002053C N/A */
  __IOM uint32_t DC_ICOEX_FREQ0;                /*!< 0x00020540 N/A */
  __IOM uint32_t DC_ICOEX_FREQ1;                /*!< 0x00020544 N/A */
  __IOM uint32_t DC_ICOEX_FREQ2;                /*!< 0x00020548 N/A */
  __IOM uint32_t DC_ICOEX_FREQ3;                /*!< 0x0002054C N/A */
  __IOM uint32_t RPA_RESLV_STATUS_1;            /*!< 0x00020550 N/A */
  __IOM uint32_t RPA_RESLV_STATUS_2;            /*!< 0x00020554 N/A */
  __IOM uint32_t SYS_CLK_CAPTD;                 /*!< 0x00020558 N/A */
  __IOM uint32_t SYS_PCLK_CAPTD;                /*!< 0x0002055C N/A */
  __IOM uint32_t FW_SYNCH_WORD1_LO;             /*!< 0x00020560 N/A */
  __IOM uint32_t FW_SYNCH_WORD1_HI;             /*!< 0x00020564 N/A */
  __IOM uint32_t FW_SYNCH_WORD2_LO;             /*!< 0x00020568 N/A */
  __IOM uint32_t FW_SYNCH_WORD2_HI;             /*!< 0x0002056C N/A */
  __IOM uint32_t LTE_SNAP_CTRL;                 /*!< 0x00020570 N/A */
  __IOM uint32_t LTE_FRAME_SNAP_CLK;            /*!< 0x00020574 N/A */
  __IOM uint32_t LTE_MWS_RX_SNAP_CLK;           /*!< 0x00020578 N/A */
  __IOM uint32_t LTE_MWS_TX_SNAP_CLK;           /*!< 0x0002057C N/A */
   __IM uint32_t LTE_SNAP_PCLK;                 /*!< 0x00020580 N/A */
  __IOM uint32_t LTE_COEX_WIN0;                 /*!< 0x00020584 N/A */
  __IOM uint32_t LTE_COEX_WIN1;                 /*!< 0x00020588 N/A */
  __IOM uint32_t SYNCH_TRIGGER_OFFSET;          /*!< 0x0002058C N/A */
  __IOM uint32_t EXT_SYNCH_TRIGGER_SLOT;        /*!< 0x00020590 N/A */
  __IOM uint32_t EXT_SYNCH_TRIGGER_PSLOT;       /*!< 0x00020594 N/A */
  __IOM uint32_t PROG_BT_TRIGGER_CFG;           /*!< 0x00020598 N/A */
  __IOM uint32_t RTX_START_SEPARATE;            /*!< 0x0002059C N/A */
  __IOM uint32_t DC_N_CLK_WAKE_CNT;             /*!< 0x000205A0 N/A */
  __IOM uint32_t DC_ACODE_DLY;                  /*!< 0x000205A4 N/A */
  __IOM uint32_t DC_CR_OP_ST_EN_CNT;            /*!< 0x000205A8 N/A */
  __IOM uint32_t DC_RTX_START_CNT;              /*!< 0x000205AC N/A */
  __IOM uint32_t DC_PLL_EN_CNT;                 /*!< 0x000205B0 N/A */
  __IOM uint32_t GCI_COEX_OUT_MASK;             /*!< 0x000205B4 N/A */
  __IOM uint32_t DC_PG_CKOFF;                   /*!< 0x000205B8 N/A */
  __IOM uint32_t DC_INQ_CKOFF;                  /*!< 0x000205BC N/A */
  __IOM uint32_t DC_MSS_PC_INDX;                /*!< 0x000205C0 N/A */
  __IOM uint32_t PHY_STATUS;                    /*!< 0x000205C4 N/A */
  __IOM uint32_t SR_STATUS0;                    /*!< 0x000205C8 N/A */
  __IOM uint32_t DC_PC_CTX_IDX;                 /*!< 0x000205CC N/A */
   __IM uint32_t RESERVED18;
  __IOM uint32_t DC_IND_D_PTR;                  /*!< 0x000205D4 N/A */
  __IOM uint32_t RTX_DMA_CTL;                   /*!< 0x000205D8 N/A */
  __IOM uint32_t BPETS_CNTR1;                   /*!< 0x000205DC N/A */
  __IOM uint32_t BPETS_TXSTAMP;                 /*!< 0x000205E0 N/A */
  __IOM uint32_t BPETS_RXSTAMP;                 /*!< 0x000205E4 N/A */
  __IOM uint32_t BPETS_STAMPDELTA;              /*!< 0x000205E8 N/A */
  __IOM uint32_t BPL_SW_CNTL1;                  /*!< 0x000205EC N/A */
  __IOM uint32_t ECI_STATUS;                    /*!< 0x000205F0 N/A */
  __IOM uint32_t SYNCH_WIN;                     /*!< 0x000205F4 N/A */
  __IOM uint32_t FW_SWITCH_CTL;                 /*!< 0x000205F8 N/A */
  __IOM uint32_t NATIVE_CLK_32BITS_CTRL1;       /*!< 0x000205FC N/A */
  __IOM uint32_t NATIVE_CLK_32BITS_CTRL2;       /*!< 0x00020600 N/A */
  __IOM uint32_t PROG_BT_INT8_CFG;              /*!< 0x00020604 N/A */
  __IOM uint32_t PROG_BT_INT9_CFG;              /*!< 0x00020608 N/A */
  __IOM uint32_t PROG_BT_INT10_CFG;             /*!< 0x0002060C N/A */
  __IOM uint32_t PROG_BT_INT11_CFG;             /*!< 0x00020610 N/A */
  __IOM uint32_t PROG_BT_INT12_CFG;             /*!< 0x00020614 N/A */
  __IOM uint32_t PROG_BT_INT13_CFG;             /*!< 0x00020618 N/A */
  __IOM uint32_t PROG_BT_INT14_CFG;             /*!< 0x0002061C N/A */
  __IOM uint32_t PROG_BT_INT15_CFG;             /*!< 0x00020620 N/A */
  __IOM uint32_t TX_POWER_HI;                   /*!< 0x00020624 N/A */
  __IOM uint32_t MAC_DEBUG_MUX;                 /*!< 0x00020628 N/A */
   __IM uint32_t RESERVED19[373];
  __IOM uint32_t WIB_ADV_PKT_FILTER_CFG;        /*!< 0x00020C00 N/A */
  __IOM uint32_t WIB_ADV_PKT_FILTER_TGLCNT;     /*!< 0x00020C04 N/A */
  __IOM uint32_t WIB_T_IFS;                     /*!< 0x00020C08 N/A */
  __IOM uint32_t WIB_T_IFS_HI;                  /*!< 0x00020C0C N/A */
  __IOM uint32_t ACCESS_CODE_DLY;               /*!< 0x00020C10 N/A */
  __IOM uint32_t WIB_RESYNC_CLK;                /*!< 0x00020C14 N/A */
  __IOM uint32_t WIB_AUX_RTX_START;             /*!< 0x00020C18 N/A */
  __IOM uint32_t WIB_TIME_OFFSET;               /*!< 0x00020C1C N/A */
  __IOM uint32_t WIB_CR_OP_STATE;               /*!< 0x00020C20 N/A */
  __IOM uint32_t WIB_TX_PYLD_INFO;              /*!< 0x00020C24 N/A */
  __IOM uint32_t WIB_ACCESS;                    /*!< 0x00020C28 N/A */
  __IOM uint32_t WIB_ADV_ACS;                   /*!< 0x00020C2C N/A */
  __IOM uint32_t WIB_CTRL_REG;                  /*!< 0x00020C30 N/A */
  __IOM uint32_t WIB_DF_CTRL1_REG;              /*!< 0x00020C34 N/A */
  __IOM uint32_t WIB_DF_CTRL2_REG;              /*!< 0x00020C38 N/A */
   __IM uint32_t WIB_DF_CTRL3_REG;              /*!< 0x00020C3C N/A */
  __IOM uint32_t WIB_DF_CTRL4_REG;              /*!< 0x00020C40 N/A */
   __IM uint32_t WIB_DF_CTRL5_REG;              /*!< 0x00020C44 N/A */
  __IOM uint32_t WIB_PKT_LOG;                   /*!< 0x00020C48 N/A */
  __IOM uint32_t WIB_DF_SPARE_REG;              /*!< 0x00020C4C N/A */
  __IOM uint32_t WIB_CHAN;                      /*!< 0x00020C50 N/A */
  __IOM uint32_t WIB_SEED;                      /*!< 0x00020C54 N/A */
  __IOM uint32_t WIB_TXA_LO;                    /*!< 0x00020C58 N/A */
  __IOM uint32_t WIB_TXA_HI;                    /*!< 0x00020C5C N/A */
  __IOM uint32_t WIB_ADVA_LO;                   /*!< 0x00020C60 N/A */
  __IOM uint32_t WIB_ADVA_HI;                   /*!< 0x00020C64 N/A */
  __IOM uint32_t WIB_SCANA_LO;                  /*!< 0x00020C68 N/A */
  __IOM uint32_t WIB_SCANA_HI;                  /*!< 0x00020C6C N/A */
  __IOM uint32_t WIB_CONN_LFSR;                 /*!< 0x00020C70 N/A */
  __IOM uint32_t WIB_INTERLAT_TIMER;            /*!< 0x00020C74 N/A */
  __IOM uint32_t WIB_T0_CNT;                    /*!< 0x00020C78 N/A */
  __IOM uint32_t WIB_COEX_WIN0;                 /*!< 0x00020C7C N/A */
  __IOM uint32_t WIB_COEX_WIN1;                 /*!< 0x00020C80 N/A */
  __IOM uint32_t WIB_INITA_LO;                  /*!< 0x00020C84 N/A */
  __IOM uint32_t WIB_INITA_HI;                  /*!< 0x00020C88 N/A */
  __IOM uint32_t WIB_SCANA_LR_LO;               /*!< 0x00020C8C N/A */
  __IOM uint32_t WIB_SCANA_LR_HI;               /*!< 0x00020C90 N/A */
  __IOM uint32_t WIB_INITA_LR_LO;               /*!< 0x00020C94 N/A */
  __IOM uint32_t WIB_INITA_LR_HI;               /*!< 0x00020C98 N/A */
  __IOM uint32_t WIB_AA;                        /*!< 0x00020C9C N/A */
  __IOM uint32_t WIB_PKT_END_MAX_CNT;           /*!< 0x00020CA0 N/A */
  __IOM uint32_t WIB_SES_KEY0;                  /*!< 0x00020CA4 N/A */
  __IOM uint32_t WIB_SES_KEY1;                  /*!< 0x00020CA8 N/A */
  __IOM uint32_t WIB_SES_KEY2;                  /*!< 0x00020CAC N/A */
  __IOM uint32_t WIB_SES_KEY3;                  /*!< 0x00020CB0 N/A */
  __IOM uint32_t WIB_CTR_IV0;                   /*!< 0x00020CB4 N/A */
  __IOM uint32_t WIB_CTR_IV1;                   /*!< 0x00020CB8 N/A */
  __IOM uint32_t WIB_CTR_IV2;                   /*!< 0x00020CBC N/A */
  __IOM uint32_t WIB_CTR_IV3;                   /*!< 0x00020CC0 N/A */
  __IOM uint32_t WIB_CTR0_IV0;                  /*!< 0x00020CC4 N/A */
  __IOM uint32_t WIB_CTR0_IV1;                  /*!< 0x00020CC8 N/A */
  __IOM uint32_t WIB_CTR0_IV2;                  /*!< 0x00020CCC N/A */
  __IOM uint32_t WIB_CTR0_IV3;                  /*!< 0x00020CD0 N/A */
  __IOM uint32_t WIB_CTR2_IV0;                  /*!< 0x00020CD4 N/A */
  __IOM uint32_t WIB_CTR2_IV1;                  /*!< 0x00020CD8 N/A */
  __IOM uint32_t WIB_CTR2_IV2;                  /*!< 0x00020CDC N/A */
  __IOM uint32_t WIB_CTR2_IV3;                  /*!< 0x00020CE0 N/A */
  __IOM uint32_t WIB_RDCTR0_IV0;                /*!< 0x00020CE4 N/A */
  __IOM uint32_t WIB_RDCTR0_IV1;                /*!< 0x00020CE8 N/A */
  __IOM uint32_t WIB_RDCTR0_IV2;                /*!< 0x00020CEC N/A */
  __IOM uint32_t WIB_RDCTR0_IV3;                /*!< 0x00020CF0 N/A */
  __IOM uint32_t WIB_RTX_START;                 /*!< 0x00020CF4 N/A */
  __IOM uint32_t WIB_WH_LIST1_HI;               /*!< 0x00020CF8 N/A */
  __IOM uint32_t WIB_REPL_PKT;                  /*!< 0x00020CFC N/A */
  __IOM uint32_t WIB_RTX_CTRL;                  /*!< 0x00020D00 N/A */
  __IOM uint32_t WIB_RTX_CTRL2;                 /*!< 0x00020D04 N/A */
  __IOM uint32_t WIB_AES_KEYVALID;              /*!< 0x00020D08 N/A */
  __IOM uint32_t WIB_MIC_B0;                    /*!< 0x00020D0C N/A */
  __IOM uint32_t WIB_ERROR_INJ;                 /*!< 0x00020D10 N/A */
  __IOM uint32_t CIPHER_CFG;                    /*!< 0x00020D14 N/A */
  __IOM uint32_t WIB_NEW_PKT_TYPE_CTRL;         /*!< 0x00020D18 N/A */
  __IOM uint32_t WIB_ADV_EXT_CTRL;              /*!< 0x00020D1C N/A */
  __IOM uint32_t WIB_AUX_PTR_CTRL;              /*!< 0x00020D20 N/A */
  __IOM uint32_t WIB_AUX_PTR_CTRL2;             /*!< 0x00020D24 N/A */
  __IOM uint32_t WIB_AUX_PTR_CTRL3;             /*!< 0x00020D28 N/A */
  __IOM uint32_t WIB_AUX_PTR_CTRL4;             /*!< 0x00020D2C N/A */
  __IOM uint32_t WIB_AUX_PTR_CTRL5;             /*!< 0x00020D30 N/A */
  __IOM uint32_t ADV_ISO_CRC_SEED;              /*!< 0x00020D34 N/A */
  __IOM uint32_t WIB_FHC_CTRL;                  /*!< 0x00020D38 N/A */
  __IOM uint32_t USED_CHANNEL0;                 /*!< 0x00020D3C N/A */
  __IOM uint32_t USED_CHANNEL1;                 /*!< 0x00020D40 N/A */
  __IOM uint32_t ISO_ACCESS_CODE;               /*!< 0x00020D44 N/A */
  __IOM uint32_t WIB_EVENT_COUNTER;             /*!< 0x00020D48 N/A */
  __IOM uint32_t HW_FW_THRESLD;                 /*!< 0x00020D4C N/A */
  __IOM uint32_t WIB_SYNC_INFO_CTRL;            /*!< 0x00020D50 N/A */
  __IOM uint32_t WIB_SYNC_INFO_CTRL2;           /*!< 0x00020D54 N/A */
  __IOM uint32_t ADV_EXT_LOG;                   /*!< 0x00020D58 N/A */
  __IOM uint32_t ADV_EXT_STATUS;                /*!< 0x00020D5C N/A */
  __IOM uint32_t LELR_ACCS_TERM;                /*!< 0x00020D60 N/A */
  __IOM uint32_t LELR_CTRL;                     /*!< 0x00020D64 N/A */
  __IOM uint32_t LELR_CTRL2;                    /*!< 0x00020D68 N/A */
  __IOM uint32_t LELR_STATUS;                   /*!< 0x00020D6C N/A */
  __IOM uint32_t LELR_RX_AA;                    /*!< 0x00020D70 N/A */
  __IOM uint32_t ADV_EXT_DBG1;                  /*!< 0x00020D74 N/A */
  __IOM uint32_t ADV_EXT_DBG2;                  /*!< 0x00020D78 N/A */
  __IOM uint32_t DI_TEST_CTL2;                  /*!< 0x00020D7C N/A */
  __IOM uint32_t WIB_MCMP_CTRL1;                /*!< 0x00020D80 N/A */
  __IOM uint32_t WIB_MCMP_CTRL2;                /*!< 0x00020D84 N/A */
   __IM uint32_t WIB_CRC_FILTER_NO_WL_0;        /*!< 0x00020D88 N/A */
  __IOM uint32_t WIB_CRC_FILTER_NO_WL_1;        /*!< 0x00020D8C N/A */
  __IOM uint32_t WIB_CRC_FILTER_NO_WL_2;        /*!< 0x00020D90 N/A */
  __IOM uint32_t WIB_CTRL_REG2;                 /*!< 0x00020D94 N/A */
  __IOM uint32_t WIB_LE2M_ADV_ACS1;             /*!< 0x00020D98 N/A */
  __IOM uint32_t WIB_LE2M_ADV_ACS2;             /*!< 0x00020D9C N/A */
  __IOM uint32_t WIB_LE2M_DATA_ACS1;            /*!< 0x00020DA0 N/A */
  __IOM uint32_t WIB_LE2M_DATA_ACS2;            /*!< 0x00020DA4 N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL1;            /*!< 0x00020DA8 N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL2;            /*!< 0x00020DAC N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL3;            /*!< 0x00020DB0 N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL4;            /*!< 0x00020DB4 N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL5;            /*!< 0x00020DB8 N/A */
  __IOM uint32_t WIB_CONN_TRX_CTRL6;            /*!< 0x00020DBC N/A */
  __IOM uint32_t WIB_CONN_TRX_START_TIMING;     /*!< 0x00020DC0 N/A */
  __IOM uint32_t WIB_CONN_TRX_RF_READY_TIMING;  /*!< 0x00020DC4 N/A */
  __IOM uint32_t PCX_RESYNC_PSLOT;              /*!< 0x00020DC8 N/A */
  __IOM uint32_t PCX_RESYNC_SLOT;               /*!< 0x00020DCC N/A */
  __IOM uint32_t WIB_TX_CRC;                    /*!< 0x00020DD0 N/A */
  __IOM uint32_t WIB_RX_CRC_SYNDROME;           /*!< 0x00020DD4 N/A */
  __IOM uint32_t WIB_RTX_START_SEPARATE;        /*!< 0x00020DD8 N/A */
   __IM uint32_t WIB_CONN_TRX_STATUS1;          /*!< 0x00020DDC N/A */
  __IOM uint32_t WIB_ADV_CYPHER_CTRL;           /*!< 0x00020DE0 N/A */
  __IOM uint32_t WIB_ADV_AES_COUNTER1;          /*!< 0x00020DE4 N/A */
  __IOM uint32_t WIB_ADV_AES_COUNTER2;          /*!< 0x00020DE8 N/A */
  __IOM uint32_t WIB_PREAMBLE_SIZE;             /*!< 0x00020DEC N/A */
  __IOM uint32_t WIB_LE2M_SYNC_WORD1;           /*!< 0x00020DF0 N/A */
  __IOM uint32_t WIB_LE2M_SYNC_WORD2;           /*!< 0x00020DF4 N/A */
  __IOM uint32_t CIPHER_CALC_STATUS_0;          /*!< 0x00020DF8 N/A */
  __IOM uint32_t CIPHER_CALC_STATUS_1;          /*!< 0x00020DFC N/A */
  __IOM uint32_t CIPHER_CALC_STATUS_2;          /*!< 0x00020E00 N/A */
  __IOM uint32_t CIPHER_CALC_STATUS_3;          /*!< 0x00020E04 N/A */
  __IOM uint32_t CIPHER_CALC_STATUS_4;          /*!< 0x00020E08 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_1;             /*!< 0x00020E0C N/A */
  __IOM uint32_t CIPHER_CALC_CFG_2;             /*!< 0x00020E10 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_3;             /*!< 0x00020E14 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_4;             /*!< 0x00020E18 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_5;             /*!< 0x00020E1C N/A */
  __IOM uint32_t CIPHER_CALC_CFG_6;             /*!< 0x00020E20 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_7;             /*!< 0x00020E24 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_8;             /*!< 0x00020E28 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_9;             /*!< 0x00020E2C N/A */
  __IOM uint32_t CIPHER_CALC_CFG_10;            /*!< 0x00020E30 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_11;            /*!< 0x00020E34 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_12;            /*!< 0x00020E38 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_13;            /*!< 0x00020E3C N/A */
  __IOM uint32_t CIPHER_CALC_CFG_14;            /*!< 0x00020E40 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_15;            /*!< 0x00020E44 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_16;            /*!< 0x00020E48 N/A */
  __IOM uint32_t CIPHER_CALC_CFG_17;            /*!< 0x00020E4C N/A */
  __IOM uint32_t CIPHER_CALC_CFG_18;            /*!< 0x00020E50 N/A */
  __IOM uint32_t DC_CAP_SYNCCNT;                /*!< 0x00020E54 N/A */
  __IOM uint32_t WIB_TXPKTCTR_LO;               /*!< 0x00020E58 N/A */
  __IOM uint32_t WIB_TXPKTCTR_HI;               /*!< 0x00020E5C N/A */
  __IOM uint32_t WIB_RXPKTCTR_LO;               /*!< 0x00020E60 N/A */
  __IOM uint32_t WIB_RXPKTCTR_HI;               /*!< 0x00020E64 N/A */
  __IOM uint32_t WIB_AES_STATUS;                /*!< 0x00020E68 N/A */
  __IOM uint32_t WIB_AES2_STATUS;               /*!< 0x00020E6C N/A */
  __IOM uint32_t WIB_RX_STATUS;                 /*!< 0x00020E70 N/A */
  __IOM uint32_t INIT_TX_SYSRAM_ADDR_BUF1;      /*!< 0x00020E74 N/A */
  __IOM uint32_t INIT_TX_SYSRAM_ADDR_BUF2;      /*!< 0x00020E78 N/A */
  __IOM uint32_t INIT_RX_SYSRAM_ADDR;           /*!< 0x00020E7C N/A */
  __IOM uint32_t INIT_RX_SYSRAM_ADDR_MLSE;      /*!< 0x00020E80 N/A */
  __IOM uint32_t INIT_RX_SYSRAM_ADDR_KEYSTREAM; /*!< 0x00020E84 N/A */
  __IOM uint32_t TASK_IND3;                     /*!< 0x00020E88 N/A */
  __IOM uint32_t RESOLVE_IRKX_EN;               /*!< 0x00020E8C N/A */
  __IOM uint32_t RPA_RESLV_STATUS_3;            /*!< 0x00020E90 N/A */
  __IOM uint32_t WIB_CRC_CAPTURED;              /*!< 0x00020E94 N/A */
  __IOM uint32_t WIB_CRC_CAPTURED_MLSE;         /*!< 0x00020E98 N/A */
  __IOM uint32_t WIB_HADM_TX_CTRL1;             /*!< 0x00020E9C N/A */
  __IOM uint32_t WIB_HADM_RX_CTRL1;             /*!< 0x00020EA0 N/A */
  __IOM uint32_t WIB_HADM_RX_CTRL2;             /*!< 0x00020EA4 N/A */
  __IOM uint32_t WIB_HADM_MISC_CTRL1;           /*!< 0x00020EA8 N/A */
  __IOM uint32_t WIB_HADM_MISC_CTRL2;           /*!< 0x00020EAC N/A */
  __IOM uint32_t WIB_HADM_MISC_CTRL3;           /*!< 0x00020EB0 N/A */
  __IOM uint32_t WIB_ACCESS_HI;                 /*!< 0x00020EB4 N/A */
  __IOM uint32_t WIB_ADV_ACS_HI;                /*!< 0x00020EB8 N/A */
  __IOM uint32_t WIB_DATA_LEN_OVR;              /*!< 0x00020EBC N/A */
  __IOM uint32_t WIB_RTX_CTRL3;                 /*!< 0x00020EC0 N/A */
   __IM uint32_t RESERVED20[3455];
  __IOM uint32_t BTSCH_BANK00_CTL;              /*!< 0x000244C0 N/A */
  __IOM uint32_t BTSCH_BANK01_CTL;              /*!< 0x000244C4 N/A */
  __IOM uint32_t BTSCH_BANK02_CTL;              /*!< 0x000244C8 N/A */
  __IOM uint32_t BTSCH_BANK03_CTL;              /*!< 0x000244CC N/A */
  __IOM uint32_t BTSCH_BANK04_CTL;              /*!< 0x000244D0 N/A */
  __IOM uint32_t BTSCH_BANK05_CTL;              /*!< 0x000244D4 N/A */
  __IOM uint32_t BTSCH_BANK06_CTL;              /*!< 0x000244D8 N/A */
  __IOM uint32_t BTSCH_BANK07_CTL;              /*!< 0x000244DC N/A */
  __IOM uint32_t BTSCH_BANK08_CTL;              /*!< 0x000244E0 N/A */
  __IOM uint32_t BTSCH_BANK09_CTL;              /*!< 0x000244E4 N/A */
  __IOM uint32_t BTSCH_BANK10_CTL;              /*!< 0x000244E8 N/A */
  __IOM uint32_t BTSCH_BANK11_CTL;              /*!< 0x000244EC N/A */
  __IOM uint32_t BTSCH_BANK12_CTL;              /*!< 0x000244F0 N/A */
  __IOM uint32_t BTSCH_BANK13_CTL;              /*!< 0x000244F4 N/A */
  __IOM uint32_t BTSCH_BANK14_CTL;              /*!< 0x000244F8 N/A */
  __IOM uint32_t BTSCH_BANK15_CTL;              /*!< 0x000244FC N/A */
  __IOM uint32_t BTSCH_BANK00_TIME_CTL;         /*!< 0x00024500 N/A */
  __IOM uint32_t BTSCH_BANK01_TIME_CTL;         /*!< 0x00024504 N/A */
  __IOM uint32_t BTSCH_BANK02_TIME_CTL;         /*!< 0x00024508 N/A */
  __IOM uint32_t BTSCH_BANK03_TIME_CTL;         /*!< 0x0002450C N/A */
  __IOM uint32_t BTSCH_BANK04_TIME_CTL;         /*!< 0x00024510 N/A */
  __IOM uint32_t BTSCH_BANK05_TIME_CTL;         /*!< 0x00024514 N/A */
  __IOM uint32_t BTSCH_BANK06_TIME_CTL;         /*!< 0x00024518 N/A */
  __IOM uint32_t BTSCH_BANK07_TIME_CTL;         /*!< 0x0002451C N/A */
  __IOM uint32_t BTSCH_BANK08_TIME_CTL;         /*!< 0x00024520 N/A */
  __IOM uint32_t BTSCH_BANK09_TIME_CTL;         /*!< 0x00024524 N/A */
  __IOM uint32_t BTSCH_BANK10_TIME_CTL;         /*!< 0x00024528 N/A */
  __IOM uint32_t BTSCH_BANK11_TIME_CTL;         /*!< 0x0002452C N/A */
  __IOM uint32_t BTSCH_BANK12_TIME_CTL;         /*!< 0x00024530 N/A */
  __IOM uint32_t BTSCH_BANK13_TIME_CTL;         /*!< 0x00024534 N/A */
  __IOM uint32_t BTSCH_BANK14_TIME_CTL;         /*!< 0x00024538 N/A */
  __IOM uint32_t BTSCH_BANK15_TIME_CTL;         /*!< 0x0002453C N/A */
  __IOM uint32_t BTSCH_BANK00_DELTA_TIME_CTL;   /*!< 0x00024540 N/A */
  __IOM uint32_t BTSCH_BANK01_DELTA_TIME_CTL;   /*!< 0x00024544 N/A */
  __IOM uint32_t BTSCH_BANK02_DELTA_TIME_CTL;   /*!< 0x00024548 N/A */
  __IOM uint32_t BTSCH_BANK03_DELTA_TIME_CTL;   /*!< 0x0002454C N/A */
  __IOM uint32_t BTSCH_BANK04_DELTA_TIME_CTL;   /*!< 0x00024550 N/A */
  __IOM uint32_t BTSCH_BANK05_DELTA_TIME_CTL;   /*!< 0x00024554 N/A */
  __IOM uint32_t BTSCH_BANK06_DELTA_TIME_CTL;   /*!< 0x00024558 N/A */
  __IOM uint32_t BTSCH_BANK07_DELTA_TIME_CTL;   /*!< 0x0002455C N/A */
  __IOM uint32_t BTSCH_BANK08_DELTA_TIME_CTL;   /*!< 0x00024560 N/A */
  __IOM uint32_t BTSCH_BANK09_DELTA_TIME_CTL;   /*!< 0x00024564 N/A */
  __IOM uint32_t BTSCH_BANK10_DELTA_TIME_CTL;   /*!< 0x00024568 N/A */
  __IOM uint32_t BTSCH_BANK11_DELTA_TIME_CTL;   /*!< 0x0002456C N/A */
  __IOM uint32_t BTSCH_BANK12_DELTA_TIME_CTL;   /*!< 0x00024570 N/A */
  __IOM uint32_t BTSCH_BANK13_DELTA_TIME_CTL;   /*!< 0x00024574 N/A */
  __IOM uint32_t BTSCH_BANK14_DELTA_TIME_CTL;   /*!< 0x00024578 N/A */
  __IOM uint32_t BTSCH_BANK15_DELTA_TIME_CTL;   /*!< 0x0002457C N/A */
  __IOM uint32_t BTSCH_BANK00_CFG;              /*!< 0x00024580 N/A */
  __IOM uint32_t BTSCH_BANK01_CFG;              /*!< 0x00024584 N/A */
  __IOM uint32_t BTSCH_BANK02_CFG;              /*!< 0x00024588 N/A */
  __IOM uint32_t BTSCH_BANK03_CFG;              /*!< 0x0002458C N/A */
  __IOM uint32_t BTSCH_BANK04_CFG;              /*!< 0x00024590 N/A */
  __IOM uint32_t BTSCH_BANK05_CFG;              /*!< 0x00024594 N/A */
  __IOM uint32_t BTSCH_BANK06_CFG;              /*!< 0x00024598 N/A */
  __IOM uint32_t BTSCH_BANK07_CFG;              /*!< 0x0002459C N/A */
  __IOM uint32_t BTSCH_BANK08_CFG;              /*!< 0x000245A0 N/A */
  __IOM uint32_t BTSCH_BANK09_CFG;              /*!< 0x000245A4 N/A */
  __IOM uint32_t BTSCH_BANK10_CFG;              /*!< 0x000245A8 N/A */
  __IOM uint32_t BTSCH_BANK11_CFG;              /*!< 0x000245AC N/A */
  __IOM uint32_t BTSCH_BANK12_CFG;              /*!< 0x000245B0 N/A */
  __IOM uint32_t BTSCH_BANK13_CFG;              /*!< 0x000245B4 N/A */
  __IOM uint32_t BTSCH_BANK14_CFG;              /*!< 0x000245B8 N/A */
  __IOM uint32_t BTSCH_BANK15_CFG;              /*!< 0x000245BC N/A */
  __IOM uint32_t BTSCH_BANK00_PTR;              /*!< 0x000245C0 N/A */
  __IOM uint32_t BTSCH_BANK01_PTR;              /*!< 0x000245C4 N/A */
  __IOM uint32_t BTSCH_BANK02_PTR;              /*!< 0x000245C8 N/A */
  __IOM uint32_t BTSCH_BANK03_PTR;              /*!< 0x000245CC N/A */
  __IOM uint32_t BTSCH_BANK04_PTR;              /*!< 0x000245D0 N/A */
  __IOM uint32_t BTSCH_BANK05_PTR;              /*!< 0x000245D4 N/A */
  __IOM uint32_t BTSCH_BANK06_PTR;              /*!< 0x000245D8 N/A */
  __IOM uint32_t BTSCH_BANK07_PTR;              /*!< 0x000245DC N/A */
  __IOM uint32_t BTSCH_BANK08_PTR;              /*!< 0x000245E0 N/A */
  __IOM uint32_t BTSCH_BANK09_PTR;              /*!< 0x000245E4 N/A */
  __IOM uint32_t BTSCH_BANK10_PTR;              /*!< 0x000245E8 N/A */
  __IOM uint32_t BTSCH_BANK11_PTR;              /*!< 0x000245EC N/A */
  __IOM uint32_t BTSCH_BANK12_PTR;              /*!< 0x000245F0 N/A */
  __IOM uint32_t BTSCH_BANK13_PTR;              /*!< 0x000245F4 N/A */
  __IOM uint32_t BTSCH_BANK14_PTR;              /*!< 0x000245F8 N/A */
  __IOM uint32_t BTSCH_BANK15_PTR;              /*!< 0x000245FC N/A */
   __IM uint32_t RESERVED21[3712];
  __IOM uint32_t IRK_LIST_MEM_START;            /*!< 0x00028000 N/A */
   __IM uint32_t RESERVED22[79];
  __IOM uint32_t IRK_LIST_MEM_END;              /*!< 0x00028140 N/A */
   __IM uint32_t RESERVED23[47];
  __IOM uint32_t WHITE_LIST_MEM_START;          /*!< 0x00028200 N/A */
   __IM uint32_t RESERVED24[127];
  __IOM uint32_t WHITE_LIST_MEM_HI_START;       /*!< 0x00028400 N/A */
   __IM uint32_t RESERVED25[126];
  __IOM uint32_t WHITE_LIST_MEM_END;            /*!< 0x000285FC N/A */
  __IOM uint32_t CRC_MEM_START;                 /*!< 0x00028600 N/A */
   __IM uint32_t RESERVED26[126];
  __IOM uint32_t CRC_MEM_END;                   /*!< 0x000287FC N/A */
  __IOM uint32_t CIPHER_CALC_MEM_START;         /*!< 0x00028800 N/A */
   __IM uint32_t RESERVED27[254];
  __IOM uint32_t CIPHER_CALC_MEM_END;           /*!< 0x00028BFC N/A */
  __IOM uint32_t ADI_MEM_START;                 /*!< 0x00028C00 N/A */
   __IM uint32_t RESERVED28[126];
  __IOM uint32_t ADI_MEM_END;                   /*!< 0x00028DFC N/A */
  __IOM uint32_t ADV_ADDR_MEM_START;            /*!< 0x00028E00 N/A */
   __IM uint32_t RESERVED29[62];
  __IOM uint32_t ADV_ADDR_MEM_END;              /*!< 0x00028EFC N/A */
   __IM uint32_t RESERVED30[7232];
  __IOM uint32_t PSKSYNCWORDLOW32BIT;           /*!< 0x00030000 N/A */
  __IOM uint32_t PSKSYNCWORDHIGH16BIT;          /*!< 0x00030004 N/A */
  __IOM uint32_t RXPSKCTRL1_0;                  /*!< 0x00030008 N/A */
  __IOM uint32_t RXPSKCTRL3;                    /*!< 0x0003000C N/A */
  __IOM uint32_t RXPSKCTRL2_4;                  /*!< 0x00030010 N/A */
  __IOM uint32_t TXQPSKLUTCTRL_RXPSKPHERR1;     /*!< 0x00030014 N/A */
  __IOM uint32_t TX8PSKLUTCTRL1_0;              /*!< 0x00030018 N/A */
  __IOM uint32_t RXPSKMAGERR;                   /*!< 0x0003001C N/A */
   __IM uint32_t RXPSKPHERRACCUM_AVGMAXRO;      /*!< 0x00030020 N/A */
   __IM uint32_t RXPSKPHERRCNT_SYMBOLCNTRO;     /*!< 0x00030024 N/A */
  __IOM uint32_t RXPSKPHERRMAGCNTRO;            /*!< 0x00030028 N/A */
  __IOM uint32_t PSKCORDICMAGRO;                /*!< 0x0003002C N/A */
  __IOM uint32_t QPSKGAIN;                      /*!< 0x00030030 N/A */
  __IOM uint32_t RXBLOCKSELBDR_EDR;             /*!< 0x00030034 N/A */
  __IOM uint32_t TX_DIGGAINQ2_Q1;               /*!< 0x00030038 N/A */
  __IOM uint32_t TX_DIGGAINQ4_Q3;               /*!< 0x0003003C N/A */
  __IOM uint32_t BDRMLSE2_1;                    /*!< 0x00030040 N/A */
  __IOM uint32_t BDRMLSE4_3;                    /*!< 0x00030044 N/A */
  __IOM uint32_t WEAKSYMBTHRESDQPSK_D8PSK;      /*!< 0x00030048 N/A */
  __IOM uint32_t PSKACCCNTRO;                   /*!< 0x0003004C N/A */
  __IOM uint32_t BTMMDINJENSEL;                 /*!< 0x00030050 N/A */
  __IOM uint32_t BTMMDINJCAPDELAY;              /*!< 0x00030054 N/A */
  __IOM uint32_t HADMMEASK1_01;                 /*!< 0x00030058 N/A */
  __IOM uint32_t HADMMEASK1_23;                 /*!< 0x0003005C N/A */
  __IOM uint32_t HADMMEASK1_45;                 /*!< 0x00030060 N/A */
  __IOM uint32_t HADMMEASK1_67;                 /*!< 0x00030064 N/A */
  __IOM uint32_t HADMMEASK1_89;                 /*!< 0x00030068 N/A */
  __IOM uint32_t HADMMEASK2_01;                 /*!< 0x0003006C N/A */
  __IOM uint32_t HADMMEASK2_23;                 /*!< 0x00030070 N/A */
  __IOM uint32_t HADMMEASK2_45;                 /*!< 0x00030074 N/A */
  __IOM uint32_t HADMMEASK2_67;                 /*!< 0x00030078 N/A */
  __IOM uint32_t HADMMEASK2_89;                 /*!< 0x0003007C N/A */
  __IOM uint32_t HADMMEASK12_F;                 /*!< 0x00030080 N/A */
  __IOM uint32_t HADMMEASITER0123;              /*!< 0x00030084 N/A */
  __IOM uint32_t HADMMEASITER4567;              /*!< 0x00030088 N/A */
  __IOM uint32_t HADMMEASITER89F;               /*!< 0x0003008C N/A */
  __IOM uint32_t HADMCTRL;                      /*!< 0x00030090 N/A */
  __IOM uint32_t HADMNCOSTEP;                   /*!< 0x00030094 N/A */
  __IOM uint32_t HADMCAL_DCOCCTRL;              /*!< 0x00030098 N/A */
   __IM uint32_t HADMCALPHASORIQ;               /*!< 0x0003009C N/A */
   __IM uint32_t HADMFREQPHASEEST;              /*!< 0x000300A0 N/A */
   __IM uint32_t HADMCALPHASORIQ1;              /*!< 0x000300A4 N/A */
   __IM uint32_t HADMFREQPHASEEST1;             /*!< 0x000300A8 N/A */
   __IM uint32_t HADMCALPHASORIQ2;              /*!< 0x000300AC N/A */
   __IM uint32_t HADMFREQPHASEEST2;             /*!< 0x000300B0 N/A */
   __IM uint32_t HADMCALPHASORIQ3;              /*!< 0x000300B4 N/A */
   __IM uint32_t HADMFREQPHASEEST3;             /*!< 0x000300B8 N/A */
  __IOM uint32_t HADMMODE0FREQEST1;             /*!< 0x000300BC N/A */
  __IOM uint32_t HADMMODE0FREQEST2;             /*!< 0x000300C0 N/A */
  __IOM uint32_t HADMMODE0FREQEST3;             /*!< 0x000300C4 N/A */
  __IOM uint32_t HADMPUCTRLTX_HADMPUCTRLTXBLE;  /*!< 0x000300C8 N/A */
  __IOM uint32_t HADMTONEPUCTRL_HADMTONEPUCTRLBLE; /*!< 0x000300CC N/A */
  __IOM uint32_t BTADCCAPCTRL;                  /*!< 0x000300D0 N/A */
  __IOM uint32_t BTBPETSCTRL;                   /*!< 0x000300D4 N/A */
   __IM uint32_t AGCTONESTATUS0;                /*!< 0x000300D8 N/A */
   __IM uint32_t AGCTONESTATUS1;                /*!< 0x000300DC N/A */
   __IM uint32_t AGCTONESTATUS2;                /*!< 0x000300E0 N/A */
  __IOM uint32_t AGCTONESTATUS3;                /*!< 0x000300E4 N/A */
   __IM uint32_t RESERVED31[7];
  __IOM uint32_t SYNCAARDBK;                    /*!< 0x00030104 N/A */
   __IM uint32_t RESERVED32[8];
  __IOM uint32_t DCOFFCOMPI_Q;                  /*!< 0x00030128 N/A */
  __IOM uint32_t DCOFFCOMPI_Q1;                 /*!< 0x0003012C N/A */
  __IOM uint32_t DCOFFCOMPI_Q2;                 /*!< 0x00030130 N/A */
  __IOM uint32_t DCOFFCOMPI_Q3;                 /*!< 0x00030134 N/A */
  __IOM uint32_t DCOFFCOMPI_Q4;                 /*!< 0x00030138 N/A */
  __IOM uint32_t IQCOMP0;                       /*!< 0x0003013C N/A */
  __IOM uint32_t IQCOMP2_1;                     /*!< 0x00030140 N/A */
  __IOM uint32_t IQCOMP4_3;                     /*!< 0x00030144 N/A */
  __IOM uint32_t HADMRXANTOFFSETHADMEN;         /*!< 0x00030148 N/A */
  __IOM uint32_t HADMRXSAMPLEOFFSETDUR;         /*!< 0x0003014C N/A */
  __IOM uint32_t HADMRXSAMPLERTTENDUR;          /*!< 0x00030150 N/A */
  __IOM uint32_t HADMRXSAMPLESYNCTDDSRATE;      /*!< 0x00030154 N/A */
   __IM uint32_t HADMRXSAMPLECNTSTA;            /*!< 0x00030158 N/A */
   __IM uint32_t HADMRXSAMPLECNTSTA1;           /*!< 0x0003015C N/A */
  __IOM uint32_t HADMCALPUOVR;                  /*!< 0x00030160 N/A */
  __IOM uint32_t DSADCPURXPUCTRLCAL;            /*!< 0x00030164 N/A */
  __IOM uint32_t DEMCKPUAGCPUCTRLCAL;           /*!< 0x00030168 N/A */
  __IOM uint32_t TXIDACPUCTRL_TXIDACPUCTRLBLE;  /*!< 0x0003016C N/A */
  __IOM uint32_t TXLOPUCTRL_TXLOPUCTRLBLE;      /*!< 0x00030170 N/A */
  __IOM uint32_t AGCCTRL3;                      /*!< 0x00030174 N/A */
  __IOM uint32_t CLIPPINGDET;                   /*!< 0x00030178 N/A */
  __IOM uint32_t ANALOGGAINLMT;                 /*!< 0x0003017C N/A */
  __IOM uint32_t DCOFFESTCTRL1_0;               /*!< 0x00030180 N/A */
  __IOM uint32_t DCOFFESTCTRL3_2;               /*!< 0x00030184 N/A */
  __IOM uint32_t DCOFFESTCTRL4;                 /*!< 0x00030188 N/A */
  __IOM uint32_t DCOFFESTCTRL5_HPFEQSWITCH;     /*!< 0x0003018C N/A */
   __IM uint32_t RSSIDCSTATUS_RSSIMINMAXRO;     /*!< 0x00030190 N/A */
  __IOM uint32_t SQUELCHCTRL_ADJFCCTRL;         /*!< 0x00030194 N/A */
  __IOM uint32_t LOOPCOEFFCTRL1_0;              /*!< 0x00030198 N/A */
  __IOM uint32_t LOOPCOEFFCTRL3_2;              /*!< 0x0003019C N/A */
  __IOM uint32_t SYNCCTRL;                      /*!< 0x000301A0 N/A */
  __IOM uint32_t IFFREQ;                        /*!< 0x000301A4 N/A */
  __IOM uint32_t AGCOVR;                        /*!< 0x000301A8 N/A */
  __IOM uint32_t AGCCTRL0_AGCCTRL0BLE;          /*!< 0x000301AC N/A */
  __IOM uint32_t AGCCTRL1_AGCCTRL1BLE;          /*!< 0x000301B0 N/A */
   __IM uint32_t AGCSTATUS_AGCSTATUS2RO;        /*!< 0x000301B4 N/A */
  __IOM uint32_t TSSICTRL;                      /*!< 0x000301B8 N/A */
  __IOM uint32_t TSSISTATUSRO;                  /*!< 0x000301BC N/A */
  __IOM uint32_t TESTCTRL_TESTCTRL2;            /*!< 0x000301C0 N/A */
  __IOM uint32_t PAVCTRLCTRL_AGCPUCTRLBLE;      /*!< 0x000301C4 N/A */
  __IOM uint32_t TXPUCTRL_TXPUCTRLBLE;          /*!< 0x000301C8 N/A */
  __IOM uint32_t RXPUCTRL_RXPUCTRLBLE;          /*!< 0x000301CC N/A */
  __IOM uint32_t SYNTHPUCTRL_SYNTHPUCTRLBLE;    /*!< 0x000301D0 N/A */
  __IOM uint32_t PAPUCTRL_PAPUCTRLBLE;          /*!< 0x000301D4 N/A */
  __IOM uint32_t PARAMPCTRL_PARAMPCTRLBLE;      /*!< 0x000301D8 N/A */
  __IOM uint32_t VCOLOPUCTRL_VCOLOPUCTRLBLE;    /*!< 0x000301DC N/A */
  __IOM uint32_t DSADCPUCTRL_DSADCPUCTRLBLE;    /*!< 0x000301E0 N/A */
  __IOM uint32_t TRPUCTRL_TRPUCTRLBLE;          /*!< 0x000301E4 N/A */
  __IOM uint32_t TSSIPUCTRL_TSSIPUCTRLBLE;      /*!< 0x000301E8 N/A */
  __IOM uint32_t VCOBGPUCTRL_VCOBGPUCTRLBLE;    /*!< 0x000301EC N/A */
  __IOM uint32_t CLKCTRL;                       /*!< 0x000301F0 N/A */
  __IOM uint32_t MODCTRL1_0;                    /*!< 0x000301F4 N/A */
  __IOM uint32_t DEMODCTRL_BTMODEMSPARE0;       /*!< 0x000301F8 N/A */
  __IOM uint32_t MODREGTD_FSKAMPSEL;            /*!< 0x000301FC N/A */
  __IOM uint32_t LE2CTRL0_SYNCTHRESHTWOLE2;     /*!< 0x00030200 N/A */
  __IOM uint32_t RXBLOCKSELLE2_SYNCCTRLLE2;     /*!< 0x00030204 N/A */
  __IOM uint32_t AGCCTRL1_0LE2;                 /*!< 0x00030208 N/A */
  __IOM uint32_t FASTAGCCTRL1_0;                /*!< 0x0003020C N/A */
  __IOM uint32_t FASTAGCCTRL3_2;                /*!< 0x00030210 N/A */
  __IOM uint32_t ANALOGGAINLMTTBL2_1;           /*!< 0x00030214 N/A */
  __IOM uint32_t ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK; /*!< 0x00030218 N/A */
  __IOM uint32_t ANALOGSATDETCTRL_SATDETTIMER;  /*!< 0x0003021C N/A */
  __IOM uint32_t LEMLSE2_1;                     /*!< 0x00030220 N/A */
  __IOM uint32_t LEMLSE4_3;                     /*!< 0x00030224 N/A */
  __IOM uint32_t LEMLSE6_5;                     /*!< 0x00030228 N/A */
  __IOM uint32_t LEMLSE8_7;                     /*!< 0x0003022C N/A */
  __IOM uint32_t LEMLSE10_9;                    /*!< 0x00030230 N/A */
  __IOM uint32_t LNARSSIRAMAD;                  /*!< 0x00030234 N/A */
  __IOM uint32_t LNARSSIRAMD;                   /*!< 0x00030238 N/A */
  __IOM uint32_t LNARSSIENABLE;                 /*!< 0x0003023C N/A */
  __IOM uint32_t LNARSSIAVERAGE_LNARSSICOMP0;   /*!< 0x00030240 N/A */
   __IM uint32_t LNARSSICOMP2_1RO;              /*!< 0x00030244 N/A */
   __IM uint32_t LNARSSICOMP4_3RO;              /*!< 0x00030248 N/A */
  __IOM uint32_t RXPYLDWEAKSYMBOLRDIDX;         /*!< 0x0003024C N/A */
  __IOM uint32_t RXPYLDWEAKSYMBOLPOSRO;         /*!< 0x00030250 N/A */
  __IOM uint32_t RXBLOCKSELOVR;                 /*!< 0x00030254 N/A */
  __IOM uint32_t TXDIRECTMODHGFSK12;            /*!< 0x00030258 N/A */
  __IOM uint32_t TXDIRECTMODHGFSK11_10;         /*!< 0x0003025C N/A */
  __IOM uint32_t TXDIRECTMODHGFSK9_8;           /*!< 0x00030260 N/A */
  __IOM uint32_t TXDIRECTMODHGFSK7_6;           /*!< 0x00030264 N/A */
  __IOM uint32_t TXDIRECTMODHGFSK5_4;           /*!< 0x00030268 N/A */
  __IOM uint32_t TXDIRECTMODHGFSK3_2;           /*!< 0x0003026C N/A */
  __IOM uint32_t TXDIRECTMODHGFSK1_0;           /*!< 0x00030270 N/A */
  __IOM uint32_t RXINITANGLERO;                 /*!< 0x00030274 N/A */
  __IOM uint32_t OVRSYNC1_0;                    /*!< 0x00030278 N/A */
  __IOM uint32_t OVRSYNC3_2;                    /*!< 0x0003027C N/A */
  __IOM uint32_t LELRDEMODCTRL;                 /*!< 0x00030280 N/A */
  __IOM uint32_t LELRSYNCGAINCTRL2_1;           /*!< 0x00030284 N/A */
  __IOM uint32_t LELRDEMODCOEF1_0;              /*!< 0x00030288 N/A */
  __IOM uint32_t LELRDEMODCOEF3_2;              /*!< 0x0003028C N/A */
  __IOM uint32_t LELRDEMODCOEF5_4;              /*!< 0x00030290 N/A */
  __IOM uint32_t LELRDEMODCOEF7_6;              /*!< 0x00030294 N/A */
  __IOM uint32_t LELRDEMODCOEF9_8;              /*!< 0x00030298 N/A */
  __IOM uint32_t LELRDEMODCOEF11_10;            /*!< 0x0003029C N/A */
  __IOM uint32_t LELRDEMODCOEF13_12;            /*!< 0x000302A0 N/A */
  __IOM uint32_t LELRDEMODCOEF15_14;            /*!< 0x000302A4 N/A */
  __IOM uint32_t LELRDEMODCOEF17_16;            /*!< 0x000302A8 N/A */
  __IOM uint32_t LELRSYNCGAIN_LELRDEMODREFPH0;  /*!< 0x000302AC N/A */
  __IOM uint32_t LELRDEMODREFPH2_1;             /*!< 0x000302B0 N/A */
  __IOM uint32_t LELRDEMODREG1_0;               /*!< 0x000302B4 N/A */
  __IOM uint32_t LELRDEMODREG3_2;               /*!< 0x000302B8 N/A */
  __IOM uint32_t LELRDEMODREG5_4;               /*!< 0x000302BC N/A */
  __IOM uint32_t LELRDECODREG1_0;               /*!< 0x000302C0 N/A */
  __IOM uint32_t LELRDECODREG3_2;               /*!< 0x000302C4 N/A */
  __IOM uint32_t LELRDECODSPARE_LELRCTRLSPARE;  /*!< 0x000302C8 N/A */
  __IOM uint32_t LELRCTRLREG1_LELRCTRLREG;      /*!< 0x000302CC N/A */
  __IOM uint32_t LELRNUMDIFFCORCTRL_LELRDEMODSPARE; /*!< 0x000302D0 N/A */
  __IOM uint32_t LELRSYNCCTRL_LELRSYNCSPARE;    /*!< 0x000302D4 N/A */
  __IOM uint32_t LELRCTRLADDR;                  /*!< 0x000302D8 N/A */
  __IOM uint32_t LELRDEMODCADDR0_1;             /*!< 0x000302DC N/A */
  __IOM uint32_t LELRDEMODCADDR2_3;             /*!< 0x000302E0 N/A */
  __IOM uint32_t LELRADDRRO;                    /*!< 0x000302E4 N/A */
  __IOM uint32_t LELRAGCCTRL_LELRDEBUGREG2;     /*!< 0x000302E8 N/A */
  __IOM uint32_t LELRSYNCTRESH2_LELRSYNCREG;    /*!< 0x000302EC N/A */
  __IOM uint32_t LELRSYNCTRESH1_0;              /*!< 0x000302F0 N/A */
   __IM uint32_t LELRSTATUSRO;                  /*!< 0x000302F4 N/A */
   __IM uint32_t LELRDEBUGREG1_0RO;             /*!< 0x000302F8 N/A */
  __IOM uint32_t LELRAGCCTRL3_2;                /*!< 0x000302FC N/A */
   __IM uint32_t RESERVED33[2];
  __IOM uint32_t AGCCTRL5_4;                    /*!< 0x00030308 N/A */
  __IOM uint32_t AGCCTRL2;                      /*!< 0x0003030C N/A */
  __IOM uint32_t TXRAFRACBASE1_0;               /*!< 0x00030310 N/A */
  __IOM uint32_t TXRFRASIG_TXRAFRACSHIFT0;      /*!< 0x00030314 N/A */
  __IOM uint32_t RXTXCTRLBLE_TXCTRL0;           /*!< 0x00030318 N/A */
  __IOM uint32_t TXEQUCTRL1_0;                  /*!< 0x0003031C N/A */
  __IOM uint32_t TXEQUCTRL3_2;                  /*!< 0x00030320 N/A */
  __IOM uint32_t TXEQUCTRL4;                    /*!< 0x00030324 N/A */
   __IM uint32_t RXSTATUS0_RXRAFRACRO;          /*!< 0x00030328 N/A */
  __IOM uint32_t RXRAFRACBASE1_0;               /*!< 0x0003032C N/A */
  __IOM uint32_t RXRAFRACSHIFT1_0;              /*!< 0x00030330 N/A */
  __IOM uint32_t SPURCANCEL_RXCTRL0;            /*!< 0x00030334 N/A */
  __IOM uint32_t RXCORDICBASEHI_LO;             /*!< 0x00030338 N/A */
  __IOM uint32_t BISTCTRL1_0;                   /*!< 0x0003033C N/A */
  __IOM uint32_t BISTSTATUSRO;                  /*!< 0x00030340 N/A */
   __IM uint32_t REVISIONRO;                    /*!< 0x00030344 N/A */
  __IOM uint32_t WRSSICTRL1_0;                  /*!< 0x00030348 N/A */
  __IOM uint32_t WRSSICTRL3_2;                  /*!< 0x0003034C N/A */
  __IOM uint32_t WRSSICTRL5_4;                  /*!< 0x00030350 N/A */
  __IOM uint32_t WRSSISTATUSRO;                 /*!< 0x00030354 N/A */
  __IOM uint32_t HPFCTRL1_0;                    /*!< 0x00030358 N/A */
  __IOM uint32_t AGCCTRL8_6;                    /*!< 0x0003035C N/A */
  __IOM uint32_t AGCCTRL9_7;                    /*!< 0x00030360 N/A */
  __IOM uint32_t MAGEQULOW1_0;                  /*!< 0x00030364 N/A */
  __IOM uint32_t MAGEQULOW3_2;                  /*!< 0x00030368 N/A */
  __IOM uint32_t MAGEQULOW5_4;                  /*!< 0x0003036C N/A */
  __IOM uint32_t MAGEQULOW7_6;                  /*!< 0x00030370 N/A */
  __IOM uint32_t MAGEQUHI1_0;                   /*!< 0x00030374 N/A */
  __IOM uint32_t MAGEQUHI3_2;                   /*!< 0x00030378 N/A */
  __IOM uint32_t MAGEQUHI5_4;                   /*!< 0x0003037C N/A */
  __IOM uint32_t MAGEQUHI7_6;                   /*!< 0x00030380 N/A */
  __IOM uint32_t GDEQUA2_1;                     /*!< 0x00030384 N/A */
  __IOM uint32_t SPURCHSEL1_0;                  /*!< 0x00030388 N/A */
  __IOM uint32_t SPURCHSEL3_2;                  /*!< 0x0003038C N/A */
  __IOM uint32_t SPURESTCTRL1_0;                /*!< 0x00030390 N/A */
  __IOM uint32_t SPURFREQ0_SPURFREQERR0;        /*!< 0x00030394 N/A */
  __IOM uint32_t SPURFREQ1_SPURFREQERR1;        /*!< 0x00030398 N/A */
  __IOM uint32_t SPURFREQ2_SPURFREQERR2;        /*!< 0x0003039C N/A */
  __IOM uint32_t SPURFREQ3_SPURFREQERR3;        /*!< 0x000303A0 N/A */
  __IOM uint32_t SPURFREQ4_SPURFREQERR4;        /*!< 0x000303A4 N/A */
  __IOM uint32_t SPURFREQ5_SPURFREQERR5;        /*!< 0x000303A8 N/A */
  __IOM uint32_t SPURFREQ6_SPURFREQERR6;        /*!< 0x000303AC N/A */
  __IOM uint32_t SPURFREQ7_SPURFREQERR7;        /*!< 0x000303B0 N/A */
  __IOM uint32_t MODEMCFG;                      /*!< 0x000303B4 N/A */
  __IOM uint32_t ADCCTRL;                       /*!< 0x000303B8 N/A */
  __IOM uint32_t LNA1_GAINSET1_0;               /*!< 0x000303BC N/A */
  __IOM uint32_t CK400PUCTRLRX_CK400PUCTRLRXBLE; /*!< 0x000303C0 N/A */
  __IOM uint32_t CK400PUCTRLTX_CK400PUCTRLTXBLE; /*!< 0x000303C4 N/A */
  __IOM uint32_t RXBLOCKSELBLE_SYNCCTRLBLE;     /*!< 0x000303C8 N/A */
   __IM uint32_t PLLVALZSYNCRO;                 /*!< 0x000303CC N/A */
  __IOM uint32_t MABECCTRL;                     /*!< 0x000303D0 N/A */
  __IOM uint32_t MABECPHMAGAVGRO;               /*!< 0x000303D4 N/A */
  __IOM uint32_t MABECPHAVGRO;                  /*!< 0x000303D8 N/A */
  __IOM uint32_t MABECMAGAVGACCUM1_0RO;         /*!< 0x000303DC N/A */
  __IOM uint32_t MABECMAG2AVGACCUM1_0RO;        /*!< 0x000303E0 N/A */
  __IOM uint32_t MABECSYMBOLCNTRO;              /*!< 0x000303E4 N/A */
  __IOM uint32_t MABECRWSPARE_MABEC0;           /*!< 0x000303E8 N/A */
  __IOM uint32_t MABECRSPARERO;                 /*!< 0x000303EC N/A */
   __IM uint32_t MABECMAGFILT_FILTMAGRO;        /*!< 0x000303F0 N/A */
  __IOM uint32_t BTAGCRAMAD;                    /*!< 0x000303F4 N/A */
  __IOM uint32_t BTAGCRAMBO;                    /*!< 0x000303F8 N/A */
  __IOM uint32_t BTAGCRAMD;                     /*!< 0x000303FC N/A */
   __IM uint32_t RESERVED34[2];
  __IOM uint32_t BT_WRSSIRAMAD;                 /*!< 0x00030408 N/A */
  __IOM uint32_t BT_WRSSIRAMBO;                 /*!< 0x0003040C N/A */
  __IOM uint32_t BT_WRSSIRAMD;                  /*!< 0x00030410 N/A */
  __IOM uint32_t GAINOVR0_1;                    /*!< 0x00030414 N/A */
  __IOM uint32_t TXDEBUG;                       /*!< 0x00030418 N/A */
  __IOM uint32_t TXRXRABUFTRK_TXRXRASIG;        /*!< 0x0003041C N/A */
  __IOM uint32_t RXBLKRSSITARGET_DIGGAINLMT;    /*!< 0x00030420 N/A */
  __IOM uint32_t BT_AGCRAM1AD;                  /*!< 0x00030424 N/A */
  __IOM uint32_t BT_AGCRAM1BO;                  /*!< 0x00030428 N/A */
  __IOM uint32_t BT_AGCRAM1D;                   /*!< 0x0003042C N/A */
  __IOM uint32_t RXRFRASIG;                     /*!< 0x00030430 N/A */
  __IOM uint32_t MODEMSPARE1_0;                 /*!< 0x00030434 N/A */
  __IOM uint32_t SATDETTHRESH_SATDETTHRESH1;    /*!< 0x00030438 N/A */
  __IOM uint32_t TXDIRECTMODFREQADJ0;           /*!< 0x0003043C N/A */
  __IOM uint32_t TXDIRECTMODFREQADJ2_1;         /*!< 0x00030440 N/A */
  __IOM uint32_t TXDIRECTMODSET0BIQUAD2DEN2_1;  /*!< 0x00030444 N/A */
  __IOM uint32_t TXDIRECTMODSET0BIQUAD2NUM2_1;  /*!< 0x00030448 N/A */
  __IOM uint32_t TXDIRECTMODSET0BIQUAD1DEN2_1;  /*!< 0x0003044C N/A */
  __IOM uint32_t TXDIRECTMODSET0BIQUAD1NUM2_1;  /*!< 0x00030450 N/A */
  __IOM uint32_t TXDIRECTMODSET1BIQUAD2DEN2_1;  /*!< 0x00030454 N/A */
  __IOM uint32_t TXDIRECTMODSET1BIQUAD2NUM2_1;  /*!< 0x00030458 N/A */
  __IOM uint32_t TXDIRECTMODSET1BIQUAD1DEN2_1;  /*!< 0x0003045C N/A */
  __IOM uint32_t TXDIRECTMODSET1BIQUAD1NUM2_1;  /*!< 0x00030460 N/A */
  __IOM uint32_t AOAESTTXANTOFFSET_AOAESTEN;    /*!< 0x00030464 N/A */
  __IOM uint32_t AOAESTMEMWROFFSET_AOAESTSYNCDELAY; /*!< 0x00030468 N/A */
  __IOM uint32_t AOAESTDELAYDSRATE_AOAESTRDADDR; /*!< 0x0003046C N/A */
  __IOM uint32_t AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1; /*!< 0x00030470 N/A */
  __IOM uint32_t AOAESTRXSUPP_AOAESTTXSUPP;     /*!< 0x00030474 N/A */
  __IOM uint32_t AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL; /*!< 0x00030478 N/A */
   __IM uint32_t AOAESTSWRAMRBK_AOAESTANTRBKRO; /*!< 0x0003047C N/A */
  __IOM uint32_t AOAESTANTLASTLUT_AOAESTCLKFORCE; /*!< 0x00030480 N/A */
   __IM uint32_t AOAESTQOUT_AOAESTIOUTRO;       /*!< 0x00030484 N/A */
   __IM uint32_t AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO; /*!< 0x00030488 N/A */
  __IOM uint32_t AOAIQDATARAMOFFSET;            /*!< 0x0003048C N/A */
  __IOM uint32_t AOAESTDMADATARO;               /*!< 0x00030490 N/A */
  __IOM uint32_t AOASWREG0;                     /*!< 0x00030494 N/A */
  __IOM uint32_t AOASWREG1;                     /*!< 0x00030498 N/A */
  __IOM uint32_t AOASWREG2;                     /*!< 0x0003049C N/A */
  __IOM uint32_t AOASWREG3;                     /*!< 0x000304A0 N/A */
  __IOM uint32_t AOASWREG4;                     /*!< 0x000304A4 N/A */
  __IOM uint32_t AOASWREG5;                     /*!< 0x000304A8 N/A */
  __IOM uint32_t AOASWREG6;                     /*!< 0x000304AC N/A */
  __IOM uint32_t AOASWREG7;                     /*!< 0x000304B0 N/A */
  __IOM uint32_t AOASWREG8;                     /*!< 0x000304B4 N/A */
  __IOM uint32_t AOASWREG9;                     /*!< 0x000304B8 N/A */
  __IOM uint32_t AOASWREG10;                    /*!< 0x000304BC N/A */
  __IOM uint32_t AOASWREG11;                    /*!< 0x000304C0 N/A */
  __IOM uint32_t AOASWREG12;                    /*!< 0x000304C4 N/A */
  __IOM uint32_t AOASWREG13;                    /*!< 0x000304C8 N/A */
  __IOM uint32_t AOASWREG14;                    /*!< 0x000304CC N/A */
  __IOM uint32_t AOASWREG15;                    /*!< 0x000304D0 N/A */
  __IOM uint32_t AOASWREG16;                    /*!< 0x000304D4 N/A */
  __IOM uint32_t AOASWREG17;                    /*!< 0x000304D8 N/A */
  __IOM uint32_t AOASWREG18;                    /*!< 0x000304DC N/A */
  __IOM uint32_t AOASWREG19;                    /*!< 0x000304E0 N/A */
  __IOM uint32_t AOASWRAMAD;                    /*!< 0x000304E4 N/A */
  __IOM uint32_t AOASWRAMD;                     /*!< 0x000304E8 N/A */
  __IOM uint32_t DATARAMTMPBUFCTRL;             /*!< 0x000304EC N/A */
  __IOM uint32_t TX_ST_EXTTD;                   /*!< 0x000304F0 N/A */
  __IOM uint32_t FREQDEVADJ1;                   /*!< 0x000304F4 N/A */
  __IOM uint32_t FREQDEVADJ2;                   /*!< 0x000304F8 N/A */
  __IOM uint32_t AOAIQDATARAMLIMIT;             /*!< 0x000304FC N/A */
   __IM uint32_t RESERVED35[16076];
  __IOM uint32_t BTRF_PADRVGCGFSK_0;            /*!< 0x00040030 N/A */
  __IOM uint32_t BTRF_PADRVGCGFSK_1;            /*!< 0x00040034 N/A */
  __IOM uint32_t BTRF_PADRVGCGFSK_2;            /*!< 0x00040038 N/A */
  __IOM uint32_t BTRF_PADRVGCEDR_0;             /*!< 0x0004003C N/A */
  __IOM uint32_t BTRF_PADRVGCEDR_1;             /*!< 0x00040040 N/A */
  __IOM uint32_t BTRF_PADRVGCEDR_2;             /*!< 0x00040044 N/A */
  __IOM uint32_t BTRF_REG1F;                    /*!< 0x00040048 N/A */
  __IOM uint32_t BTRF_REGD3;                    /*!< 0x0004004C N/A */
  __IOM uint32_t BTRF_REGD7;                    /*!< 0x00040050 N/A */
  __IOM uint32_t BTRF_REGDC;                    /*!< 0x00040054 N/A */
  __IOM uint32_t BTRF_XTALBBGATE;               /*!< 0x00040058 N/A */
  __IOM uint32_t BTRF_PLLCRYSTALTRIM;           /*!< 0x0004005C N/A */
  __IOM uint32_t BTRF_PADRVMXTUNE_GFSK_EDR;     /*!< 0x00040060 N/A */
  __IOM uint32_t BTRF_DYN_PA2TRIM_GFSK;         /*!< 0x00040064 N/A */
  __IOM uint32_t BTRF_DYN_PA2TRIM_EDR;          /*!< 0x00040068 N/A */
  __IOM uint32_t BTRF_RXFILADCMODE;             /*!< 0x0004006C N/A */
  __IOM uint32_t BTRF_TXFILMODEOVR;             /*!< 0x00040070 N/A */
  __IOM uint32_t BTRF_VCOCTRL;                  /*!< 0x00040074 N/A */
  __IOM uint32_t BTRF_DELAYSTARTWARM_COLD;      /*!< 0x00040078 N/A */
  __IOM uint32_t BTRF_DELAYEND_PAUSECNT;        /*!< 0x0004007C N/A */
  __IOM uint32_t BTRF_DELTAPLLVAL_XTALCOUNT;    /*!< 0x00040080 N/A */
  __IOM uint32_t BTRF_TARGETCOUNTCENTER_BASE;   /*!< 0x00040084 N/A */
  __IOM uint32_t BTRF_TARGETCOUNTCENTER_BASE_EDR; /*!< 0x00040088 N/A */
  __IOM uint32_t BTRF_NORMCOUNTLEFT_RIGHT;      /*!< 0x0004008C N/A */
  __IOM uint32_t BTRF_INITCAPTX;                /*!< 0x00040090 N/A */
  __IOM uint32_t BTRF_INITCAPRX;                /*!< 0x00040094 N/A */
  __IOM uint32_t BTRF_PMURCALPD;                /*!< 0x00040098 N/A */
  __IOM uint32_t BTRF_KVCOMISCCTRL;             /*!< 0x0004009C N/A */
  __IOM uint32_t BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART; /*!< 0x000400A0 N/A */
  __IOM uint32_t BTRF_KVCOICPCONVNOM_ICPCONVNOMOR; /*!< 0x000400A4 N/A */
  __IOM uint32_t BTRF_KVCOICPCONVNOMLE2_LE;     /*!< 0x000400A8 N/A */
  __IOM uint32_t BTRF_KVCOICPCONVNOMZB;         /*!< 0x000400AC N/A */
  __IOM uint32_t BTRF_KVCOICPADCCAL_ICPKVCOCAL; /*!< 0x000400B0 N/A */
  __IOM uint32_t BTRF_KVCOICPOR_ICPRXMODE;      /*!< 0x000400B4 N/A */
  __IOM uint32_t BTRF_RUPA_RUPST;               /*!< 0x000400B8 N/A */
  __IOM uint32_t BTRF_RMA_RUPCTS_RDTS;          /*!< 0x000400BC N/A */
  __IOM uint32_t BTRF_RUTS_RUST;                /*!< 0x000400C0 N/A */
  __IOM uint32_t BTRF_RDPA_RDPST;               /*!< 0x000400C4 N/A */
  __IOM uint32_t BTRF_KVCOCALTSSIOR;            /*!< 0x000400C8 N/A */
  __IOM uint32_t BTRF_TSSITXSLOPE_OFFSET;       /*!< 0x000400CC N/A */
  __IOM uint32_t BTRF_TSSIRXSLOPE_OFFSET;       /*!< 0x000400D0 N/A */
   __IM uint32_t BTRF_POWERCORRECTDBLINEAR;     /*!< 0x000400D4 N/A */
  __IOM uint32_t BTRF_TSSISETTLETIME_TSSIREADOFFSET; /*!< 0x000400D8 N/A */
  __IOM uint32_t BTRF_POWERRAMPPOWTARGET;       /*!< 0x000400DC N/A */
  __IOM uint32_t BTRF_KVCOVHIREGOR_VLOREGOR;    /*!< 0x000400E0 N/A */
  __IOM uint32_t BTRF_KVCOADCGREGOR_ADCOREGOR;  /*!< 0x000400E4 N/A */
  __IOM uint32_t BTRF_KVCOTSSIREGOR_TSSIOREGOR; /*!< 0x000400E8 N/A */
  __IOM uint32_t BTRF_KVCODELAYADCG_DELAYADCO;  /*!< 0x000400EC N/A */
  __IOM uint32_t BTRF_KVCODELAYWRSSI_DELAYTSSIO; /*!< 0x000400F0 N/A */
  __IOM uint32_t BTRF_KVCOCALRB;                /*!< 0x000400F4 N/A */
  __IOM uint32_t BTRF_PLLTXBASE;                /*!< 0x000400F8 N/A */
  __IOM uint32_t BTRF_PLLTXBASEEDR;             /*!< 0x000400FC N/A */
  __IOM uint32_t BTRF_PLLDELTARX_TX;            /*!< 0x00040100 N/A */
  __IOM uint32_t BTRF_PLL_VAL;                  /*!< 0x00040104 N/A */
  __IOM uint32_t BTRF_RSSI;                     /*!< 0x00040108 N/A */
  __IOM uint32_t BTRF_PWR_CNTL;                 /*!< 0x0004010C N/A */
  __IOM uint32_t BTRF_PLLRXBASE;                /*!< 0x00040110 N/A */
  __IOM uint32_t BTRF_PLLRXSLIDBASEOFFSET_HI_LO; /*!< 0x00040114 N/A */
  __IOM uint32_t BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET; /*!< 0x00040118 N/A */
  __IOM uint32_t BTRF_TXCALFREQ1TO4;            /*!< 0x0004011C N/A */
  __IOM uint32_t BTRF_TXCALFREQ5TO8;            /*!< 0x00040120 N/A */
  __IOM uint32_t BTRF_TXCALFREQ9;               /*!< 0x00040124 N/A */
   __IM uint32_t RESERVED36[6];
  __IOM uint32_t BTRF_TESTVCOCNT;               /*!< 0x00040140 N/A */
  __IOM uint32_t BTRF_CALCAPRBMODE;             /*!< 0x00040144 N/A */
  __IOM uint32_t BTRF_CALCAPRB;                 /*!< 0x00040148 N/A */
  __IOM uint32_t BTRF_CALCAP;                   /*!< 0x0004014C N/A */
  __IOM uint32_t BTRF_OFFSETTXMON;              /*!< 0x00040150 N/A */
  __IOM uint32_t BTRF_OFFSETRXMON;              /*!< 0x00040154 N/A */
  __IOM uint32_t BTRF_SLOPETXMON;               /*!< 0x00040158 N/A */
  __IOM uint32_t BTRF_SLOPERXMON;               /*!< 0x0004015C N/A */
  __IOM uint32_t BTRF_VCOOFFSETINOVR_SLOPEINOVR; /*!< 0x00040160 N/A */
  __IOM uint32_t BTRF_VCOCALFORCECAPS;          /*!< 0x00040164 N/A */
  __IOM uint32_t BTRF_VCOCALSPAREIN;            /*!< 0x00040168 N/A */
  __IOM uint32_t BTRF_PADRVGCOUT;               /*!< 0x0004016C N/A */
  __IOM uint32_t BTRF_PWRUPSPAREOVR;            /*!< 0x00040170 N/A */
  __IOM uint32_t BTRF_PUOVR1_0;                 /*!< 0x00040174 N/A */
  __IOM uint32_t BTRF_MISCOVR;                  /*!< 0x00040178 N/A */
  __IOM uint32_t BTRF_HILOINV;                  /*!< 0x0004017C N/A */
  __IOM uint32_t BTRF_REG39;                    /*!< 0x00040180 N/A */
  __IOM uint32_t BTRF_REG6A;                    /*!< 0x00040184 N/A */
   __IM uint32_t RESERVED37;
  __IOM uint32_t BTRF_BTRAMSTBY;                /*!< 0x0004018C N/A */
  __IOM uint32_t BTRF_PADRV_MX_LOBIAS;          /*!< 0x00040190 N/A */
  __IOM uint32_t BTRF_DYNSPARE0_GFSK;           /*!< 0x00040194 N/A */
  __IOM uint32_t BTRF_DYNSPARE0_EDR;            /*!< 0x00040198 N/A */
  __IOM uint32_t BTRF_MISCOVR1;                 /*!< 0x0004019C N/A */
  __IOM uint32_t BTRF_LPOCTRL;                  /*!< 0x000401A0 N/A */
   __IM uint32_t RESERVED38[152];
  __IOM uint32_t BTRF_RX_TIA_REG00;             /*!< 0x00040404 N/A */
  __IOM uint32_t BTRF_RX_TIA_REG01;             /*!< 0x00040408 N/A */
  __IOM uint32_t BTRF_RX_ADC_REG00;             /*!< 0x0004040C N/A */
  __IOM uint32_t BTRF_RTX_BG_REG00;             /*!< 0x00040410 N/A */
  __IOM uint32_t BTRF_RTX_BG_REG01;             /*!< 0x00040414 N/A */
  __IOM uint32_t BTRF_RTX_BG_REG02;             /*!< 0x00040418 N/A */
  __IOM uint32_t BTRF_RX_LNAMX_REG00;           /*!< 0x0004041C N/A */
  __IOM uint32_t BTRF_RX_SAT_DET_REG00;         /*!< 0x00040420 N/A */
  __IOM uint32_t BTRF_LO_REG00;                 /*!< 0x00040424 N/A */
  __IOM uint32_t BTRF_LPO_REG00;                /*!< 0x00040428 N/A */
  __IOM uint32_t BTRF_PA_REG00;                 /*!< 0x0004042C N/A */
  __IOM uint32_t BTRF_PGA_REG00;                /*!< 0x00040430 N/A */
  __IOM uint32_t BTRF_PLL_REG00;                /*!< 0x00040434 N/A */
  __IOM uint32_t BTRF_RX_REG00;                 /*!< 0x00040438 N/A */
  __IOM uint32_t BTRF_TEMSENS_REG00;            /*!< 0x0004043C N/A */
  __IOM uint32_t BTRF_TSSI_REG00;               /*!< 0x00040440 N/A */
  __IOM uint32_t BTRF_TX_REG00;                 /*!< 0x00040444 N/A */
  __IOM uint32_t BTRF_TXBB_REG00;               /*!< 0x00040448 N/A */
  __IOM uint32_t BTRF_VCO_REG00;                /*!< 0x0004044C N/A */
  __IOM uint32_t BTRF_VCO_REG01;                /*!< 0x00040450 N/A */
  __IOM uint32_t BTRF_VCOBG_REG00;              /*!< 0x00040454 N/A */
  __IOM uint32_t BTRF_VCOBG_REG01;              /*!< 0x00040458 N/A */
  __IOM uint32_t BTRF_VCOBG_REG02;              /*!< 0x0004045C N/A */
  __IOM uint32_t BTRF_XTAL_REG00;               /*!< 0x00040460 N/A */
  __IOM uint32_t BTRF_XTAL_REG01;               /*!< 0x00040464 N/A */
  __IOM uint32_t BTRF_XTAL_REG02;               /*!< 0x00040468 N/A */
  __IOM uint32_t BTRF_SPARE_REG00;              /*!< 0x0004046C N/A */
  __IOM uint32_t BTRF_SPARE_REG01;              /*!< 0x00040470 N/A */
  __IOM uint32_t BTRF_SPARE_REG02;              /*!< 0x00040474 N/A */
  __IOM uint32_t BTRF_SPARE_REG03;              /*!< 0x00040478 N/A */
   __IM uint32_t RESERVED39[98];
  __IOM uint32_t BTRF_RDBK_REG00;               /*!< 0x00040604 N/A */
  __IOM uint32_t BTRF_RDBK_REG01;               /*!< 0x00040608 N/A */
   __IM uint32_t BTRF_RDBK_REG02;               /*!< 0x0004060C N/A */
   __IM uint32_t BTRF_RDBK_REG03;               /*!< 0x00040610 N/A */
   __IM uint32_t RESERVED40[24187];
  __IOM uint32_t SR_PTU_STATUS0;                /*!< 0x00058000 N/A */
   __IM uint32_t RESERVED41[3];
   __IM uint32_t SR_PTU_STATUS4;                /*!< 0x00058010 N/A */
   __IM uint32_t RESERVED42[4];
  __IOM uint32_t SR_PTU_EN0;                    /*!< 0x00058024 N/A */
   __IM uint32_t RESERVED43[3];
  __IOM uint32_t SR_PTU_EN4;                    /*!< 0x00058034 N/A */
   __IM uint32_t RESERVED44[8];
  __IOM uint32_t SR_PTU_DIS4;                   /*!< 0x00058058 N/A */
  __IOM uint32_t SR_PTU_TEST0;                  /*!< 0x0005805C N/A */
  __IOM uint32_t SR_PTU_TEST1;                  /*!< 0x00058060 N/A */
  __IOM uint32_t SR_PTU_TEST2;                  /*!< 0x00058064 N/A */
  __IOM uint32_t SR_PTU_TEST3;                  /*!< 0x00058068 N/A */
  __IOM uint32_t SR_PTU_TEST4;                  /*!< 0x0005806C N/A */
   __IM uint32_t RESERVED45[7];
  __IOM uint32_t DC_PTU_HC_SEL;                 /*!< 0x0005808C N/A */
   __IM uint32_t RESERVED46[4];
  __IOM uint32_t DC_PTU_DBG_SEL;                /*!< 0x000580A0 N/A */
   __IM uint32_t RESERVED47[31];
  __IOM uint32_t UART_UMB_CTL;                  /*!< 0x00058120 N/A */
  __IOM uint32_t UART_UMB_1BYTE;                /*!< 0x00058124 N/A */
  __IOM uint32_t UART_UMB_2BYTE;                /*!< 0x00058128 N/A */
  __IOM uint32_t UART_UMB_3BYTE;                /*!< 0x0005812C N/A */
  __IOM uint32_t UART_UMB_4BYTE;                /*!< 0x00058130 N/A */
  __IOM uint32_t PTU_EXTRA_CFG;                 /*!< 0x00058134 N/A */
  __IOM uint32_t PTU_TXFIFO_DOUT;               /*!< 0x00058138 N/A */
   __IM uint32_t RESERVED48[945];
  __IOM uint32_t DC_PTU_UART_DHBR;              /*!< 0x00059000 N/A */
  __IOM uint32_t DC_PTU_UART_DLBR;              /*!< 0x00059004 N/A */
  __IOM uint32_t DC_PTU_UART_AB0;               /*!< 0x00059008 N/A */
   __IM uint32_t RESERVED49;
  __IOM uint32_t DC_PTU_UART_FCR;               /*!< 0x00059010 N/A */
  __IOM uint32_t DC_PTU_UART_AB1;               /*!< 0x00059014 N/A */
   __IM uint32_t RESERVED50;
  __IOM uint32_t DC_PTU_UART_LCR;               /*!< 0x0005901C N/A */
  __IOM uint32_t DC_PTU_UART_MCR;               /*!< 0x00059020 N/A */
  __IOM uint32_t DC_PTU_UART_LSR;               /*!< 0x00059024 N/A */
  __IOM uint32_t DC_PTU_UART_MSR;               /*!< 0x00059028 N/A */
  __IOM uint32_t DC_PTU_UART_RFL;               /*!< 0x0005902C N/A */
  __IOM uint32_t DC_PTU_UART_TFL;               /*!< 0x00059030 N/A */
  __IOM uint32_t DC_PTU_UART_RFC;               /*!< 0x00059034 N/A */
  __IOM uint32_t DC_PTU_UART_ESC;               /*!< 0x00059038 N/A */
   __IM uint32_t RESERVED51[10];
  __IOM uint32_t DC_PTU_UART_EXTRA_CTRL;        /*!< 0x00059064 N/A */
  __IOM uint32_t DC_PTU_UART_TX_FIFO_LEVEL;     /*!< 0x00059068 N/A */
  __IOM uint32_t DC_PTU_UART_RX_FIFO_LEVEL;     /*!< 0x0005906C N/A */
} BTSS_FWONLY_Type;                             /*!< Size = 364656 (0x59070) */

/**
  * \brief N/A (BTSS_SECURE)
  */
typedef struct {
  __IOM uint32_t WDOGLOAD;                      /*!< 0x00000000 N/A */
  __IOM uint32_t WDOGVALUE;                     /*!< 0x00000004 N/A */
  __IOM uint32_t WDOGCONTROL;                   /*!< 0x00000008 N/A */
  __IOM uint32_t WDOGINTCLR;                    /*!< 0x0000000C N/A */
  __IOM uint32_t WDOGRIS;                       /*!< 0x00000010 N/A */
  __IOM uint32_t WDOGMIS;                       /*!< 0x00000014 N/A */
   __IM uint32_t RESERVED[762];
  __IOM uint32_t WDOGLOCK;                      /*!< 0x00000C00 N/A */
   __IM uint32_t RESERVED1[191];
  __IOM uint32_t WDOGITCR;                      /*!< 0x00000F00 N/A */
   __OM uint32_t WDOGITOP;                      /*!< 0x00000F04 N/A */
   __IM uint32_t RESERVED2[54];
  __IOM uint32_t WDOGPERIPHID0;                 /*!< 0x00000FE0 N/A */
  __IOM uint32_t WDOGPERIPHID1;                 /*!< 0x00000FE4 N/A */
  __IOM uint32_t WDOGPERIPHID2;                 /*!< 0x00000FE8 N/A */
  __IOM uint32_t WDOGPERIPHID3;                 /*!< 0x00000FEC N/A */
  __IOM uint32_t WDOGPCELLID0;                  /*!< 0x00000FF0 N/A */
  __IOM uint32_t WDOGPCELLID1;                  /*!< 0x00000FF4 N/A */
  __IOM uint32_t WDOGPCELLID2;                  /*!< 0x00000FF8 N/A */
  __IOM uint32_t WDOGPCELLID3;                  /*!< 0x00000FFC N/A */
   __IM uint32_t RESERVED3[15360];
  __IOM uint32_t SR_CLK_STATUS;                 /*!< 0x00010000 N/A */
  __IOM uint32_t SR_PMU_STATUS;                 /*!< 0x00010004 N/A */
  __IOM uint32_t SR_PMU_EN;                     /*!< 0x00010008 N/A */
  __IOM uint32_t CR_MSTR_SLEEP_SEL;             /*!< 0x0001000C N/A */
  __IOM uint32_t CR_SLEEP_EN;                   /*!< 0x00010010 N/A */
   __IM uint32_t RESERVED4[17];
  __IOM uint32_t CR_CLK_DIV_SEL;                /*!< 0x00010058 N/A */
  __IOM uint32_t CR_CLK_SRC_SEL;                /*!< 0x0001005C N/A */
  __IOM uint32_t CR_CLK_SWITCH;                 /*!< 0x00010060 N/A */
  __IOM uint32_t CR_XTAL_LPO_DIV;               /*!< 0x00010064 N/A */
  __IOM uint32_t CR_XTAL_1M_INT;                /*!< 0x00010068 N/A */
  __IOM uint32_t CR_XTAL_1M_FRAC;               /*!< 0x0001006C N/A */
   __IM uint32_t RESERVED5[7];
  __IOM uint32_t CR_TPORT_CLK_SEL;              /*!< 0x0001008C N/A */
   __IM uint32_t RESERVED6;
  __IOM uint32_t CR_DAP_CLK_SEL;                /*!< 0x00010094 N/A */
  __IOM uint32_t CR_GCI_CLK_SEL;                /*!< 0x00010098 N/A */
   __IM uint32_t RESERVED7;
   __IM uint32_t CR_PTU_CLK_EN;                 /*!< 0x000100A0 N/A */
  __IOM uint32_t CR_BPL_UPI_GATE_CTL;           /*!< 0x000100A4 N/A */
   __IM uint32_t RESERVED8;
  __IOM uint32_t CR_PTU_CLK_GATE_ON;            /*!< 0x000100AC N/A */
  __IOM uint32_t CR_PTU_CLK_GATE_OFF;           /*!< 0x000100B0 N/A */
  __IOM uint32_t CR_MTU_CLK_EN;                 /*!< 0x000100B4 N/A */
  __IOM uint32_t CR_AES_CLK_CFG;                /*!< 0x000100B8 N/A */
   __IM uint32_t RESERVED9[26];
  __IOM uint32_t CR_BT_N_DIV;                   /*!< 0x00010124 N/A */
  __IOM uint32_t CR_BT_M_DIV;                   /*!< 0x00010128 N/A */
  __IOM uint32_t CR_BT_DIV_EN;                  /*!< 0x0001012C N/A */
  __IOM uint32_t CR_BT_DIV_UPDATE;              /*!< 0x00010130 N/A */
   __IM uint32_t RESERVED10[7];
   __IM uint32_t XTAL_STRAP;                    /*!< 0x00010150 N/A */
  __IOM uint32_t COEX_RST_CTL;                  /*!< 0x00010154 N/A */
   __IM uint32_t RESERVED11[11];
  __IOM uint32_t SRAM_CLK_GATE_OFF;             /*!< 0x00010184 N/A */
  __IOM uint32_t DMAC_CLK_EN;                   /*!< 0x00010188 N/A */
  __IOM uint32_t PTU_TOP_CLK_EN;                /*!< 0x0001018C N/A */
   __IM uint32_t RESERVED12[12];
  __IOM uint32_t SR_XTAL_READY_STATUS;          /*!< 0x000101C0 N/A */
  __IOM uint32_t SR_XTAL_READY_INT_EN;          /*!< 0x000101C4 N/A */
   __IM uint32_t RESERVED13[6];
  __IOM uint32_t CR_MEM_CTL;                    /*!< 0x000101E0 N/A */
   __IM uint32_t RESERVED14[47];
   __OM uint32_t CR_PULSE_RESET;                /*!< 0x000102A0 N/A */
   __OM uint32_t CR_PULSE_RESET_PERI;           /*!< 0x000102A4 N/A */
   __IM uint32_t RESERVED15;
  __IOM uint32_t CR_LEVEL_RESET;                /*!< 0x000102AC N/A */
  __IOM uint32_t CR_LEVEL_RESET_PERI;           /*!< 0x000102B0 N/A */
   __IM uint32_t RESERVED16[7];
  __IOM uint32_t CR_WAKE_INT_EN;                /*!< 0x000102D0 N/A */
   __IM uint32_t RESERVED17[83];
   __IM uint32_t CPU_INT_RAW_0;                 /*!< 0x00010420 N/A */
   __IM uint32_t CPU_INT_RAW_1;                 /*!< 0x00010424 N/A */
   __IM uint32_t CPU_INT_RAW_2;                 /*!< 0x00010428 N/A */
   __IM uint32_t CPU_INT_RAW_3;                 /*!< 0x0001042C N/A */
   __IM uint32_t CPU_INT_RAW_4;                 /*!< 0x00010430 N/A */
   __IM uint32_t CPU_INT_RAW_5;                 /*!< 0x00010434 N/A */
   __IM uint32_t CPU_INT_RAW_6;                 /*!< 0x00010438 N/A */
  __IOM uint32_t CPU_INT_RAW_7;                 /*!< 0x0001043C N/A */
   __IM uint32_t RESERVED18[688];
  __IOM uint32_t SEC_CFG_FW_LOCK;               /*!< 0x00010F00 N/A */
  __IOM uint32_t BT_SCH_RAM_INTF;               /*!< 0x00010F04 N/A */
  __IOM uint32_t MCUSS_SEC_CTRL;                /*!< 0x00010F08 N/A */
  __IOM uint32_t MXIPC_SELF_TEST;               /*!< 0x00010F0C N/A */
  __IOM uint32_t WDOG_AUTO_HALT;                /*!< 0x00010F10 N/A */
  __IOM uint32_t CLOCK_GATING_DISABLE;          /*!< 0x00010F14 N/A */
   __IM uint32_t RESERVED19[26];
  __IOM uint32_t ROM_MPC_R0_BASE;               /*!< 0x00010F80 N/A */
  __IOM uint32_t ROM_MPC_R0_LAST;               /*!< 0x00010F84 N/A */
  __IOM uint32_t ROM_MPC_R1_BASE;               /*!< 0x00010F88 N/A */
  __IOM uint32_t ROM_MPC_R1_LAST;               /*!< 0x00010F8C N/A */
  __IOM uint32_t ROM_MPC_R2_BASE;               /*!< 0x00010F90 N/A */
  __IOM uint32_t ROM_MPC_R2_LAST;               /*!< 0x00010F94 N/A */
  __IOM uint32_t PRC_MPC_R0_BASE;               /*!< 0x00010F98 N/A */
  __IOM uint32_t PRC_MPC_R0_LAST;               /*!< 0x00010F9C N/A */
  __IOM uint32_t PRC_MPC_R1_BASE;               /*!< 0x00010FA0 N/A */
  __IOM uint32_t PRC_MPC_R1_LAST;               /*!< 0x00010FA4 N/A */
  __IOM uint32_t ROM_MPC_ERR_STATUS;            /*!< 0x00010FA8 N/A */
  __IOM uint32_t PRC_MPC_ERR_STATUS;            /*!< 0x00010FAC N/A */
  __IOM uint32_t PRIVILEGED_SLV_EN;             /*!< 0x00010FB0 N/A */
   __IM uint32_t RESERVED20[3];
  __IOM uint32_t BTSS_KEY1_P0;                  /*!< 0x00010FC0 N/A */
  __IOM uint32_t BTSS_KEY1_P1;                  /*!< 0x00010FC4 N/A */
  __IOM uint32_t BTSS_KEY1_P2;                  /*!< 0x00010FC8 N/A */
  __IOM uint32_t BTSS_KEY1_P3;                  /*!< 0x00010FCC N/A */
  __IOM uint32_t BTSS_KEY2_P0;                  /*!< 0x00010FD0 N/A */
  __IOM uint32_t BTSS_KEY2_P1;                  /*!< 0x00010FD4 N/A */
  __IOM uint32_t BTSS_KEY2_P2;                  /*!< 0x00010FD8 N/A */
  __IOM uint32_t BTSS_KEY2_P3;                  /*!< 0x00010FDC N/A */
   __IM uint32_t RESERVED21[4];
  __IOM uint32_t SEC_CFG_SPARE_0;               /*!< 0x00010FF0 N/A */
  __IOM uint32_t SEC_CFG_SPARE_1;               /*!< 0x00010FF4 N/A */
   __IM uint32_t RESERVED22[15362];
  __IOM uint32_t PRC_BRK_OUT0_ADR;              /*!< 0x00020000 N/A */
  __IOM uint32_t PRC_BRK_OUT1_ADR;              /*!< 0x00020004 N/A */
  __IOM uint32_t PRC_BRK_OUT2_ADR;              /*!< 0x00020008 N/A */
  __IOM uint32_t PRC_BRK_OUT3_ADR;              /*!< 0x0002000C N/A */
  __IOM uint32_t PRC_BRK_OUT4_ADR;              /*!< 0x00020010 N/A */
  __IOM uint32_t PRC_BRK_OUT5_ADR;              /*!< 0x00020014 N/A */
  __IOM uint32_t PRC_BRK_OUT6_ADR;              /*!< 0x00020018 N/A */
  __IOM uint32_t PRC_BRK_OUT7_ADR;              /*!< 0x0002001C N/A */
  __IOM uint32_t PRC_BRK_OUT8_ADR;              /*!< 0x00020020 N/A */
  __IOM uint32_t PRC_BRK_OUT9_ADR;              /*!< 0x00020024 N/A */
  __IOM uint32_t PRC_BRK_OUTA_ADR;              /*!< 0x00020028 N/A */
  __IOM uint32_t PRC_BRK_OUTB_ADR;              /*!< 0x0002002C N/A */
  __IOM uint32_t PRC_BRK_OUTC_ADR;              /*!< 0x00020030 N/A */
  __IOM uint32_t PRC_BRK_OUTD_ADR;              /*!< 0x00020034 N/A */
  __IOM uint32_t PRC_BRK_OUTE_ADR;              /*!< 0x00020038 N/A */
  __IOM uint32_t PRC_BRK_OUTF_ADR;              /*!< 0x0002003C N/A */
  __IOM uint32_t PRC_BRK_OUT10_ADR;             /*!< 0x00020040 N/A */
  __IOM uint32_t PRC_BRK_OUT11_ADR;             /*!< 0x00020044 N/A */
  __IOM uint32_t PRC_BRK_OUT12_ADR;             /*!< 0x00020048 N/A */
  __IOM uint32_t PRC_BRK_OUT13_ADR;             /*!< 0x0002004C N/A */
  __IOM uint32_t PRC_BRK_OUT14_ADR;             /*!< 0x00020050 N/A */
  __IOM uint32_t PRC_BRK_OUT15_ADR;             /*!< 0x00020054 N/A */
  __IOM uint32_t PRC_BRK_OUT16_ADR;             /*!< 0x00020058 N/A */
  __IOM uint32_t PRC_BRK_OUT17_ADR;             /*!< 0x0002005C N/A */
  __IOM uint32_t PRC_BRK_OUT18_ADR;             /*!< 0x00020060 N/A */
  __IOM uint32_t PRC_BRK_OUT19_ADR;             /*!< 0x00020064 N/A */
  __IOM uint32_t PRC_BRK_OUT1A_ADR;             /*!< 0x00020068 N/A */
  __IOM uint32_t PRC_BRK_OUT1B_ADR;             /*!< 0x0002006C N/A */
  __IOM uint32_t PRC_BRK_OUT1C_ADR;             /*!< 0x00020070 N/A */
  __IOM uint32_t PRC_BRK_OUT1D_ADR;             /*!< 0x00020074 N/A */
  __IOM uint32_t PRC_BRK_OUT1E_ADR;             /*!< 0x00020078 N/A */
  __IOM uint32_t PRC_BRK_OUT1F_ADR;             /*!< 0x0002007C N/A */
  __IOM uint32_t PRC_BRK_OUT20_ADR;             /*!< 0x00020080 N/A */
  __IOM uint32_t PRC_BRK_OUT21_ADR;             /*!< 0x00020084 N/A */
  __IOM uint32_t PRC_BRK_OUT22_ADR;             /*!< 0x00020088 N/A */
  __IOM uint32_t PRC_BRK_OUT23_ADR;             /*!< 0x0002008C N/A */
  __IOM uint32_t PRC_BRK_OUT24_ADR;             /*!< 0x00020090 N/A */
  __IOM uint32_t PRC_BRK_OUT25_ADR;             /*!< 0x00020094 N/A */
  __IOM uint32_t PRC_BRK_OUT26_ADR;             /*!< 0x00020098 N/A */
  __IOM uint32_t PRC_BRK_OUT27_ADR;             /*!< 0x0002009C N/A */
  __IOM uint32_t PRC_BRK_OUT28_ADR;             /*!< 0x000200A0 N/A */
  __IOM uint32_t PRC_BRK_OUT29_ADR;             /*!< 0x000200A4 N/A */
  __IOM uint32_t PRC_BRK_OUT2A_ADR;             /*!< 0x000200A8 N/A */
  __IOM uint32_t PRC_BRK_OUT2B_ADR;             /*!< 0x000200AC N/A */
  __IOM uint32_t PRC_BRK_OUT2C_ADR;             /*!< 0x000200B0 N/A */
  __IOM uint32_t PRC_BRK_OUT2D_ADR;             /*!< 0x000200B4 N/A */
  __IOM uint32_t PRC_BRK_OUT2E_ADR;             /*!< 0x000200B8 N/A */
  __IOM uint32_t PRC_BRK_OUT2F_ADR;             /*!< 0x000200BC N/A */
  __IOM uint32_t PRC_BRK_OUT30_ADR;             /*!< 0x000200C0 N/A */
  __IOM uint32_t PRC_BRK_OUT31_ADR;             /*!< 0x000200C4 N/A */
  __IOM uint32_t PRC_BRK_OUT32_ADR;             /*!< 0x000200C8 N/A */
  __IOM uint32_t PRC_BRK_OUT33_ADR;             /*!< 0x000200CC N/A */
  __IOM uint32_t PRC_BRK_OUT34_ADR;             /*!< 0x000200D0 N/A */
  __IOM uint32_t PRC_BRK_OUT35_ADR;             /*!< 0x000200D4 N/A */
  __IOM uint32_t PRC_BRK_OUT36_ADR;             /*!< 0x000200D8 N/A */
  __IOM uint32_t PRC_BRK_OUT37_ADR;             /*!< 0x000200DC N/A */
  __IOM uint32_t PRC_BRK_OUT38_ADR;             /*!< 0x000200E0 N/A */
  __IOM uint32_t PRC_BRK_OUT39_ADR;             /*!< 0x000200E4 N/A */
  __IOM uint32_t PRC_BRK_OUT3A_ADR;             /*!< 0x000200E8 N/A */
  __IOM uint32_t PRC_BRK_OUT3B_ADR;             /*!< 0x000200EC N/A */
  __IOM uint32_t PRC_BRK_OUT3C_ADR;             /*!< 0x000200F0 N/A */
  __IOM uint32_t PRC_BRK_OUT3D_ADR;             /*!< 0x000200F4 N/A */
  __IOM uint32_t PRC_BRK_OUT3E_ADR;             /*!< 0x000200F8 N/A */
  __IOM uint32_t PRC_BRK_OUT3F_ADR;             /*!< 0x000200FC N/A */
  __IOM uint32_t PRC_BRK_OUT40_ADR;             /*!< 0x00020100 N/A */
  __IOM uint32_t PRC_BRK_OUT41_ADR;             /*!< 0x00020104 N/A */
  __IOM uint32_t PRC_BRK_OUT42_ADR;             /*!< 0x00020108 N/A */
  __IOM uint32_t PRC_BRK_OUT43_ADR;             /*!< 0x0002010C N/A */
  __IOM uint32_t PRC_BRK_OUT44_ADR;             /*!< 0x00020110 N/A */
  __IOM uint32_t PRC_BRK_OUT45_ADR;             /*!< 0x00020114 N/A */
  __IOM uint32_t PRC_BRK_OUT46_ADR;             /*!< 0x00020118 N/A */
  __IOM uint32_t PRC_BRK_OUT47_ADR;             /*!< 0x0002011C N/A */
  __IOM uint32_t PRC_BRK_OUT48_ADR;             /*!< 0x00020120 N/A */
  __IOM uint32_t PRC_BRK_OUT49_ADR;             /*!< 0x00020124 N/A */
  __IOM uint32_t PRC_BRK_OUT4A_ADR;             /*!< 0x00020128 N/A */
  __IOM uint32_t PRC_BRK_OUT4B_ADR;             /*!< 0x0002012C N/A */
  __IOM uint32_t PRC_BRK_OUT4C_ADR;             /*!< 0x00020130 N/A */
  __IOM uint32_t PRC_BRK_OUT4D_ADR;             /*!< 0x00020134 N/A */
  __IOM uint32_t PRC_BRK_OUT4E_ADR;             /*!< 0x00020138 N/A */
  __IOM uint32_t PRC_BRK_OUT4F_ADR;             /*!< 0x0002013C N/A */
  __IOM uint32_t PRC_BRK_OUT50_ADR;             /*!< 0x00020140 N/A */
  __IOM uint32_t PRC_BRK_OUT51_ADR;             /*!< 0x00020144 N/A */
  __IOM uint32_t PRC_BRK_OUT52_ADR;             /*!< 0x00020148 N/A */
  __IOM uint32_t PRC_BRK_OUT53_ADR;             /*!< 0x0002014C N/A */
  __IOM uint32_t PRC_BRK_OUT54_ADR;             /*!< 0x00020150 N/A */
  __IOM uint32_t PRC_BRK_OUT55_ADR;             /*!< 0x00020154 N/A */
  __IOM uint32_t PRC_BRK_OUT56_ADR;             /*!< 0x00020158 N/A */
  __IOM uint32_t PRC_BRK_OUT57_ADR;             /*!< 0x0002015C N/A */
  __IOM uint32_t PRC_BRK_OUT58_ADR;             /*!< 0x00020160 N/A */
  __IOM uint32_t PRC_BRK_OUT59_ADR;             /*!< 0x00020164 N/A */
  __IOM uint32_t PRC_BRK_OUT5A_ADR;             /*!< 0x00020168 N/A */
  __IOM uint32_t PRC_BRK_OUT5B_ADR;             /*!< 0x0002016C N/A */
  __IOM uint32_t PRC_BRK_OUT5C_ADR;             /*!< 0x00020170 N/A */
  __IOM uint32_t PRC_BRK_OUT5D_ADR;             /*!< 0x00020174 N/A */
  __IOM uint32_t PRC_BRK_OUT5E_ADR;             /*!< 0x00020178 N/A */
  __IOM uint32_t PRC_BRK_OUT5F_ADR;             /*!< 0x0002017C N/A */
  __IOM uint32_t PRC_BRK_OUT60_ADR;             /*!< 0x00020180 N/A */
  __IOM uint32_t PRC_BRK_OUT61_ADR;             /*!< 0x00020184 N/A */
  __IOM uint32_t PRC_BRK_OUT62_ADR;             /*!< 0x00020188 N/A */
  __IOM uint32_t PRC_BRK_OUT63_ADR;             /*!< 0x0002018C N/A */
  __IOM uint32_t PRC_BRK_OUT64_ADR;             /*!< 0x00020190 N/A */
  __IOM uint32_t PRC_BRK_OUT65_ADR;             /*!< 0x00020194 N/A */
  __IOM uint32_t PRC_BRK_OUT66_ADR;             /*!< 0x00020198 N/A */
  __IOM uint32_t PRC_BRK_OUT67_ADR;             /*!< 0x0002019C N/A */
  __IOM uint32_t PRC_BRK_OUT68_ADR;             /*!< 0x000201A0 N/A */
  __IOM uint32_t PRC_BRK_OUT69_ADR;             /*!< 0x000201A4 N/A */
  __IOM uint32_t PRC_BRK_OUT6A_ADR;             /*!< 0x000201A8 N/A */
  __IOM uint32_t PRC_BRK_OUT6B_ADR;             /*!< 0x000201AC N/A */
  __IOM uint32_t PRC_BRK_OUT6C_ADR;             /*!< 0x000201B0 N/A */
  __IOM uint32_t PRC_BRK_OUT6D_ADR;             /*!< 0x000201B4 N/A */
  __IOM uint32_t PRC_BRK_OUT6E_ADR;             /*!< 0x000201B8 N/A */
  __IOM uint32_t PRC_BRK_OUT6F_ADR;             /*!< 0x000201BC N/A */
  __IOM uint32_t PRC_BRK_OUT70_ADR;             /*!< 0x000201C0 N/A */
  __IOM uint32_t PRC_BRK_OUT71_ADR;             /*!< 0x000201C4 N/A */
  __IOM uint32_t PRC_BRK_OUT72_ADR;             /*!< 0x000201C8 N/A */
  __IOM uint32_t PRC_BRK_OUT73_ADR;             /*!< 0x000201CC N/A */
  __IOM uint32_t PRC_BRK_OUT74_ADR;             /*!< 0x000201D0 N/A */
  __IOM uint32_t PRC_BRK_OUT75_ADR;             /*!< 0x000201D4 N/A */
  __IOM uint32_t PRC_BRK_OUT76_ADR;             /*!< 0x000201D8 N/A */
  __IOM uint32_t PRC_BRK_OUT77_ADR;             /*!< 0x000201DC N/A */
  __IOM uint32_t PRC_BRK_OUT78_ADR;             /*!< 0x000201E0 N/A */
  __IOM uint32_t PRC_BRK_OUT79_ADR;             /*!< 0x000201E4 N/A */
  __IOM uint32_t PRC_BRK_OUT7A_ADR;             /*!< 0x000201E8 N/A */
  __IOM uint32_t PRC_BRK_OUT7B_ADR;             /*!< 0x000201EC N/A */
  __IOM uint32_t PRC_BRK_OUT7C_ADR;             /*!< 0x000201F0 N/A */
  __IOM uint32_t PRC_BRK_OUT7D_ADR;             /*!< 0x000201F4 N/A */
  __IOM uint32_t PRC_BRK_OUT7E_ADR;             /*!< 0x000201F8 N/A */
  __IOM uint32_t PRC_BRK_OUT7F_ADR;             /*!< 0x000201FC N/A */
   __IM uint32_t RESERVED23[129];
  __IOM uint32_t PRC_PATCH_REG_EN0;             /*!< 0x00020404 N/A */
  __IOM uint32_t PRC_PATCH_REG_EN1;             /*!< 0x00020408 N/A */
  __IOM uint32_t PRC_PATCH_REG_EN2;             /*!< 0x0002040C N/A */
  __IOM uint32_t PRC_PATCH_REG_EN3;             /*!< 0x00020410 N/A */
   __IM uint32_t RESERVED24[7];
  __IOM uint32_t PRC_DPATCH_EN_ADR;             /*!< 0x00020430 N/A */
   __IM uint32_t RESERVED25[3];
  __IOM uint32_t PRC_DATA_BRK0_ADR;             /*!< 0x00020440 N/A */
  __IOM uint32_t PRC_DATA_BRK1_ADR;             /*!< 0x00020444 N/A */
  __IOM uint32_t PRC_DATA_BRK2_ADR;             /*!< 0x00020448 N/A */
  __IOM uint32_t PRC_DATA_BRK3_ADR;             /*!< 0x0002044C N/A */
  __IOM uint32_t PRC_DATA_PAT0_ADR;             /*!< 0x00020450 N/A */
  __IOM uint32_t PRC_DATA_PAT1_ADR;             /*!< 0x00020454 N/A */
  __IOM uint32_t PRC_DATA_PAT2_ADR;             /*!< 0x00020458 N/A */
  __IOM uint32_t PRC_DATA_PAT3_ADR;             /*!< 0x0002045C N/A */
   __IM uint32_t RESERVED26[40];
  __IOM uint32_t PRCPROTECTION_ADR;             /*!< 0x00020500 N/A */
   __IM uint32_t RESERVED27[695];
   __IM uint32_t PRCPERIPHID0;                  /*!< 0x00020FE0 N/A */
   __IM uint32_t PRCPERIPHID1;                  /*!< 0x00020FE4 N/A */
   __IM uint32_t PRCPERIPHID2;                  /*!< 0x00020FE8 N/A */
   __IM uint32_t PRCPERIPHID3;                  /*!< 0x00020FEC N/A */
   __IM uint32_t PRCPCELLID0;                   /*!< 0x00020FF0 N/A */
   __IM uint32_t PRCPCELLID1;                   /*!< 0x00020FF4 N/A */
   __IM uint32_t PRCPCELLID2;                   /*!< 0x00020FF8 N/A */
   __IM uint32_t PRCPCELLID3;                   /*!< 0x00020FFC N/A */
   __IM uint32_t RESERVED28[15360];
   __IM uint32_t CORECAPABILITIES0;             /*!< 0x00030000 N/A */
   __IM uint32_t CORECAPABILITIES1;             /*!< 0x00030004 N/A */
   __IM uint32_t CORECAPABILITIES2;             /*!< 0x00030008 N/A */
  __IOM uint32_t CORECTRL;                      /*!< 0x0003000C N/A */
   __IM uint32_t CORESTATUS;                    /*!< 0x00030010 N/A */
  __IOM uint32_t GCIINTSTATUSREGISTER;          /*!< 0x00030014 N/A */
  __IOM uint32_t GCIINTMASKREGISTER;            /*!< 0x00030018 N/A */
  __IOM uint32_t GCIWAKEMASKREGISTER;           /*!< 0x0003001C N/A */
  __IOM uint32_t GCILEVELINTERRUPTSTATUSSUMMARYREGISTER; /*!< 0x00030020 N/A */
  __IOM uint32_t GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER; /*!< 0x00030024 N/A */
  __IOM uint32_t GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER; /*!< 0x00030028 N/A */
  __IOM uint32_t GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER; /*!< 0x0003002C N/A */
  __IOM uint32_t SEMAPHOREINTERRUPTSTATUSREGISTER; /*!< 0x00030030 N/A */
  __IOM uint32_t SEMAPHOREINTERRUPTMASKREGISTER; /*!< 0x00030034 N/A */
  __IOM uint32_t SEMAPHOREREQUESTREGISTER;      /*!< 0x00030038 N/A */
  __IOM uint32_t SEMAPHORERESERVEREGISTER;      /*!< 0x0003003C N/A */
  __IOM uint32_t GCIINDIRECTADDRESSREGISTER;    /*!< 0x00030040 N/A */
  __IOM uint32_t GCIGPIOCONTROL;                /*!< 0x00030044 N/A */
  __IOM uint32_t GCIGPIOSTATUS;                 /*!< 0x00030048 N/A */
  __IOM uint32_t GCIGPIOMASK;                   /*!< 0x0003004C N/A */
  __IOM uint32_t GCIEVENTSUMMARYREGISTER;       /*!< 0x00030050 N/A */
  __IOM uint32_t GCIMISCCNTRLREGISTER;          /*!< 0x00030054 N/A */
  __IOM uint32_t GCIGPIOINTMASK;                /*!< 0x00030058 N/A */
  __IOM uint32_t GCIGPIOWAKEMASK;               /*!< 0x0003005C N/A */
  __IOM uint32_t GCIINPUT0REGISTER;             /*!< 0x00030060 N/A */
  __IOM uint32_t GCIINPUT1REGISTER;             /*!< 0x00030064 N/A */
  __IOM uint32_t GCIINPUT2REGISTER;             /*!< 0x00030068 N/A */
  __IOM uint32_t GCIINPUT3REGISTER;             /*!< 0x0003006C N/A */
  __IOM uint32_t GCIINPUT4REGISTER;             /*!< 0x00030070 N/A */
  __IOM uint32_t GCIINPUT5REGISTER;             /*!< 0x00030074 N/A */
  __IOM uint32_t GCIINPUT6REGISTER;             /*!< 0x00030078 N/A */
  __IOM uint32_t GCIINPUT7REGISTER;             /*!< 0x0003007C N/A */
  __IOM uint32_t GCIINPUT8REGISTER;             /*!< 0x00030080 N/A */
  __IOM uint32_t GCIINPUT9REGISTER;             /*!< 0x00030084 N/A */
  __IOM uint32_t GCIINPUT10REGISTER;            /*!< 0x00030088 N/A */
  __IOM uint32_t GCIINPUT11REGISTER;            /*!< 0x0003008C N/A */
  __IOM uint32_t GCIINPUT12REGISTER;            /*!< 0x00030090 N/A */
  __IOM uint32_t GCIINPUT13REGISTER;            /*!< 0x00030094 N/A */
  __IOM uint32_t GCIINPUT14REGISTER;            /*!< 0x00030098 N/A */
  __IOM uint32_t GCIINPUT15REGISTER;            /*!< 0x0003009C N/A */
  __IOM uint32_t GCIINPUT16REGISTER;            /*!< 0x000300A0 N/A */
  __IOM uint32_t GCIINPUT17REGISTER;            /*!< 0x000300A4 N/A */
  __IOM uint32_t GCIINPUT18REGISTER;            /*!< 0x000300A8 N/A */
  __IOM uint32_t GCIINPUT19REGISTER;            /*!< 0x000300AC N/A */
  __IOM uint32_t GCIINPUT20REGISTER;            /*!< 0x000300B0 N/A */
  __IOM uint32_t GCIINPUT21REGISTER;            /*!< 0x000300B4 N/A */
  __IOM uint32_t GCIINPUT22REGISTER;            /*!< 0x000300B8 N/A */
  __IOM uint32_t GCIINPUT23REGISTER;            /*!< 0x000300BC N/A */
  __IOM uint32_t GCIINPUT24REGISTER;            /*!< 0x000300C0 N/A */
  __IOM uint32_t GCIINPUT25REGISTER;            /*!< 0x000300C4 N/A */
  __IOM uint32_t GCIINPUT26REGISTER;            /*!< 0x000300C8 N/A */
  __IOM uint32_t GCIINPUT27REGISTER;            /*!< 0x000300CC N/A */
  __IOM uint32_t GCIINPUT28REGISTER;            /*!< 0x000300D0 N/A */
  __IOM uint32_t GCIINPUT29REGISTER;            /*!< 0x000300D4 N/A */
  __IOM uint32_t GCIINPUT30REGISTER;            /*!< 0x000300D8 N/A */
  __IOM uint32_t GCIINPUT31REGISTER;            /*!< 0x000300DC N/A */
  __IOM uint32_t GCIEVENT0REGISTER;             /*!< 0x000300E0 N/A */
  __IOM uint32_t GCIEVENT1REGISTER;             /*!< 0x000300E4 N/A */
  __IOM uint32_t GCIEVENT2REGISTER;             /*!< 0x000300E8 N/A */
  __IOM uint32_t GCIEVENT3REGISTER;             /*!< 0x000300EC N/A */
  __IOM uint32_t GCIEVENT4REGISTER;             /*!< 0x000300F0 N/A */
  __IOM uint32_t GCIEVENT5REGISTER;             /*!< 0x000300F4 N/A */
  __IOM uint32_t GCIEVENT6REGISTER;             /*!< 0x000300F8 N/A */
  __IOM uint32_t GCIEVENT7REGISTER;             /*!< 0x000300FC N/A */
  __IOM uint32_t GCIEVENT8REGISTER;             /*!< 0x00030100 N/A */
  __IOM uint32_t GCIEVENT9REGISTER;             /*!< 0x00030104 N/A */
  __IOM uint32_t GCIEVENT10REGISTER;            /*!< 0x00030108 N/A */
  __IOM uint32_t GCIEVENT11REGISTER;            /*!< 0x0003010C N/A */
  __IOM uint32_t GCIEVENT12REGISTER;            /*!< 0x00030110 N/A */
  __IOM uint32_t GCIEVENT13REGISTER;            /*!< 0x00030114 N/A */
  __IOM uint32_t GCIEVENT14REGISTER;            /*!< 0x00030118 N/A */
  __IOM uint32_t GCIEVENT15REGISTER;            /*!< 0x0003011C N/A */
  __IOM uint32_t GCIEVENT16REGISTER;            /*!< 0x00030120 N/A */
  __IOM uint32_t GCIEVENT17REGISTER;            /*!< 0x00030124 N/A */
  __IOM uint32_t GCIEVENT18REGISTER;            /*!< 0x00030128 N/A */
  __IOM uint32_t GCIEVENT19REGISTER;            /*!< 0x0003012C N/A */
  __IOM uint32_t GCIEVENT20REGISTER;            /*!< 0x00030130 N/A */
  __IOM uint32_t GCIEVENT21REGISTER;            /*!< 0x00030134 N/A */
  __IOM uint32_t GCIEVENT22REGISTER;            /*!< 0x00030138 N/A */
  __IOM uint32_t GCIEVENT23REGISTER;            /*!< 0x0003013C N/A */
  __IOM uint32_t GCIEVENT24REGISTER;            /*!< 0x00030140 N/A */
  __IOM uint32_t GCIEVENT25REGISTER;            /*!< 0x00030144 N/A */
  __IOM uint32_t GCIEVENT26REGISTER;            /*!< 0x00030148 N/A */
  __IOM uint32_t GCIEVENT27REGISTER;            /*!< 0x0003014C N/A */
  __IOM uint32_t GCIEVENT28REGISTER;            /*!< 0x00030150 N/A */
  __IOM uint32_t GCIEVENT29REGISTER;            /*!< 0x00030154 N/A */
  __IOM uint32_t GCIEVENT30REGISTER;            /*!< 0x00030158 N/A */
  __IOM uint32_t GCIEVENT31REGISTER;            /*!< 0x0003015C N/A */
  __IOM uint32_t GCIOUTPUT0REGISTER;            /*!< 0x00030160 N/A */
  __IOM uint32_t GCIOUTPUT1REGISTER;            /*!< 0x00030164 N/A */
  __IOM uint32_t GCIOUTPUT2REGISTER;            /*!< 0x00030168 N/A */
  __IOM uint32_t GCIOUTPUT3REGISTER;            /*!< 0x0003016C N/A */
  __IOM uint32_t GCICONTROL0REGISTER;           /*!< 0x00030170 N/A */
  __IOM uint32_t GCICONTROL1REGISTER;           /*!< 0x00030174 N/A */
  __IOM uint32_t GCIINTERRUPTPOLARITYREGISTER;  /*!< 0x00030178 N/A */
  __IOM uint32_t GCILEVELINTERRUPTMASK;         /*!< 0x0003017C N/A */
  __IOM uint32_t GCIEVENTINTERRUPTMASKREGISTER; /*!< 0x00030180 N/A */
  __IOM uint32_t GCIWAKELEVELINTERRUPTMASKREGISTER; /*!< 0x00030184 N/A */
  __IOM uint32_t GCIWAKEEVENTINTERRUPTMASKREGISTER; /*!< 0x00030188 N/A */
  __IOM uint32_t GCIHWMASKREGISTER;             /*!< 0x0003018C N/A */
  __IOM uint32_t GCIINBANDLEVELINTERRUPTMASK;   /*!< 0x00030190 N/A */
  __IOM uint32_t GCIINBANDEVENTINTERRUPTMASK;   /*!< 0x00030194 N/A */
  __IOM uint32_t GCIINBANDLEVELINTERRUPTSTATUSSUMMARY; /*!< 0x00030198 N/A */
  __IOM uint32_t GCIINBANDEVENTINTERRUPTSTATUSSUMMARY; /*!< 0x0003019C N/A */
  __IOM uint32_t SECIAUXTX;                     /*!< 0x000301A0 N/A */
  __IOM uint32_t SECIAUXRX;                     /*!< 0x000301A4 N/A */
  __IOM uint32_t SECITXDATATAG;                 /*!< 0x000301A8 N/A */
  __IOM uint32_t SECIRXDATATAG;                 /*!< 0x000301AC N/A */
  __IOM uint32_t SECITXDATAMASK;                /*!< 0x000301B0 N/A */
  __IOM uint32_t SECIUSEFORMAT0TX;              /*!< 0x000301B4 N/A */
  __IOM uint32_t SECIFORMAT0TXOFFSET;           /*!< 0x000301B8 N/A */
  __IOM uint32_t SECIRXADDRESSOFFSET;           /*!< 0x000301BC N/A */
  __IOM uint32_t SECIFORMAT1TXOFFSET;           /*!< 0x000301C0 N/A */
  __IOM uint32_t GCIRXFIFOCOMMONCONTROL;        /*!< 0x000301C4 N/A */
  __IOM uint32_t GCIRXFIFOPERIPCONTROL;         /*!< 0x000301C8 N/A */
   __IM uint32_t RESERVED29;
  __IOM uint32_t SECIUARTESCAPEVALUE;           /*!< 0x000301D0 N/A */
   __IM uint32_t SECIUARTAUTOBAUDCTR;           /*!< 0x000301D4 N/A */
  __IOM uint32_t SECIFIFOLEVEL;                 /*!< 0x000301D8 N/A */
  __IOM uint32_t SECIUARTDATA;                  /*!< 0x000301DC N/A */
  __IOM uint32_t SECIUARTBAUDRATEDIVISOR;       /*!< 0x000301E0 N/A */
  __IOM uint32_t SECIUARTFCR;                   /*!< 0x000301E4 N/A */
  __IOM uint32_t SECIUARTLCR;                   /*!< 0x000301E8 N/A */
  __IOM uint32_t SECIUARTMCR;                   /*!< 0x000301EC N/A */
   __IM uint32_t SECIUARTLSR;                   /*!< 0x000301F0 N/A */
   __IM uint32_t SECIUARTMSR;                   /*!< 0x000301F4 N/A */
  __IOM uint32_t SECIUARTBAUDRATEADJUSTMENT;    /*!< 0x000301F8 N/A */
  __IOM uint32_t GCIINBANDINTMASK;              /*!< 0x000301FC N/A */
  __IOM uint32_t GCICHIPCONTROLREGISTER;        /*!< 0x00030200 N/A */
  __IOM uint32_t GCICHIPSTATUSREGISTER;         /*!< 0x00030204 N/A */
  __IOM uint32_t GCIGPIOOUT;                    /*!< 0x00030208 N/A */
  __IOM uint32_t GCIGPIOOUTREAD;                /*!< 0x0003020C N/A */
  __IOM uint32_t MULTIPOINTWAKETX;              /*!< 0x00030210 N/A */
  __IOM uint32_t MULTIPOINTWAKEDETECT;          /*!< 0x00030214 N/A */
  __IOM uint32_t SECIINCTRL;                    /*!< 0x00030218 N/A */
  __IOM uint32_t SECIOUTCTRL;                   /*!< 0x0003021C N/A */
  __IOM uint32_t SECIAUXFIFORXEN;               /*!< 0x00030220 N/A */
  __IOM uint32_t SECITXENTXBREAK;               /*!< 0x00030224 N/A */
   __IM uint32_t SECIRXBREAKSTATUS;             /*!< 0x00030228 N/A */
   __IM uint32_t SECIRXERRSTATUS;               /*!< 0x0003022C N/A */
  __IOM uint32_t SECIINFLOWSTATUS;              /*!< 0x00030230 N/A */
   __IM uint32_t SECIOUTTXSTATUS;               /*!< 0x00030234 N/A */
  __IOM uint32_t SECIOUTTXBREAKSTATUS;          /*!< 0x00030238 N/A */
   __IM uint32_t RESERVED30[49];
  __IOM uint32_t GCI_CHIP_ID_REG;               /*!< 0x00030300 N/A */
   __IM uint32_t RESERVED31[3];
  __IOM uint32_t GCI_OTP_STATUS_REG;            /*!< 0x00030310 N/A */
  __IOM uint32_t GCI_OTP_CONTROL_REG;           /*!< 0x00030314 N/A */
  __IOM uint32_t GCI_OTP_PROG_REG;              /*!< 0x00030318 N/A */
  __IOM uint32_t GCI_OTP_LAYOUT_REG;            /*!< 0x0003031C N/A */
  __IOM uint32_t GCI_OTP_LAYOUT_EXT_REG;        /*!< 0x00030320 N/A */
  __IOM uint32_t GCI_OTP_CONTROL_1_REG;         /*!< 0x00030324 N/A */
   __IM uint32_t RESERVED32[16182];
  __IOM uint32_t CR_PDS_V2_CTRL;                /*!< 0x00040000 N/A */
  __IOM uint32_t CR_PDS_V2_WAKE_TARGET;         /*!< 0x00040004 N/A */
  __IOM uint32_t CR_PDS_V2_DP_THRESHOLD;        /*!< 0x00040008 N/A */
  __IOM uint32_t CR_PDS_V2_RFLDO_CTRL;          /*!< 0x0004000C N/A */
  __IOM uint32_t CR_PDS_V2_XTAL_BUF_CTRL;       /*!< 0x00040010 N/A */
  __IOM uint32_t CR_PDS_V2_XTAL_CORE_CTRL;      /*!< 0x00040014 N/A */
  __IOM uint32_t CR_PDS_V2_XTAL_PU_TARGET;      /*!< 0x00040018 N/A */
  __IOM uint32_t CR_PDS_V2_XTAL_READY_CTRL;     /*!< 0x0004001C N/A */
  __IOM uint32_t CR_PDS_V2_BT_ACT_POWER_PU_TARGET; /*!< 0x00040020 N/A */
  __IOM uint32_t CR_PDS_V2_BTSS_AWAKE;          /*!< 0x00040024 N/A */
  __IOM uint32_t CR_PDS_V2_MEM_CTRL;            /*!< 0x00040028 N/A */
  __IOM uint32_t CR_PDS_V2_MEM_CTRL_0;          /*!< 0x0004002C N/A */
  __IOM uint32_t CR_PDS_V2_MEM_CTRL_1;          /*!< 0x00040030 N/A */
  __IOM uint32_t CR_PDS_V2_MEM_CTRL_2;          /*!< 0x00040034 N/A */
  __IOM uint32_t CR_PDS_V2_SRAM_CLK_GATE_OFF;   /*!< 0x00040038 N/A */
  __IOM uint32_t CR_PDS_V2_MEM_DLY;             /*!< 0x0004003C N/A */
  __IOM uint32_t CR_PDS_V2_LPO_SRC_SEL;         /*!< 0x00040040 N/A */
  __IOM uint32_t CR_PDS_V2_SNAP;                /*!< 0x00040044 N/A */
  __IOM uint32_t CR_PDS_V2_STATUS;              /*!< 0x00040048 N/A */
  __IOM uint32_t CR_PDS_V2_KEEPSTATE_0;         /*!< 0x0004004C N/A */
  __IOM uint32_t CR_PDS_V2_KEEPSTATE_1;         /*!< 0x00040050 N/A */
  __IOM uint32_t CR_PDS_V2_KEEPSTATE_2;         /*!< 0x00040054 N/A */
  __IOM uint32_t CR_PDS_V2_SPARE;               /*!< 0x00040058 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_CTRL_0;      /*!< 0x0004005C N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_CTRL_1;      /*!< 0x00040060 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_CTRL_2;      /*!< 0x00040064 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_SMUX_0;      /*!< 0x00040068 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_SMUX_1;      /*!< 0x0004006C N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_SMUX_2;      /*!< 0x00040070 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_DBG_SMUX_3;      /*!< 0x00040074 N/A */
  __IOM uint32_t CR_PDS_V2_RTC_COUNT_SNAPPED;   /*!< 0x00040078 N/A */
  __IOM uint32_t CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED; /*!< 0x0004007C N/A */
  __IOM uint32_t CR_PDS_V2_CTS_NAT_SLOT_SNAPPED; /*!< 0x00040080 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_MAC_DBG_SMUX_0;  /*!< 0x00040084 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_MAC_DBG_SMUX_1;  /*!< 0x00040088 N/A */
  __IOM uint32_t CR_PDS_V2_PAD_MAC_DBG_SMUX_2;  /*!< 0x0004008C N/A */
  __IOM uint32_t CR_PDS_V2_PAD_MAC_DBG_SMUX_3;  /*!< 0x00040090 N/A */
  __IOM uint32_t CR_PDS_V2_DPSLP_XTAL_CORE_CTRL; /*!< 0x00040094 N/A */
   __IM uint32_t RESERVED33[16346];
   __IM uint32_t CRYPTO_CTL;                    /*!< 0x00050000 N/A */
  __IOM uint32_t CRYPTO_STATUS;                 /*!< 0x00050004 N/A */
   __IM uint32_t RESERVED34[14];
  __IOM uint32_t CRYPTO_AES_DESCR;              /*!< 0x00050040 N/A */
   __IM uint32_t RESERVED35[15];
  __IOM uint32_t CRYPTO_VU_DESCR;               /*!< 0x00050080 N/A */
   __IM uint32_t RESERVED36[15];
  __IOM uint32_t CRYPTO_SHA_DESCR;              /*!< 0x000500C0 N/A */
   __IM uint32_t RESERVED37[11];
  __IOM uint32_t CRYPTO_INTR_ERROR;             /*!< 0x000500F0 N/A */
  __IOM uint32_t CRYPTO_INTR_ERROR_SET;         /*!< 0x000500F4 N/A */
  __IOM uint32_t CRYPTO_INTR_ERROR_MASK;        /*!< 0x000500F8 N/A */
  __IOM uint32_t CRYPTO_INTR_ERROR_MASKED;      /*!< 0x000500FC N/A */
  __IOM uint32_t CRYPTO_TRNG_CTL0;              /*!< 0x00050100 N/A */
  __IOM uint32_t CRYPTO_TRNG_CTL1;              /*!< 0x00050104 N/A */
   __IM uint32_t RESERVED38;
  __IOM uint32_t CRYPTO_TRNG_STATUS;            /*!< 0x0005010C N/A */
  __IOM uint32_t CRYPTO_TRNG_RESULT;            /*!< 0x00050110 N/A */
   __IM uint32_t RESERVED39[3];
  __IOM uint32_t CRYPTO_TRNG_GARO_CTL;          /*!< 0x00050120 N/A */
  __IOM uint32_t CRYPTO_TRNG_FIRO_CTL;          /*!< 0x00050124 N/A */
   __IM uint32_t RESERVED40[6];
  __IOM uint32_t CRYPTO_TRNG_MON_CTL;           /*!< 0x00050140 N/A */
   __IM uint32_t RESERVED41[3];
  __IOM uint32_t CRYPTO_TRNG_MON_RC_CTL;        /*!< 0x00050150 N/A */
   __IM uint32_t RESERVED42;
  __IOM uint32_t CRYPTO_TRNG_MON_RC_STATUS0;    /*!< 0x00050158 N/A */
  __IOM uint32_t CRYPTO_TRNG_MON_RC_STATUS1;    /*!< 0x0005015C N/A */
  __IOM uint32_t CRYPTO_TRNG_MON_AP_CTL;        /*!< 0x00050160 N/A */
   __IM uint32_t RESERVED43;
  __IOM uint32_t CRYPTO_TRNG_MON_AP_STATUS0;    /*!< 0x00050168 N/A */
   __IM uint32_t CRYPTO_TRNG_MON_AP_STATUS1;    /*!< 0x0005016C N/A */
   __IM uint32_t RESERVED44[32];
  __IOM uint32_t CRYPTO_INTR_TRNG;              /*!< 0x000501F0 N/A */
  __IOM uint32_t CRYPTO_INTR_TRNG_SET;          /*!< 0x000501F4 N/A */
  __IOM uint32_t CRYPTO_INTR_TRNG_MASK;         /*!< 0x000501F8 N/A */
   __IM uint32_t CRYPTO_INTR_TRNG_MASKED;       /*!< 0x000501FC N/A */
   __IM uint32_t RESERVED45[16256];
  __IOM uint32_t DMACINTSTATUS;                 /*!< 0x00060000 N/A */
  __IOM uint32_t DMACINTTCSTATUS;               /*!< 0x00060004 N/A */
   __OM uint32_t DMACINTTCCLEAR;                /*!< 0x00060008 N/A */
  __IOM uint32_t DMACINTERRORSTATUS;            /*!< 0x0006000C N/A */
   __OM uint32_t DMACINTERRCLR;                 /*!< 0x00060010 N/A */
  __IOM uint32_t RAWINTTCSTATUS;                /*!< 0x00060014 N/A */
  __IOM uint32_t DMACRAWINTERRORSTATUS;         /*!< 0x00060018 N/A */
  __IOM uint32_t DMACENBLDCHNS;                 /*!< 0x0006001C N/A */
  __IOM uint32_t DMACSOFTBREQ;                  /*!< 0x00060020 N/A */
  __IOM uint32_t DMACSOFTSREQ;                  /*!< 0x00060024 N/A */
  __IOM uint32_t DMACSOFTLBREQ;                 /*!< 0x00060028 N/A */
  __IOM uint32_t DMACSOFTLSREQ;                 /*!< 0x0006002C N/A */
  __IOM uint32_t DMACCONFIGURATION;             /*!< 0x00060030 N/A */
  __IOM uint32_t DMACSYNC;                      /*!< 0x00060034 N/A */
   __IM uint32_t RESERVED46[50];
  __IOM uint32_t DMACC0SRCADDR;                 /*!< 0x00060100 N/A */
  __IOM uint32_t DMACC0DESTADDR;                /*!< 0x00060104 N/A */
  __IOM uint32_t DMACC0LLI;                     /*!< 0x00060108 N/A */
  __IOM uint32_t DMACC0CONTROL;                 /*!< 0x0006010C N/A */
  __IOM uint32_t DMACC0CONFIGURATION;           /*!< 0x00060110 N/A */
   __IM uint32_t RESERVED47[3];
  __IOM uint32_t DMACC1SRCADDR;                 /*!< 0x00060120 N/A */
  __IOM uint32_t DMACC1DESTADDR;                /*!< 0x00060124 N/A */
  __IOM uint32_t DMACC1LLI;                     /*!< 0x00060128 N/A */
  __IOM uint32_t DMACC1CONTROL;                 /*!< 0x0006012C N/A */
  __IOM uint32_t DMACC1CONFIGURATION;           /*!< 0x00060130 N/A */
   __IM uint32_t RESERVED48[3];
  __IOM uint32_t DMACC2SRCADDR;                 /*!< 0x00060140 N/A */
  __IOM uint32_t DMACC2DESTADDR;                /*!< 0x00060144 N/A */
  __IOM uint32_t DMACC2LLI;                     /*!< 0x00060148 N/A */
  __IOM uint32_t DMACC2CONTROL;                 /*!< 0x0006014C N/A */
  __IOM uint32_t DMACC2CONFIGURATION;           /*!< 0x00060150 N/A */
   __IM uint32_t RESERVED49[3];
  __IOM uint32_t DMACC3SRCADDR;                 /*!< 0x00060160 N/A */
  __IOM uint32_t DMACC3DESTADDR;                /*!< 0x00060164 N/A */
  __IOM uint32_t DMACC3LLI;                     /*!< 0x00060168 N/A */
  __IOM uint32_t DMACC3CONTROL;                 /*!< 0x0006016C N/A */
  __IOM uint32_t DMACC3CONFIGURATION;           /*!< 0x00060170 N/A */
   __IM uint32_t RESERVED50[3];
  __IOM uint32_t DMACC4SRCADDR;                 /*!< 0x00060180 N/A */
  __IOM uint32_t DMACC4DESTADDR;                /*!< 0x00060184 N/A */
  __IOM uint32_t DMACC4LLI;                     /*!< 0x00060188 N/A */
  __IOM uint32_t DMACC4CONTROL;                 /*!< 0x0006018C N/A */
  __IOM uint32_t DMACC4CONFIGURATION;           /*!< 0x00060190 N/A */
   __IM uint32_t RESERVED51[219];
  __IOM uint32_t DMACTCR;                       /*!< 0x00060500 N/A */
  __IOM uint32_t DMACITOP1;                     /*!< 0x00060504 N/A */
  __IOM uint32_t DMACITOP2;                     /*!< 0x00060508 N/A */
  __IOM uint32_t DMACITOP3;                     /*!< 0x0006050C N/A */
   __IM uint32_t RESERVED52[692];
  __IOM uint32_t DMACPERIPHID0;                 /*!< 0x00060FE0 N/A */
  __IOM uint32_t DMACPERIPHID1;                 /*!< 0x00060FE4 N/A */
   __IM uint32_t DMACPERIPHID2;                 /*!< 0x00060FE8 N/A */
  __IOM uint32_t DMACPERIPHID3;                 /*!< 0x00060FEC N/A */
  __IOM uint32_t DMACPCELLID0;                  /*!< 0x00060FF0 N/A */
  __IOM uint32_t DMACPCELLID1;                  /*!< 0x00060FF4 N/A */
  __IOM uint32_t DMACPCELLID2;                  /*!< 0x00060FF8 N/A */
  __IOM uint32_t DMACPCELLID3;                  /*!< 0x00060FFC N/A */
} BTSS_SECURE_Type;                             /*!< Size = 397312 (0x61000) */

/**
  * \brief MXS40BLE52SS IP (BTSS)
  */
typedef struct {
   __IM uint32_t RESERVED[1572864];
        BTSS_DATA_RAM_IPC_Type DATA_RAM_IPC;    /*!< 0x00600000 N/A */
   __IM uint32_t RESERVED1[1023576];
        BTSS_DRIVER_Type DRIVER;                /*!< 0x00A00000 N/A */
   __IM uint32_t RESERVED2[237144];
        BTSS_FWONLY_Type FWONLY;                /*!< 0x00B00000 N/A */
   __IM uint32_t RESERVED3[1023576];
        BTSS_SECURE_Type SECURE;                /*!< 0x00F00000 N/A */
} BTSS_Type;                                    /*!< Size = 15828640 (0xF186A0) */


/* BTSS_DATA_RAM_IPC.MXIPC_0_ACQUIRE */
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_SUCCESS_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_ACQUIRE_MXIPC_0_ACQUIRE_SUCCESS_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_0_RELEASE */
#define BTSS_DATA_RAM_IPC_MXIPC_0_RELEASE_MXIPC_0_RELEASE_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_RELEASE_MXIPC_0_RELEASE_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_0_NOTIFY */
#define BTSS_DATA_RAM_IPC_MXIPC_0_NOTIFY_MXIPC_0_NOTIFY_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_NOTIFY_MXIPC_0_NOTIFY_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_0_DATA0 */
#define BTSS_DATA_RAM_IPC_MXIPC_0_DATA0_MXIPC_0_DATA0_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_DATA0_MXIPC_0_DATA0_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_0_DATA1 */
#define BTSS_DATA_RAM_IPC_MXIPC_0_DATA1_MXIPC_0_DATA1_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_DATA1_MXIPC_0_DATA1_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_0_LOCK_STATUS */
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_ACQUIRED_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_0_LOCK_STATUS_MXIPC_0_LOCK_STATUS_ACQUIRED_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_1_ACQUIRE */
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_SUCCESS_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_ACQUIRE_MXIPC_1_ACQUIRE_SUCCESS_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_1_RELEASE */
#define BTSS_DATA_RAM_IPC_MXIPC_1_RELEASE_MXIPC_1_RELEASE_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_RELEASE_MXIPC_1_RELEASE_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_1_NOTIFY */
#define BTSS_DATA_RAM_IPC_MXIPC_1_NOTIFY_MXIPC_1_NOTIFY_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_NOTIFY_MXIPC_1_NOTIFY_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_1_DATA0 */
#define BTSS_DATA_RAM_IPC_MXIPC_1_DATA0_MXIPC_1_DATA0_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_DATA0_MXIPC_1_DATA0_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_1_DATA1 */
#define BTSS_DATA_RAM_IPC_MXIPC_1_DATA1_MXIPC_1_DATA1_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_DATA1_MXIPC_1_DATA1_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_1_LOCK_STATUS */
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_ACQUIRED_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_1_LOCK_STATUS_MXIPC_1_LOCK_STATUS_ACQUIRED_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_2_ACQUIRE */
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_SUCCESS_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_ACQUIRE_MXIPC_2_ACQUIRE_SUCCESS_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_2_RELEASE */
#define BTSS_DATA_RAM_IPC_MXIPC_2_RELEASE_MXIPC_2_RELEASE_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_RELEASE_MXIPC_2_RELEASE_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_2_NOTIFY */
#define BTSS_DATA_RAM_IPC_MXIPC_2_NOTIFY_MXIPC_2_NOTIFY_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_NOTIFY_MXIPC_2_NOTIFY_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_2_DATA0 */
#define BTSS_DATA_RAM_IPC_MXIPC_2_DATA0_MXIPC_2_DATA0_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_DATA0_MXIPC_2_DATA0_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_2_DATA1 */
#define BTSS_DATA_RAM_IPC_MXIPC_2_DATA1_MXIPC_2_DATA1_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_DATA1_MXIPC_2_DATA1_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_2_LOCK_STATUS */
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_ACQUIRED_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_2_LOCK_STATUS_MXIPC_2_LOCK_STATUS_ACQUIRED_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_3_ACQUIRE */
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_SUCCESS_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_ACQUIRE_MXIPC_3_ACQUIRE_SUCCESS_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_3_RELEASE */
#define BTSS_DATA_RAM_IPC_MXIPC_3_RELEASE_MXIPC_3_RELEASE_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_RELEASE_MXIPC_3_RELEASE_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_3_NOTIFY */
#define BTSS_DATA_RAM_IPC_MXIPC_3_NOTIFY_MXIPC_3_NOTIFY_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_NOTIFY_MXIPC_3_NOTIFY_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_3_DATA0 */
#define BTSS_DATA_RAM_IPC_MXIPC_3_DATA0_MXIPC_3_DATA0_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_DATA0_MXIPC_3_DATA0_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_3_DATA1 */
#define BTSS_DATA_RAM_IPC_MXIPC_3_DATA1_MXIPC_3_DATA1_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_DATA1_MXIPC_3_DATA1_Msk 0xFFFFFFFFUL
/* BTSS_DATA_RAM_IPC.MXIPC_3_LOCK_STATUS */
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_P_Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_P_Msk 0x1UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_NS_Pos 1UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_NS_Msk 0x2UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_PC_Pos 4UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_PC_Msk 0xF0UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_MS_Pos 8UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_MS_Msk 0xFF00UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_ACQUIRED_Pos 31UL
#define BTSS_DATA_RAM_IPC_MXIPC_3_LOCK_STATUS_MXIPC_3_LOCK_STATUS_ACQUIRED_Msk 0x80000000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_0 */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MXIPC_INTR_0_MXIPC_INTR_0_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MXIPC_INTR_0_MXIPC_INTR_0_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MXIPC_INTR_0_MXIPC_INTR_0_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MXIPC_INTR_0_MXIPC_INTR_0_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_0_SET */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_MXIPC_INTR_0_SET_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_0_MASK */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_MXIPC_INTR_0_MASK_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_0_MASKED */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_MXIPC_INTR_0_MASKED_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_1 */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MXIPC_INTR_1_MXIPC_INTR_1_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MXIPC_INTR_1_MXIPC_INTR_1_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MXIPC_INTR_1_MXIPC_INTR_1_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MXIPC_INTR_1_MXIPC_INTR_1_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_1_SET */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_MXIPC_INTR_1_SET_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_1_MASK */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_MXIPC_INTR_1_MASK_NOTIFY_Msk 0xFFFF0000UL
/* BTSS_DATA_RAM_IPC.MXIPC_INTR_1_MASKED */
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_RELEASE________Pos 0UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_RELEASE________Msk 0xFFFFUL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_NOTIFY_Pos 16UL
#define BTSS_DATA_RAM_IPC_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_MXIPC_INTR_1_MASKED_NOTIFY_Msk 0xFFFF0000UL


/* BTSS_DRIVER.GPIODATA */
#define BTSS_DRIVER_GPIODATA_GPIODATA_Pos       0UL
#define BTSS_DRIVER_GPIODATA_GPIODATA_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_0 */
#define BTSS_DRIVER_GPIODATA_0_GPIODATA_0_Pos   0UL
#define BTSS_DRIVER_GPIODATA_0_GPIODATA_0_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_1 */
#define BTSS_DRIVER_GPIODATA_1_GPIODATA_1_Pos   0UL
#define BTSS_DRIVER_GPIODATA_1_GPIODATA_1_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_2 */
#define BTSS_DRIVER_GPIODATA_2_GPIODATA_2_Pos   0UL
#define BTSS_DRIVER_GPIODATA_2_GPIODATA_2_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_3 */
#define BTSS_DRIVER_GPIODATA_3_GPIODATA_3_Pos   0UL
#define BTSS_DRIVER_GPIODATA_3_GPIODATA_3_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_4 */
#define BTSS_DRIVER_GPIODATA_4_GPIODATA_4_Pos   0UL
#define BTSS_DRIVER_GPIODATA_4_GPIODATA_4_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_5 */
#define BTSS_DRIVER_GPIODATA_5_GPIODATA_5_Pos   0UL
#define BTSS_DRIVER_GPIODATA_5_GPIODATA_5_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_6 */
#define BTSS_DRIVER_GPIODATA_6_GPIODATA_6_Pos   0UL
#define BTSS_DRIVER_GPIODATA_6_GPIODATA_6_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODATA_7 */
#define BTSS_DRIVER_GPIODATA_7_GPIODATA_7_Pos   0UL
#define BTSS_DRIVER_GPIODATA_7_GPIODATA_7_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.GPIODIR */
#define BTSS_DRIVER_GPIODIR_GPIODIR_Pos         0UL
#define BTSS_DRIVER_GPIODIR_GPIODIR_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOIS */
#define BTSS_DRIVER_GPIOIS_GPIOIS_Pos           0UL
#define BTSS_DRIVER_GPIOIS_GPIOIS_Msk           0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOIBE */
#define BTSS_DRIVER_GPIOIBE_GPIOIBE_Pos         0UL
#define BTSS_DRIVER_GPIOIBE_GPIOIBE_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOIEV */
#define BTSS_DRIVER_GPIOIEV_GPIOIEV_Pos         0UL
#define BTSS_DRIVER_GPIOIEV_GPIOIEV_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOIE */
#define BTSS_DRIVER_GPIOIE_GPIOIE_Pos           0UL
#define BTSS_DRIVER_GPIOIE_GPIOIE_Msk           0xFFFFFFFFUL
/* BTSS_DRIVER.GPIORIS */
#define BTSS_DRIVER_GPIORIS_GPIORIS_Pos         0UL
#define BTSS_DRIVER_GPIORIS_GPIORIS_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOMIS */
#define BTSS_DRIVER_GPIOMIS_GPIOMIS_Pos         0UL
#define BTSS_DRIVER_GPIOMIS_GPIOMIS_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOIC */
#define BTSS_DRIVER_GPIOIC_GPIOIC_Pos           0UL
#define BTSS_DRIVER_GPIOIC_GPIOIC_Msk           0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOAFSEL */
#define BTSS_DRIVER_GPIOAFSEL_GPIOAFSEL_Pos     0UL
#define BTSS_DRIVER_GPIOAFSEL_GPIOAFSEL_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITCR */
#define BTSS_DRIVER_GPIOITCR_GPIOITCR_Pos       0UL
#define BTSS_DRIVER_GPIOITCR_GPIOITCR_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITIP1 */
#define BTSS_DRIVER_GPIOITIP1_GPIOITIP1_Pos     0UL
#define BTSS_DRIVER_GPIOITIP1_GPIOITIP1_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITIP2 */
#define BTSS_DRIVER_GPIOITIP2_GPIOITIP2_Pos     0UL
#define BTSS_DRIVER_GPIOITIP2_GPIOITIP2_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITOP1 */
#define BTSS_DRIVER_GPIOITOP1_GPIOITOP1_Pos     0UL
#define BTSS_DRIVER_GPIOITOP1_GPIOITOP1_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITOP2 */
#define BTSS_DRIVER_GPIOITOP2_GPIOITOP2_Pos     0UL
#define BTSS_DRIVER_GPIOITOP2_GPIOITOP2_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOITOP3 */
#define BTSS_DRIVER_GPIOITOP3_GPIOITOP3_Pos     0UL
#define BTSS_DRIVER_GPIOITOP3_GPIOITOP3_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPERIPHID0 */
#define BTSS_DRIVER_GPIOPERIPHID0_GPIOPERIPHID0_Pos 0UL
#define BTSS_DRIVER_GPIOPERIPHID0_GPIOPERIPHID0_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPERIPHID1 */
#define BTSS_DRIVER_GPIOPERIPHID1_GPIOPERIPHID1_PARTNUMBER1_Pos 0UL
#define BTSS_DRIVER_GPIOPERIPHID1_GPIOPERIPHID1_PARTNUMBER1_Msk 0xFUL
#define BTSS_DRIVER_GPIOPERIPHID1_GPIOPERIPHID1_DESIGNER0_Pos 4UL
#define BTSS_DRIVER_GPIOPERIPHID1_GPIOPERIPHID1_DESIGNER0_Msk 0xF0UL
/* BTSS_DRIVER.GPIOPERIPHID2 */
#define BTSS_DRIVER_GPIOPERIPHID2_GPIOPERIPHID2_DESIGNER1_Pos 0UL
#define BTSS_DRIVER_GPIOPERIPHID2_GPIOPERIPHID2_DESIGNER1_Msk 0xFUL
#define BTSS_DRIVER_GPIOPERIPHID2_GPIOPERIPHID2_REVISION_Pos 4UL
#define BTSS_DRIVER_GPIOPERIPHID2_GPIOPERIPHID2_REVISION_Msk 0xF0UL
/* BTSS_DRIVER.GPIOPERIPHID3 */
#define BTSS_DRIVER_GPIOPERIPHID3_GPIOPERIPHID3_Pos 0UL
#define BTSS_DRIVER_GPIOPERIPHID3_GPIOPERIPHID3_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPCELLID0 */
#define BTSS_DRIVER_GPIOPCELLID0_GPIOPCELLID0_Pos 0UL
#define BTSS_DRIVER_GPIOPCELLID0_GPIOPCELLID0_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPCELLID1 */
#define BTSS_DRIVER_GPIOPCELLID1_GPIOPCELLID1_Pos 0UL
#define BTSS_DRIVER_GPIOPCELLID1_GPIOPCELLID1_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPCELLID2 */
#define BTSS_DRIVER_GPIOPCELLID2_GPIOPCELLID2_Pos 0UL
#define BTSS_DRIVER_GPIOPCELLID2_GPIOPCELLID2_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.GPIOPCELLID3 */
#define BTSS_DRIVER_GPIOPCELLID3_GPIOPCELLID3_Pos 0UL
#define BTSS_DRIVER_GPIOPCELLID3_GPIOPCELLID3_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TIMER1VALUE_MON */
#define BTSS_DRIVER_TIMER1VALUE_MON_TIMER1VALUE_MON_Pos 0UL
#define BTSS_DRIVER_TIMER1VALUE_MON_TIMER1VALUE_MON_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TIMER2VALUE_MON */
#define BTSS_DRIVER_TIMER2VALUE_MON_TIMER2VALUE_MON_Pos 0UL
#define BTSS_DRIVER_TIMER2VALUE_MON_TIMER2VALUE_MON_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.VERSION */
#define BTSS_DRIVER_VERSION_VERSION_Pos         0UL
#define BTSS_DRIVER_VERSION_VERSION_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.CR_GATE_OFF_BT_FW */
#define BTSS_DRIVER_CR_GATE_OFF_BT_FW_CR_GATE_OFF_BT_FW_Pos 0UL
#define BTSS_DRIVER_CR_GATE_OFF_BT_FW_CR_GATE_OFF_BT_FW_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.IDENTITY */
#define BTSS_DRIVER_IDENTITY_IDENTITY_Pos       0UL
#define BTSS_DRIVER_IDENTITY_IDENTITY_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.CFG */
#define BTSS_DRIVER_CFG_CFG_Pos                 0UL
#define BTSS_DRIVER_CFG_CFG_Msk                 0xFFFFFFFFUL
/* BTSS_DRIVER.TRANSMISSIONLENGTH */
#define BTSS_DRIVER_TRANSMISSIONLENGTH_TRANSMISSIONLENGTH_Pos 0UL
#define BTSS_DRIVER_TRANSMISSIONLENGTH_TRANSMISSIONLENGTH_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFOLEVEL */
#define BTSS_DRIVER_TXFIFOLEVEL_TXFIFOLEVEL_Pos 0UL
#define BTSS_DRIVER_TXFIFOLEVEL_TXFIFOLEVEL_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TXAELEVEL */
#define BTSS_DRIVER_TXAELEVEL_TXAELEVEL_Pos     0UL
#define BTSS_DRIVER_TXAELEVEL_TXAELEVEL_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.RXLENGTH */
#define BTSS_DRIVER_RXLENGTH_RXLENGTH_SPIFFY_RXLENGTH_Pos 0UL
#define BTSS_DRIVER_RXLENGTH_RXLENGTH_SPIFFY_RXLENGTH_Msk 0xFFFFUL
#define BTSS_DRIVER_RXLENGTH_RXLENGTH_SPIFFY_DINLENGTH_REG_Pos 16UL
#define BTSS_DRIVER_RXLENGTH_RXLENGTH_SPIFFY_DINLENGTH_REG_Msk 0xFFFF0000UL
/* BTSS_DRIVER.RXFIFOLEVEL */
#define BTSS_DRIVER_RXFIFOLEVEL_RXFIFOLEVEL_Pos 0UL
#define BTSS_DRIVER_RXFIFOLEVEL_RXFIFOLEVEL_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.RXAFLEVEL */
#define BTSS_DRIVER_RXAFLEVEL_RXAFLEVEL_Pos     0UL
#define BTSS_DRIVER_RXAFLEVEL_RXAFLEVEL_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.INTSTATUS */
#define BTSS_DRIVER_INTSTATUS_INTSTATUS_Pos     0UL
#define BTSS_DRIVER_INTSTATUS_INTSTATUS_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.INTENABLE */
#define BTSS_DRIVER_INTENABLE_INTENABLE_Pos     0UL
#define BTSS_DRIVER_INTENABLE_INTENABLE_Msk     0xFFFFFFFFUL
/* BTSS_DRIVER.STATUS */
#define BTSS_DRIVER_STATUS_STATUS_Pos           0UL
#define BTSS_DRIVER_STATUS_STATUS_Msk           0xFFFFFFFFUL
/* BTSS_DRIVER.CLOCKCFG */
#define BTSS_DRIVER_CLOCKCFG_CLOCKCFG_Pos       0UL
#define BTSS_DRIVER_CLOCKCFG_CLOCKCFG_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.DBICLENGTH */
#define BTSS_DRIVER_DBICLENGTH_DBICLENGTH_Pos   0UL
#define BTSS_DRIVER_DBICLENGTH_DBICLENGTH_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.QSPILENGTH */
#define BTSS_DRIVER_QSPILENGTH_QSPILENGTH_Pos   0UL
#define BTSS_DRIVER_QSPILENGTH_QSPILENGTH_Msk   0xFFFFFFFFUL
/* BTSS_DRIVER.AHBMASTER */
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_DIS_SCRAMBLE_8_Pos 8UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_DIS_SCRAMBLE_8_Msk 0x100UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_MISO_TEST_EN_9_Pos 9UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_MISO_TEST_EN_9_Msk 0x200UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_SPIMODE_10_Pos 10UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_SPIMODE_10_Msk 0xC00UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_SOFTRESET_12_Pos 12UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_SOFTRESET_12_Msk 0x1000UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_CSPOLARITY_13_Pos 13UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_CSPOLARITY_13_Msk 0x2000UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_ENABLE_16_Pos 16UL
#define BTSS_DRIVER_AHBMASTER_AHBMASTER_AHBM_ENABLE_16_Msk 0xFFFF0000UL
/* BTSS_DRIVER.AHBMASTER_CODE */
#define BTSS_DRIVER_AHBMASTER_CODE_AHBMASTER_CODE_Pos 0UL
#define BTSS_DRIVER_AHBMASTER_CODE_AHBMASTER_CODE_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TXTEST */
#define BTSS_DRIVER_TXTEST_TXTEST_Pos           0UL
#define BTSS_DRIVER_TXTEST_TXTEST_Msk           0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO0 */
#define BTSS_DRIVER_RXFIFO0_RXFIFO0_Pos         0UL
#define BTSS_DRIVER_RXFIFO0_RXFIFO0_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO1 */
#define BTSS_DRIVER_RXFIFO1_RXFIFO1_Pos         0UL
#define BTSS_DRIVER_RXFIFO1_RXFIFO1_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO2 */
#define BTSS_DRIVER_RXFIFO2_RXFIFO2_Pos         0UL
#define BTSS_DRIVER_RXFIFO2_RXFIFO2_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO3 */
#define BTSS_DRIVER_RXFIFO3_RXFIFO3_Pos         0UL
#define BTSS_DRIVER_RXFIFO3_RXFIFO3_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO4 */
#define BTSS_DRIVER_RXFIFO4_RXFIFO4_Pos         0UL
#define BTSS_DRIVER_RXFIFO4_RXFIFO4_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO5 */
#define BTSS_DRIVER_RXFIFO5_RXFIFO5_Pos         0UL
#define BTSS_DRIVER_RXFIFO5_RXFIFO5_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO6 */
#define BTSS_DRIVER_RXFIFO6_RXFIFO6_Pos         0UL
#define BTSS_DRIVER_RXFIFO6_RXFIFO6_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO7 */
#define BTSS_DRIVER_RXFIFO7_RXFIFO7_Pos         0UL
#define BTSS_DRIVER_RXFIFO7_RXFIFO7_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO8 */
#define BTSS_DRIVER_RXFIFO8_RXFIFO8_Pos         0UL
#define BTSS_DRIVER_RXFIFO8_RXFIFO8_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO9 */
#define BTSS_DRIVER_RXFIFO9_RXFIFO9_Pos         0UL
#define BTSS_DRIVER_RXFIFO9_RXFIFO9_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO10 */
#define BTSS_DRIVER_RXFIFO10_RXFIFO10_Pos       0UL
#define BTSS_DRIVER_RXFIFO10_RXFIFO10_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO11 */
#define BTSS_DRIVER_RXFIFO11_RXFIFO11_Pos       0UL
#define BTSS_DRIVER_RXFIFO11_RXFIFO11_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO12 */
#define BTSS_DRIVER_RXFIFO12_RXFIFO12_Pos       0UL
#define BTSS_DRIVER_RXFIFO12_RXFIFO12_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO13 */
#define BTSS_DRIVER_RXFIFO13_RXFIFO13_Pos       0UL
#define BTSS_DRIVER_RXFIFO13_RXFIFO13_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO14 */
#define BTSS_DRIVER_RXFIFO14_RXFIFO14_Pos       0UL
#define BTSS_DRIVER_RXFIFO14_RXFIFO14_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO15 */
#define BTSS_DRIVER_RXFIFO15_RXFIFO15_Pos       0UL
#define BTSS_DRIVER_RXFIFO15_RXFIFO15_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO0 */
#define BTSS_DRIVER_TXFIFO0_TXFIFO0_Pos         0UL
#define BTSS_DRIVER_TXFIFO0_TXFIFO0_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO1 */
#define BTSS_DRIVER_TXFIFO1_TXFIFO1_Pos         0UL
#define BTSS_DRIVER_TXFIFO1_TXFIFO1_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO2 */
#define BTSS_DRIVER_TXFIFO2_TXFIFO2_Pos         0UL
#define BTSS_DRIVER_TXFIFO2_TXFIFO2_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO3 */
#define BTSS_DRIVER_TXFIFO3_TXFIFO3_Pos         0UL
#define BTSS_DRIVER_TXFIFO3_TXFIFO3_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO4 */
#define BTSS_DRIVER_TXFIFO4_TXFIFO4_Pos         0UL
#define BTSS_DRIVER_TXFIFO4_TXFIFO4_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO5 */
#define BTSS_DRIVER_TXFIFO5_TXFIFO5_Pos         0UL
#define BTSS_DRIVER_TXFIFO5_TXFIFO5_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO6 */
#define BTSS_DRIVER_TXFIFO6_TXFIFO6_Pos         0UL
#define BTSS_DRIVER_TXFIFO6_TXFIFO6_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO7 */
#define BTSS_DRIVER_TXFIFO7_TXFIFO7_Pos         0UL
#define BTSS_DRIVER_TXFIFO7_TXFIFO7_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO8 */
#define BTSS_DRIVER_TXFIFO8_TXFIFO8_Pos         0UL
#define BTSS_DRIVER_TXFIFO8_TXFIFO8_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO9 */
#define BTSS_DRIVER_TXFIFO9_TXFIFO9_Pos         0UL
#define BTSS_DRIVER_TXFIFO9_TXFIFO9_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO10 */
#define BTSS_DRIVER_TXFIFO10_TXFIFO10_Pos       0UL
#define BTSS_DRIVER_TXFIFO10_TXFIFO10_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO11 */
#define BTSS_DRIVER_TXFIFO11_TXFIFO11_Pos       0UL
#define BTSS_DRIVER_TXFIFO11_TXFIFO11_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO12 */
#define BTSS_DRIVER_TXFIFO12_TXFIFO12_Pos       0UL
#define BTSS_DRIVER_TXFIFO12_TXFIFO12_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO13 */
#define BTSS_DRIVER_TXFIFO13_TXFIFO13_Pos       0UL
#define BTSS_DRIVER_TXFIFO13_TXFIFO13_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO14 */
#define BTSS_DRIVER_TXFIFO14_TXFIFO14_Pos       0UL
#define BTSS_DRIVER_TXFIFO14_TXFIFO14_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO15 */
#define BTSS_DRIVER_TXFIFO15_TXFIFO15_Pos       0UL
#define BTSS_DRIVER_TXFIFO15_TXFIFO15_Msk       0xFFFFFFFFUL
/* BTSS_DRIVER.RXFIFO_DATA */
#define BTSS_DRIVER_RXFIFO_DATA_RXFIFO_DATA_Pos 0UL
#define BTSS_DRIVER_RXFIFO_DATA_RXFIFO_DATA_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TXFIFO_DATA */
#define BTSS_DRIVER_TXFIFO_DATA_TXFIFO_DATA_Pos 0UL
#define BTSS_DRIVER_TXFIFO_DATA_TXFIFO_DATA_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.UMB_CTL */
#define BTSS_DRIVER_UMB_CTL_UMB_CTL_Pos         0UL
#define BTSS_DRIVER_UMB_CTL_UMB_CTL_Msk         0xFFFFFFFFUL
/* BTSS_DRIVER.UMB_1BYTE_ADR */
#define BTSS_DRIVER_UMB_1BYTE_ADR_UMB_1BYTE_ADR_Pos 0UL
#define BTSS_DRIVER_UMB_1BYTE_ADR_UMB_1BYTE_ADR_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.UMB_2BYTE_ADR */
#define BTSS_DRIVER_UMB_2BYTE_ADR_UMB_2BYTE_ADR_Pos 0UL
#define BTSS_DRIVER_UMB_2BYTE_ADR_UMB_2BYTE_ADR_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.UMB_3BYTE_ADR */
#define BTSS_DRIVER_UMB_3BYTE_ADR_UMB_3BYTE_ADR_Pos 0UL
#define BTSS_DRIVER_UMB_3BYTE_ADR_UMB_3BYTE_ADR_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.UMB_4BYTE_ADR */
#define BTSS_DRIVER_UMB_4BYTE_ADR_UMB_4BYTE_ADR_Pos 0UL
#define BTSS_DRIVER_UMB_4BYTE_ADR_UMB_4BYTE_ADR_Msk 0xFFFFFFFFUL
/* BTSS_DRIVER.TXGO_MODE */
#define BTSS_DRIVER_TXGO_MODE_TXGO_MODE_Pos     0UL
#define BTSS_DRIVER_TXGO_MODE_TXGO_MODE_Msk     0xFFFFFFFFUL


/* BTSS_FWONLY.TIMER1LOAD */
#define BTSS_FWONLY_TIMER1LOAD_TIMER1LOAD_Pos   0UL
#define BTSS_FWONLY_TIMER1LOAD_TIMER1LOAD_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1VALUE */
#define BTSS_FWONLY_TIMER1VALUE_TIMER1VALUE_Pos 0UL
#define BTSS_FWONLY_TIMER1VALUE_TIMER1VALUE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1CONTROL */
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_ONE_SHOT_COUNT_Pos 0UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_ONE_SHOT_COUNT_Msk 0x1UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_SIZE_Pos 1UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_SIZE_Msk 0x2UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_PRE_Pos 2UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_PRE_Msk 0xCUL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_INTERRUPT_ENABLE_Pos 5UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_INTERRUPT_ENABLE_Msk 0x20UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_MODE_Pos 6UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_MODE_Msk 0x40UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_ENABLE_Pos 7UL
#define BTSS_FWONLY_TIMER1CONTROL_TIMER1CONTROL_TIMER1_ENABLE_Msk 0x80UL
/* BTSS_FWONLY.TIMER1INTCLR */
#define BTSS_FWONLY_TIMER1INTCLR_TIMER1INTCLR_Pos 0UL
#define BTSS_FWONLY_TIMER1INTCLR_TIMER1INTCLR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1RIS */
#define BTSS_FWONLY_TIMER1RIS_TIMER1RIS_Pos     0UL
#define BTSS_FWONLY_TIMER1RIS_TIMER1RIS_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1MIS */
#define BTSS_FWONLY_TIMER1MIS_TIMER1MIS_Pos     0UL
#define BTSS_FWONLY_TIMER1MIS_TIMER1MIS_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1BGLOAD */
#define BTSS_FWONLY_TIMER1BGLOAD_TIMER1BGLOAD_Pos 0UL
#define BTSS_FWONLY_TIMER1BGLOAD_TIMER1BGLOAD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER1TEST */
#define BTSS_FWONLY_TIMER1TEST_TIMER1TEST_Pos   0UL
#define BTSS_FWONLY_TIMER1TEST_TIMER1TEST_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2LOAD */
#define BTSS_FWONLY_TIMER2LOAD_TIMER2LOAD_Pos   0UL
#define BTSS_FWONLY_TIMER2LOAD_TIMER2LOAD_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2VALUE */
#define BTSS_FWONLY_TIMER2VALUE_TIMER2VALUE_Pos 0UL
#define BTSS_FWONLY_TIMER2VALUE_TIMER2VALUE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2CONTROL */
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_ONE_SHOT_COUNT_Pos 0UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_ONE_SHOT_COUNT_Msk 0x1UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_SIZE_Pos 1UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_SIZE_Msk 0x2UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_PRE_Pos 2UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_PRE_Msk 0xCUL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_INTERRUPT_ENABLE_Pos 5UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_INTERRUPT_ENABLE_Msk 0x20UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_MODE_Pos 6UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_MODE_Msk 0x40UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_ENABLE_Pos 7UL
#define BTSS_FWONLY_TIMER2CONTROL_TIMER2CONTROL_TIMER2_ENABLE_Msk 0x80UL
/* BTSS_FWONLY.TIMER2INTCLR */
#define BTSS_FWONLY_TIMER2INTCLR_TIMER2INTCLR_Pos 0UL
#define BTSS_FWONLY_TIMER2INTCLR_TIMER2INTCLR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2RIS */
#define BTSS_FWONLY_TIMER2RIS_TIMER2RIS_Pos     0UL
#define BTSS_FWONLY_TIMER2RIS_TIMER2RIS_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2MIS */
#define BTSS_FWONLY_TIMER2MIS_TIMER2MIS_Pos     0UL
#define BTSS_FWONLY_TIMER2MIS_TIMER2MIS_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2BGLOAD */
#define BTSS_FWONLY_TIMER2BGLOAD_TIMER2BGLOAD_Pos 0UL
#define BTSS_FWONLY_TIMER2BGLOAD_TIMER2BGLOAD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TIMER2TEST */
#define BTSS_FWONLY_TIMER2TEST_TIMER2TEST_Pos   0UL
#define BTSS_FWONLY_TIMER2TEST_TIMER2TEST_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TIMERITCR */
#define BTSS_FWONLY_TIMERITCR_TIMERITCR_Pos     0UL
#define BTSS_FWONLY_TIMERITCR_TIMERITCR_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TIMERITOP */
#define BTSS_FWONLY_TIMERITOP_TIMERITOP_Pos     0UL
#define BTSS_FWONLY_TIMERITOP_TIMERITOP_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TPERIPHID0 */
#define BTSS_FWONLY_TPERIPHID0_TPERIPHID0_Pos   0UL
#define BTSS_FWONLY_TPERIPHID0_TPERIPHID0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TPERIPHID1 */
#define BTSS_FWONLY_TPERIPHID1_TPERIPHID1_Pos   0UL
#define BTSS_FWONLY_TPERIPHID1_TPERIPHID1_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TPERIPHID2 */
#define BTSS_FWONLY_TPERIPHID2_TPERIPHID2_Pos   0UL
#define BTSS_FWONLY_TPERIPHID2_TPERIPHID2_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TPERIPHID3 */
#define BTSS_FWONLY_TPERIPHID3_TPERIPHID3_Pos   0UL
#define BTSS_FWONLY_TPERIPHID3_TPERIPHID3_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.TPCELLID0 */
#define BTSS_FWONLY_TPCELLID0_TPCELLID0_Pos     0UL
#define BTSS_FWONLY_TPCELLID0_TPCELLID0_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TPCELLID1 */
#define BTSS_FWONLY_TPCELLID1_TPCELLID1_Pos     0UL
#define BTSS_FWONLY_TPCELLID1_TPCELLID1_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TPCELLID2 */
#define BTSS_FWONLY_TPCELLID2_TPCELLID2_Pos     0UL
#define BTSS_FWONLY_TPCELLID2_TPCELLID2_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.TPCELLID3 */
#define BTSS_FWONLY_TPCELLID3_TPCELLID3_Pos     0UL
#define BTSS_FWONLY_TPCELLID3_TPCELLID3_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.CR_JTMODE_STATUS */
#define BTSS_FWONLY_CR_JTMODE_STATUS_CR_JTMODE_STATUS_Pos 0UL
#define BTSS_FWONLY_CR_JTMODE_STATUS_CR_JTMODE_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_LPO_TIM_CTL */
#define BTSS_FWONLY_CR_LPO_TIM_CTL_CR_LPO_TIM_CTL_Pos 0UL
#define BTSS_FWONLY_CR_LPO_TIM_CTL_CR_LPO_TIM_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_ERR_EST_CNT */
#define BTSS_FWONLY_CR_ERR_EST_CNT_CR_ERR_EST_CNT_Pos 0UL
#define BTSS_FWONLY_CR_ERR_EST_CNT_CR_ERR_EST_CNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_ERR_RESULT */
#define BTSS_FWONLY_CR_ERR_RESULT_CR_ERR_RESULT_Pos 0UL
#define BTSS_FWONLY_CR_ERR_RESULT_CR_ERR_RESULT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_ERR_EN */
#define BTSS_FWONLY_CR_ERR_EN_CR_ERR_EN_Pos     0UL
#define BTSS_FWONLY_CR_ERR_EN_CR_ERR_EN_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.CR_ERR_OVR_VAL */
#define BTSS_FWONLY_CR_ERR_OVR_VAL_CR_ERR_OVR_VAL_Pos 0UL
#define BTSS_FWONLY_CR_ERR_OVR_VAL_CR_ERR_OVR_VAL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_ERR_FORMAT */
#define BTSS_FWONLY_CR_ERR_FORMAT_CR_ERR_FORMAT_Pos 0UL
#define BTSS_FWONLY_CR_ERR_FORMAT_CR_ERR_FORMAT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_HIDOFF_DUR_TRK_CTL */
#define BTSS_FWONLY_CR_HIDOFF_DUR_TRK_CTL_CR_HIDOFF_DUR_TRK_CTL_Pos 0UL
#define BTSS_FWONLY_CR_HIDOFF_DUR_TRK_CTL_CR_HIDOFF_DUR_TRK_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_NATPCLK_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_PCLK_SNAPPED_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_PCLK_SNAPPED_Msk 0x1FFUL
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_CLK_SNAP_EN_RO_Pos 9UL
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_CLK_SNAP_EN_RO_Msk 0x200UL
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_CLK_SNAPPED_STATUS_Pos 10UL
#define BTSS_FWONLY_SR_HIDOFF_NATPCLK_SNAP_SR_HIDOFF_NATPCLK_SNAP_NAT_CLK_SNAPPED_STATUS_Msk 0x400UL
/* BTSS_FWONLY.SR_HIDOFF_NATCLK_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_NATCLK_SNAP_SR_HIDOFF_NATCLK_SNAP_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_NATCLK_SNAP_SR_HIDOFF_NATCLK_SNAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_AUTOPCLK_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_NAT_PCLK_SNAPPED_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_NAT_PCLK_SNAPPED_Msk 0x1FFUL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAP_EN_Pos 9UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAP_EN_Msk 0x200UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAPPED_STATUS_Pos 10UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAPPED_STATUS_Msk 0x400UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_SLEEP_ABORT_STATUS_Pos 11UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_SLEEP_ABORT_STATUS_Msk 0x800UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_SNAP_MASK_Pos 12UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_SNAP_MASK_Msk 0x1000UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAPPED_STATUS_1_Pos 13UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPCLK_SNAP_SR_HIDOFF_AUTOPCLK_SNAP_CTS_CLK_SNAPPED_STATUS_1_Msk 0x2000UL
/* BTSS_FWONLY.SR_HIDOFF_AUTOCLK_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_AUTOCLK_SNAP_SR_HIDOFF_AUTOCLK_SNAP_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOCLK_SNAP_SR_HIDOFF_AUTOCLK_SNAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RTCCLK_SNAPPED_1 */
#define BTSS_FWONLY_RTCCLK_SNAPPED_1_RTCCLK_SNAPPED_1_Pos 0UL
#define BTSS_FWONLY_RTCCLK_SNAPPED_1_RTCCLK_SNAPPED_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_TIMER1_SNAP0 */
#define BTSS_FWONLY_SR_HIDOFF_TIMER1_SNAP0_SR_HIDOFF_TIMER1_SNAP0_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_TIMER1_SNAP0_SR_HIDOFF_TIMER1_SNAP0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_TIMER2_SNAP0 */
#define BTSS_FWONLY_SR_HIDOFF_TIMER2_SNAP0_SR_HIDOFF_TIMER2_SNAP0_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_TIMER2_SNAP0_SR_HIDOFF_TIMER2_SNAP0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_NATPSLOT_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_PSLOT_SNAPPED_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_PSLOT_SNAPPED_Msk 0x3FFUL
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_CLK_SNAP_EN_RO_Pos 10UL
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_CLK_SNAP_EN_RO_Msk 0x400UL
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_CLK_SNAPPED_STATUS_Pos 11UL
#define BTSS_FWONLY_SR_HIDOFF_NATPSLOT_SNAP_SR_HIDOFF_NATPSLOT_SNAP_NAT_CLK_SNAPPED_STATUS_Msk 0x800UL
/* BTSS_FWONLY.SR_HIDOFF_NATSLOT_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_NATSLOT_SNAP_SR_HIDOFF_NATSLOT_SNAP_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_NATSLOT_SNAP_SR_HIDOFF_NATSLOT_SNAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_HIDOFF_AUTOPSLOT_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_NAT_PSLOT_SNAPPED_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_NAT_PSLOT_SNAPPED_Msk 0x3FFUL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_CLK_SNAP_EN_Pos 10UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_CLK_SNAP_EN_Msk 0x400UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_CLK_SNAPPED_STATUS_Pos 11UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_CTS_CLK_SNAPPED_STATUS_Msk 0x800UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_SLEEP_ABORT_STATUS_Pos 12UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_SLEEP_ABORT_STATUS_Msk 0x1000UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_SNAP_MASK_Pos 13UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOPSLOT_SNAP_SR_HIDOFF_AUTOPSLOT_SNAP_SNAP_MASK_Msk 0x2000UL
/* BTSS_FWONLY.SR_HIDOFF_AUTOSLOT_SNAP */
#define BTSS_FWONLY_SR_HIDOFF_AUTOSLOT_SNAP_SR_HIDOFF_AUTOSLOT_SNAP_Pos 0UL
#define BTSS_FWONLY_SR_HIDOFF_AUTOSLOT_SNAP_SR_HIDOFF_AUTOSLOT_SNAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_NATIVE_CLK_32BITS_SNAP */
#define BTSS_FWONLY_SR_NATIVE_CLK_32BITS_SNAP_SR_NATIVE_CLK_32BITS_SNAP_Pos 0UL
#define BTSS_FWONLY_SR_NATIVE_CLK_32BITS_SNAP_SR_NATIVE_CLK_32BITS_SNAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_PALDO_EN */
#define BTSS_FWONLY_CR_PALDO_EN_CR_PALDO_EN_Pos 0UL
#define BTSS_FWONLY_CR_PALDO_EN_CR_PALDO_EN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.NFC_SCRATCH_PAD1 */
#define BTSS_FWONLY_NFC_SCRATCH_PAD1_NFC_SCRATCH_PAD1_Pos 0UL
#define BTSS_FWONLY_NFC_SCRATCH_PAD1_NFC_SCRATCH_PAD1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CR_SCOPE_GATE_CTL */
#define BTSS_FWONLY_CR_SCOPE_GATE_CTL_CR_SCOPE_GATE_CTL_Pos 0UL
#define BTSS_FWONLY_CR_SCOPE_GATE_CTL_CR_SCOPE_GATE_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WLAN_MEM_SEL */
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_WLAN_MEM_SEL_Pos 0UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_WLAN_MEM_SEL_Msk 0x7UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_FMPLL_ONLY_ON_Pos 3UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_FMPLL_ONLY_ON_Msk 0x8UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_CLOCK_DIV_BYPASS_EN_Pos 4UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_CLOCK_DIV_BYPASS_EN_Msk 0x10UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_CLOCK_DIV_BYPASS_FM_Pos 5UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_CLOCK_DIV_BYPASS_FM_Msk 0x20UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_WLAN_SFT_RST_Pos 6UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_WLAN_SFT_RST_Msk 0x40UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_AXI_CLK_SEL_Pos 7UL
#define BTSS_FWONLY_WLAN_MEM_SEL_WLAN_MEM_SEL_AXI_CLK_SEL_Msk 0x80UL
/* BTSS_FWONLY.CR_ROMODE_CFG */
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RADIO_ONLY_EN_Pos 0UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RADIO_ONLY_EN_Msk 0x1UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RBUS_MUX_SEL_Pos 1UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RBUS_MUX_SEL_Msk 0x1EUL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RBUS_RESET_Pos 5UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RBUS_RESET_Msk 0x20UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RADIO_LESS_EN_Pos 6UL
#define BTSS_FWONLY_CR_ROMODE_CFG_CR_ROMODE_CFG_CR_RADIO_LESS_EN_Msk 0x40UL
/* BTSS_FWONLY.FW_CFG_FW_LOCK */
#define BTSS_FWONLY_FW_CFG_FW_LOCK_FW_CFG_FW_LOCK_Pos 0UL
#define BTSS_FWONLY_FW_CFG_FW_LOCK_FW_CFG_FW_LOCK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_CFG_SPARE_0 */
#define BTSS_FWONLY_FW_CFG_SPARE_0_FW_CFG_SPARE_0_Pos 0UL
#define BTSS_FWONLY_FW_CFG_SPARE_0_FW_CFG_SPARE_0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_CFG_SPARE_1 */
#define BTSS_FWONLY_FW_CFG_SPARE_1_FW_CFG_SPARE_1_Pos 0UL
#define BTSS_FWONLY_FW_CFG_SPARE_1_FW_CFG_SPARE_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BT_AES_DAY_CNT */
#define BTSS_FWONLY_BT_AES_DAY_CNT_BT_AES_DAY_CNT_Pos 0UL
#define BTSS_FWONLY_BT_AES_DAY_CNT_BT_AES_DAY_CNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC_MATCH */
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_IDX1_Pos 0UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_IDX1_Msk 0x7UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_IDX2_Pos 3UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_IDX2_Msk 0x38UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_CLK_MATCH_Pos 6UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_CLK_MATCH_Msk 0xC0UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_COMP_RANGE_Pos 8UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_COMP_RANGE_Msk 0x300UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_EN_Pos 10UL
#define BTSS_FWONLY_PC_MATCH_PC_MATCH_PC_MATCH_EN_Msk 0x400UL
/* BTSS_FWONLY.PCX_PSLOTOFF */
#define BTSS_FWONLY_PCX_PSLOTOFF_PCX_PSLOTOFF_Pos 0UL
#define BTSS_FWONLY_PCX_PSLOTOFF_PCX_PSLOTOFF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_SLOTOFF */
#define BTSS_FWONLY_PCX_SLOTOFF_PCX_SLOTOFF_Pos 0UL
#define BTSS_FWONLY_PCX_SLOTOFF_PCX_SLOTOFF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PG_SLOTOFF */
#define BTSS_FWONLY_DC_PG_SLOTOFF_DC_PG_SLOTOFF_Pos 0UL
#define BTSS_FWONLY_DC_PG_SLOTOFF_DC_PG_SLOTOFF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_START_SLOT_CLK_CAP */
#define BTSS_FWONLY_TX_PACKET_START_SLOT_CLK_CAP_TX_PACKET_START_SLOT_CLK_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_START_SLOT_CLK_CAP_TX_PACKET_START_SLOT_CLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_START_PSLOT_PCLK_CAP */
#define BTSS_FWONLY_TX_PACKET_START_PSLOT_PCLK_CAP_TX_PACKET_START_PSLOT_PCLK_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_START_PSLOT_PCLK_CAP_TX_PACKET_START_PSLOT_PCLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_END_SLOT_CLK_CAP */
#define BTSS_FWONLY_TX_PACKET_END_SLOT_CLK_CAP_TX_PACKET_END_SLOT_CLK_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_END_SLOT_CLK_CAP_TX_PACKET_END_SLOT_CLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_END_PSLOT_PCLK_CAP */
#define BTSS_FWONLY_TX_PACKET_END_PSLOT_PCLK_CAP_TX_PACKET_END_PSLOT_PCLK_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_END_PSLOT_PCLK_CAP_TX_PACKET_END_PSLOT_PCLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_START_SLOT_CLK_CAP */
#define BTSS_FWONLY_RX_PACKET_START_SLOT_CLK_CAP_RX_PACKET_START_SLOT_CLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_START_SLOT_CLK_CAP_RX_PACKET_START_SLOT_CLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_START_PSLOT_PCLK_CAP */
#define BTSS_FWONLY_RX_PACKET_START_PSLOT_PCLK_CAP_RX_PACKET_START_PSLOT_PCLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_START_PSLOT_PCLK_CAP_RX_PACKET_START_PSLOT_PCLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_END_SLOT_CLK_CAP */
#define BTSS_FWONLY_RX_PACKET_END_SLOT_CLK_CAP_RX_PACKET_END_SLOT_CLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_END_SLOT_CLK_CAP_RX_PACKET_END_SLOT_CLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_END_PSLOT_PCLK_CAP */
#define BTSS_FWONLY_RX_PACKET_END_PSLOT_PCLK_CAP_RX_PACKET_END_PSLOT_PCLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_END_PSLOT_PCLK_CAP_RX_PACKET_END_PSLOT_PCLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_NBTC_PCLK */
#define BTSS_FWONLY_DC_NBTC_PCLK_DC_NBTC_PCLK_Pos 0UL
#define BTSS_FWONLY_DC_NBTC_PCLK_DC_NBTC_PCLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_NBTC_CLK */
#define BTSS_FWONLY_DC_NBTC_CLK_DC_NBTC_CLK_Pos 0UL
#define BTSS_FWONLY_DC_NBTC_CLK_DC_NBTC_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_NBTC_PSLOT */
#define BTSS_FWONLY_DC_NBTC_PSLOT_DC_NBTC_PSLOT_Pos 0UL
#define BTSS_FWONLY_DC_NBTC_PSLOT_DC_NBTC_PSLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_PCX2_PSLOT */
#define BTSS_FWONLY_PCX_PCX2_PSLOT_PCX_PCX2_PSLOT_PCX_PSLOT_CAP_Pos 0UL
#define BTSS_FWONLY_PCX_PCX2_PSLOT_PCX_PCX2_PSLOT_PCX_PSLOT_CAP_Msk 0x3FFUL
#define BTSS_FWONLY_PCX_PCX2_PSLOT_PCX_PCX2_PSLOT_PCX2_PSLOT_CAP_Pos 16UL
#define BTSS_FWONLY_PCX_PCX2_PSLOT_PCX_PCX2_PSLOT_PCX2_PSLOT_CAP_Msk 0x3FF0000UL
/* BTSS_FWONLY.PCX_SLOT */
#define BTSS_FWONLY_PCX_SLOT_PCX_SLOT_Pos       0UL
#define BTSS_FWONLY_PCX_SLOT_PCX_SLOT_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.DC_NBTC_SLOT */
#define BTSS_FWONLY_DC_NBTC_SLOT_DC_NBTC_SLOT_Pos 0UL
#define BTSS_FWONLY_DC_NBTC_SLOT_DC_NBTC_SLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_SLOT_NO_OFFSET */
#define BTSS_FWONLY_PCX_SLOT_NO_OFFSET_PCX_SLOT_NO_OFFSET_Pos 0UL
#define BTSS_FWONLY_PCX_SLOT_NO_OFFSET_PCX_SLOT_NO_OFFSET_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX2_SLOT */
#define BTSS_FWONLY_PCX2_SLOT_PCX2_SLOT_Pos     0UL
#define BTSS_FWONLY_PCX2_SLOT_PCX2_SLOT_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.PARK_CTL */
#define BTSS_FWONLY_PARK_CTL_PARK_CTL_Pos       0UL
#define BTSS_FWONLY_PARK_CTL_PARK_CTL_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_TIMER_CTL */
#define BTSS_FWONLY_PCX_TIMER_CTL_PCX_TIMER_CTL_Pos 0UL
#define BTSS_FWONLY_PCX_TIMER_CTL_PCX_TIMER_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MOD_CALC_CTL */
#define BTSS_FWONLY_MOD_CALC_CTL_MOD_CALC_CTL_Pos 0UL
#define BTSS_FWONLY_MOD_CALC_CTL_MOD_CALC_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.B_IN_AMODB1 */
#define BTSS_FWONLY_B_IN_AMODB1_B_IN_AMODB1_Pos 0UL
#define BTSS_FWONLY_B_IN_AMODB1_B_IN_AMODB1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.A_IN_AMODB1 */
#define BTSS_FWONLY_A_IN_AMODB1_A_IN_AMODB1_Pos 0UL
#define BTSS_FWONLY_A_IN_AMODB1_A_IN_AMODB1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.B_IN_AMODB2 */
#define BTSS_FWONLY_B_IN_AMODB2_B_IN_AMODB2_Pos 0UL
#define BTSS_FWONLY_B_IN_AMODB2_B_IN_AMODB2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.A_IN_AMODB2 */
#define BTSS_FWONLY_A_IN_AMODB2_A_IN_AMODB2_Pos 0UL
#define BTSS_FWONLY_A_IN_AMODB2_A_IN_AMODB2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_TIMER_VAL */
#define BTSS_FWONLY_PCX_TIMER_VAL_PCX_TIMER_VAL_Pos 0UL
#define BTSS_FWONLY_PCX_TIMER_VAL_PCX_TIMER_VAL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_N_PSLOT_OFT */
#define BTSS_FWONLY_DC_N_PSLOT_OFT_DC_N_PSLOT_OFT_Pos 0UL
#define BTSS_FWONLY_DC_N_PSLOT_OFT_DC_N_PSLOT_OFT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_N_SLOT_OFT */
#define BTSS_FWONLY_DC_N_SLOT_OFT_DC_N_SLOT_OFT_Pos 0UL
#define BTSS_FWONLY_DC_N_SLOT_OFT_DC_N_SLOT_OFT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC_ACSCD_LO */
#define BTSS_FWONLY_PC_ACSCD_LO_PC_ACSCD_LO_Pos 0UL
#define BTSS_FWONLY_PC_ACSCD_LO_PC_ACSCD_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC_ACSCD_HI */
#define BTSS_FWONLY_PC_ACSCD_HI_PC_ACSCD_HI_Pos 0UL
#define BTSS_FWONLY_PC_ACSCD_HI_PC_ACSCD_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_RECV_CTRL */
#define BTSS_FWONLY_EXT_SYNCH_RECV_CTRL_EXT_SYNCH_RECV_CTRL_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_RECV_CTRL_EXT_SYNCH_RECV_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_RECV_RISE_CLK */
#define BTSS_FWONLY_EXT_SYNCH_RECV_RISE_CLK_EXT_SYNCH_RECV_RISE_CLK_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_RECV_RISE_CLK_EXT_SYNCH_RECV_RISE_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_RECV_FALL_CLK */
#define BTSS_FWONLY_EXT_SYNCH_RECV_FALL_CLK_EXT_SYNCH_RECV_FALL_CLK_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_RECV_FALL_CLK_EXT_SYNCH_RECV_FALL_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_TRIGGER_BT_CLK */
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_CLK_EXT_SYNCH_TRIGGER_BT_CLK_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_CLK_EXT_SYNCH_TRIGGER_BT_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_TRIGGER_BT_PCLK */
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_Msk 0x1FFUL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_SNAP_ST_Pos 9UL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_TRIGGER_BT_PCLK_EXT_SYNCH_SNAP_ST_Msk 0x200UL
/* BTSS_FWONLY.EXT_SYNCH_RECV_RISE_SLOT */
#define BTSS_FWONLY_EXT_SYNCH_RECV_RISE_SLOT_EXT_SYNCH_RECV_RISE_SLOT_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_RECV_RISE_SLOT_EXT_SYNCH_RECV_RISE_SLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_RECV_FALL_SLOT */
#define BTSS_FWONLY_EXT_SYNCH_RECV_FALL_SLOT_EXT_SYNCH_RECV_FALL_SLOT_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_RECV_FALL_SLOT_EXT_SYNCH_RECV_FALL_SLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC_CLK_REACHED */
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_TRGT_PCLK_Pos 0UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_TRGT_PCLK_Msk 0x1FFUL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_TRGT_CLK_Pos 9UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_TRGT_CLK_Msk 0x600UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_RCHD_Pos 11UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_RCHD_Msk 0x800UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_RCHD_IDX_Pos 12UL
#define BTSS_FWONLY_PC_CLK_REACHED_PC_CLK_REACHED_PC_CLK_RCHD_IDX_Msk 0x7000UL
/* BTSS_FWONLY.TASK_IND2 */
#define BTSS_FWONLY_TASK_IND2_TASK_IND2_TASK_IND2_Pos 0UL
#define BTSS_FWONLY_TASK_IND2_TASK_IND2_TASK_IND2_Msk 0x1UL
#define BTSS_FWONLY_TASK_IND2_TASK_IND2_TASK_IND2_31_1_Pos 1UL
#define BTSS_FWONLY_TASK_IND2_TASK_IND2_TASK_IND2_31_1_Msk 0xFFFFFFFEUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_0 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_Msk 0x1UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_31_1_Pos 1UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_CIPHER_CALC_CFG_0_31_1_Msk 0xFFFFFFFEUL
/* BTSS_FWONLY.LCU_DEBUG_CTRL */
#define BTSS_FWONLY_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_Msk 0x1UL
#define BTSS_FWONLY_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_31_1_Pos 1UL
#define BTSS_FWONLY_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_LCU_DEBUG_CTRL_31_1_Msk 0xFFFFFFFEUL
/* BTSS_FWONLY.DC_WIN_PKT2 */
#define BTSS_FWONLY_DC_WIN_PKT2_DC_WIN_PKT2_DC_WIN_PKT2_Pos 0UL
#define BTSS_FWONLY_DC_WIN_PKT2_DC_WIN_PKT2_DC_WIN_PKT2_Msk 0x7FFFFFFFUL
#define BTSS_FWONLY_DC_WIN_PKT2_DC_WIN_PKT2_RXPU_TXCON_STATUS_Pos 31UL
#define BTSS_FWONLY_DC_WIN_PKT2_DC_WIN_PKT2_RXPU_TXCON_STATUS_Msk 0x80000000UL
/* BTSS_FWONLY.PCX_LAST_SYNCTR */
#define BTSS_FWONLY_PCX_LAST_SYNCTR_PCX_LAST_SYNCTR_Pos 0UL
#define BTSS_FWONLY_PCX_LAST_SYNCTR_PCX_LAST_SYNCTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_PBTCLK */
#define BTSS_FWONLY_PCX_PBTCLK_PCX_PBTCLK_Pos   0UL
#define BTSS_FWONLY_PCX_PBTCLK_PCX_PBTCLK_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_BTCLK */
#define BTSS_FWONLY_PCX_BTCLK_PCX_BTCLK_Pos     0UL
#define BTSS_FWONLY_PCX_BTCLK_PCX_BTCLK_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_BTCLK_NO_OFFSET */
#define BTSS_FWONLY_PCX_BTCLK_NO_OFFSET_PCX_BTCLK_NO_OFFSET_Pos 0UL
#define BTSS_FWONLY_PCX_BTCLK_NO_OFFSET_PCX_BTCLK_NO_OFFSET_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX2_PBTCLK */
#define BTSS_FWONLY_PCX2_PBTCLK_PCX2_PBTCLK_Pos 0UL
#define BTSS_FWONLY_PCX2_PBTCLK_PCX2_PBTCLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX2_BTCLK */
#define BTSS_FWONLY_PCX2_BTCLK_PCX2_BTCLK_Pos   0UL
#define BTSS_FWONLY_PCX2_BTCLK_PCX2_BTCLK_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.FW_CLK_GATE_EN */
#define BTSS_FWONLY_FW_CLK_GATE_EN_FW_CLK_GATE_EN_Pos 0UL
#define BTSS_FWONLY_FW_CLK_GATE_EN_FW_CLK_GATE_EN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_START_NCLK_32BITS_CAP */
#define BTSS_FWONLY_TX_PACKET_START_NCLK_32BITS_CAP_TX_PACKET_START_NCLK_32BITS_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_START_NCLK_32BITS_CAP_TX_PACKET_START_NCLK_32BITS_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_PACKET_END_NCLK_32BITS_CAP */
#define BTSS_FWONLY_TX_PACKET_END_NCLK_32BITS_CAP_TX_PACKET_END_NCLK_32BITS_CAP_Pos 0UL
#define BTSS_FWONLY_TX_PACKET_END_NCLK_32BITS_CAP_TX_PACKET_END_NCLK_32BITS_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_START_NCLK_32BITS_CAP */
#define BTSS_FWONLY_RX_PACKET_START_NCLK_32BITS_CAP_RX_PACKET_START_NCLK_32BITS_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_START_NCLK_32BITS_CAP_RX_PACKET_START_NCLK_32BITS_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_PACKET_END_NCLK_32BITS_CAP */
#define BTSS_FWONLY_RX_PACKET_END_NCLK_32BITS_CAP_RX_PACKET_END_NCLK_32BITS_CAP_Pos 0UL
#define BTSS_FWONLY_RX_PACKET_END_NCLK_32BITS_CAP_RX_PACKET_END_NCLK_32BITS_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_FSM_CLOSE_NCLK_32BITS_CAP */
#define BTSS_FWONLY_RX_FSM_CLOSE_NCLK_32BITS_CAP_RX_FSM_CLOSE_NCLK_32BITS_CAP_Pos 0UL
#define BTSS_FWONLY_RX_FSM_CLOSE_NCLK_32BITS_CAP_RX_FSM_CLOSE_NCLK_32BITS_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_FSM_CLOSE_SLOT_CLK_CAP */
#define BTSS_FWONLY_RX_FSM_CLOSE_SLOT_CLK_CAP_RX_FSM_CLOSE_SLOT_CLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_FSM_CLOSE_SLOT_CLK_CAP_RX_FSM_CLOSE_SLOT_CLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RX_FSM_CLOSE_PSLOT_PCLK_CAP */
#define BTSS_FWONLY_RX_FSM_CLOSE_PSLOT_PCLK_CAP_RX_FSM_CLOSE_PSLOT_PCLK_CAP_Pos 0UL
#define BTSS_FWONLY_RX_FSM_CLOSE_PSLOT_PCLK_CAP_RX_FSM_CLOSE_PSLOT_PCLK_CAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.AMODB1 */
#define BTSS_FWONLY_AMODB1_AMODB1_AMODB1_Pos    0UL
#define BTSS_FWONLY_AMODB1_AMODB1_AMODB1_Msk    0xFFFFUL
#define BTSS_FWONLY_AMODB1_AMODB1_AMODB1_READY_Pos 16UL
#define BTSS_FWONLY_AMODB1_AMODB1_AMODB1_READY_Msk 0x10000UL
/* BTSS_FWONLY.AMODB2 */
#define BTSS_FWONLY_AMODB2_AMODB2_AMODB2_Pos    0UL
#define BTSS_FWONLY_AMODB2_AMODB2_AMODB2_Msk    0xFFFFUL
#define BTSS_FWONLY_AMODB2_AMODB2_AMODB2_READY_Pos 16UL
#define BTSS_FWONLY_AMODB2_AMODB2_AMODB2_READY_Msk 0x10000UL
/* BTSS_FWONLY.TX_POWER */
#define BTSS_FWONLY_TX_POWER_TX_POWER_Pos       0UL
#define BTSS_FWONLY_TX_POWER_TX_POWER_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.TX_POWER_SEL1 */
#define BTSS_FWONLY_TX_POWER_SEL1_TX_POWER_SEL1_Pos 0UL
#define BTSS_FWONLY_TX_POWER_SEL1_TX_POWER_SEL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_POWER_SEL2 */
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN0_Pos 0UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN0_Msk 0x7FUL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN0_LEVEL_Pos 7UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN0_LEVEL_Msk 0x80UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN1_Pos 8UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN1_Msk 0x7F00UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN1_LEVEL_Pos 15UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN1_LEVEL_Msk 0x8000UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN2_Pos 16UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN2_Msk 0x7F0000UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN2_LEVEL_Pos 23UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN2_LEVEL_Msk 0x800000UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN3_Pos 24UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN3_Msk 0x7F000000UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN3_LEVEL_Pos 31UL
#define BTSS_FWONLY_TX_POWER_SEL2_TX_POWER_SEL2_FCHAN3_LEVEL_Msk 0x80000000UL
/* BTSS_FWONLY.TASK_IND */
#define BTSS_FWONLY_TASK_IND_TASK_IND_CONCURRENT_EN_Pos 0UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CONCURRENT_EN_Msk 0x1UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CONCURRENT_ST_Pos 1UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CONCURRENT_ST_Msk 0x2UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_WHITE_LIST_SEL_Pos 2UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_WHITE_LIST_SEL_Msk 0xCUL
#define BTSS_FWONLY_TASK_IND_TASK_IND_ACTIVE_SCAN_Pos 4UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_ACTIVE_SCAN_Msk 0x10UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_SEPARATE_WL_EN_Pos 5UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_SEPARATE_WL_EN_Msk 0x20UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CRC_MEM_CLR_Pos 6UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CRC_MEM_CLR_Msk 0x40UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CHECK_CRC_EN_Pos 7UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_CHECK_CRC_EN_Msk 0x80UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_MAX_MATCH_NO_Pos 8UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_MAX_MATCH_NO_Msk 0xFF00UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_USE_HW_RPA_RESLV_Pos 16UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_USE_HW_RPA_RESLV_Msk 0x10000UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_WIB_CRC_FILTER_NO_WL_EN_Pos 17UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_WIB_CRC_FILTER_NO_WL_EN_Msk 0x20000UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_RXADDR_ECO_DISABLE_Pos 18UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_RXADDR_ECO_DISABLE_Msk 0xC0000UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_BLACK_LIST_ATTR_EN_Pos 20UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_BLACK_LIST_ATTR_EN_Msk 0x100000UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_TASK_IND_31_21_Pos 21UL
#define BTSS_FWONLY_TASK_IND_TASK_IND_TASK_IND_31_21_Msk 0xFFE00000UL
/* BTSS_FWONLY.REMOTE_COUNTER */
#define BTSS_FWONLY_REMOTE_COUNTER_REMOTE_COUNTER_Pos 0UL
#define BTSS_FWONLY_REMOTE_COUNTER_REMOTE_COUNTER_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.COUNTR_THRELD */
#define BTSS_FWONLY_COUNTR_THRELD_COUNTR_THRELD_Pos 0UL
#define BTSS_FWONLY_COUNTR_THRELD_COUNTR_THRELD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RTX_FIFO_CTL */
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_RTX_FIFO_CTL_Pos 0UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_RTX_FIFO_CTL_Msk 0x3UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_WIDE_INT_WIDTH_EN_Pos 2UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_WIDE_INT_WIDTH_EN_Msk 0x4UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_SELCDCSYNC_Pos 3UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_SELCDCSYNC_Msk 0x8UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_HDR_OK_RST_SLOT_CNT_EN_Pos 4UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_HDR_OK_RST_SLOT_CNT_EN_Msk 0x10UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_RX_PYLD_END_ENA_N_Pos 5UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_RX_PYLD_END_ENA_N_Msk 0x20UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_NPCLK_ALIGN_DISABLE_Pos 6UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_NPCLK_ALIGN_DISABLE_Msk 0x40UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_TRUE_SLV_EN_Pos 7UL
#define BTSS_FWONLY_RTX_FIFO_CTL_RTX_FIFO_CTL_TRUE_SLV_EN_Msk 0x80UL
/* BTSS_FWONLY.DI_TEST_CTL */
#define BTSS_FWONLY_DI_TEST_CTL_DI_TEST_CTL_Pos 0UL
#define BTSS_FWONLY_DI_TEST_CTL_DI_TEST_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_RF_CTL0 */
#define BTSS_FWONLY_DI_RF_CTL0_DI_RF_CTL0_Pos   0UL
#define BTSS_FWONLY_DI_RF_CTL0_DI_RF_CTL0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.DI_RF_CTL1 */
#define BTSS_FWONLY_DI_RF_CTL1_DI_RF_CTL1_Pos   0UL
#define BTSS_FWONLY_DI_RF_CTL1_DI_RF_CTL1_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TMODE_CTL */
#define BTSS_FWONLY_DI_TMODE_CTL_DI_TMODE_CTL_Pos 0UL
#define BTSS_FWONLY_DI_TMODE_CTL_DI_TMODE_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TMODE_RX_HF */
#define BTSS_FWONLY_DI_TMODE_RX_HF_DI_TMODE_RX_HF_Pos 0UL
#define BTSS_FWONLY_DI_TMODE_RX_HF_DI_TMODE_RX_HF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TMODE_TX_HF */
#define BTSS_FWONLY_DI_TMODE_TX_HF_DI_TMODE_TX_HF_Pos 0UL
#define BTSS_FWONLY_DI_TMODE_TX_HF_DI_TMODE_TX_HF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TX_PATTERN */
#define BTSS_FWONLY_DI_TX_PATTERN_DI_TX_PATTERN_Pos 0UL
#define BTSS_FWONLY_DI_TX_PATTERN_DI_TX_PATTERN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TX_PATTERN_SEL */
#define BTSS_FWONLY_DI_TX_PATTERN_SEL_DI_TX_PATTERN_SEL_Pos 0UL
#define BTSS_FWONLY_DI_TX_PATTERN_SEL_DI_TX_PATTERN_SEL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_SRI_JTAG_ACCESS */
#define BTSS_FWONLY_DC_SRI_JTAG_ACCESS_DC_SRI_JTAG_ACCESS_Pos 0UL
#define BTSS_FWONLY_DC_SRI_JTAG_ACCESS_DC_SRI_JTAG_ACCESS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PHY_STATUS_INT_EN */
#define BTSS_FWONLY_PHY_STATUS_INT_EN_PHY_STATUS_INT_EN_Pos 0UL
#define BTSS_FWONLY_PHY_STATUS_INT_EN_PHY_STATUS_INT_EN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FSM_INTRP_ENABLE */
#define BTSS_FWONLY_FSM_INTRP_ENABLE_FSM_INTRP_ENABLE_Pos 0UL
#define BTSS_FWONLY_FSM_INTRP_ENABLE_FSM_INTRP_ENABLE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_STATUS_INT_EN */
#define BTSS_FWONLY_ECI_STATUS_INT_EN_ECI_STATUS_INT_EN_Pos 0UL
#define BTSS_FWONLY_ECI_STATUS_INT_EN_ECI_STATUS_INT_EN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_DUAL_EDGE */
#define BTSS_FWONLY_ECI_DUAL_EDGE_ECI_DUAL_EDGE_Pos 0UL
#define BTSS_FWONLY_ECI_DUAL_EDGE_ECI_DUAL_EDGE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_EDGTR_MODE */
#define BTSS_FWONLY_ECI_EDGTR_MODE_ECI_EDGTR_MODE_Pos 0UL
#define BTSS_FWONLY_ECI_EDGTR_MODE_ECI_EDGTR_MODE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_INT_MASK */
#define BTSS_FWONLY_ECI_INT_MASK_ECI_INT_MASK_Pos 0UL
#define BTSS_FWONLY_ECI_INT_MASK_ECI_INT_MASK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_STATUS_INT_EN_B */
#define BTSS_FWONLY_ECI_STATUS_INT_EN_B_ECI_STATUS_INT_EN_B_Pos 0UL
#define BTSS_FWONLY_ECI_STATUS_INT_EN_B_ECI_STATUS_INT_EN_B_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_DUAL_EDGE_B */
#define BTSS_FWONLY_ECI_DUAL_EDGE_B_ECI_DUAL_EDGE_B_Pos 0UL
#define BTSS_FWONLY_ECI_DUAL_EDGE_B_ECI_DUAL_EDGE_B_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_EDGTR_MODE_B */
#define BTSS_FWONLY_ECI_EDGTR_MODE_B_ECI_EDGTR_MODE_B_Pos 0UL
#define BTSS_FWONLY_ECI_EDGTR_MODE_B_ECI_EDGTR_MODE_B_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ECI_INT_MASK_B */
#define BTSS_FWONLY_ECI_INT_MASK_B_ECI_INT_MASK_B_Pos 0UL
#define BTSS_FWONLY_ECI_INT_MASK_B_ECI_INT_MASK_B_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.GCI_REG_TIMEOUT */
#define BTSS_FWONLY_GCI_REG_TIMEOUT_GCI_REG_TIMEOUT_Pos 0UL
#define BTSS_FWONLY_GCI_REG_TIMEOUT_GCI_REG_TIMEOUT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_SRI_RF_CTL0 */
#define BTSS_FWONLY_DC_SRI_RF_CTL0_DC_SRI_RF_CTL0_Pos 0UL
#define BTSS_FWONLY_DC_SRI_RF_CTL0_DC_SRI_RF_CTL0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_SRI_RF_CTL1 */
#define BTSS_FWONLY_DC_SRI_RF_CTL1_DC_SRI_RF_CTL1_Pos 0UL
#define BTSS_FWONLY_DC_SRI_RF_CTL1_DC_SRI_RF_CTL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_T_PA_DOWN */
#define BTSS_FWONLY_DC_T_PA_DOWN_DC_T_PA_DOWN_Pos 0UL
#define BTSS_FWONLY_DC_T_PA_DOWN_DC_T_PA_DOWN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_FHOUT */
#define BTSS_FWONLY_DC_FHOUT_DC_FHOUT_Pos       0UL
#define BTSS_FWONLY_DC_FHOUT_DC_FHOUT_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.DC_FK_REMAP */
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_UP_FK_REMAP_Pos 0UL
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_UP_FK_REMAP_Msk 0xFFUL
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_LLR_REMAP0_Pos 8UL
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_LLR_REMAP0_Msk 0xFF00UL
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_LLR_REMAP1_Pos 16UL
#define BTSS_FWONLY_DC_FK_REMAP_DC_FK_REMAP_LLR_REMAP1_Msk 0xFF0000UL
/* BTSS_FWONLY.DC_MISC_CTL */
#define BTSS_FWONLY_DC_MISC_CTL_DC_MISC_CTL_Pos 0UL
#define BTSS_FWONLY_DC_MISC_CTL_DC_MISC_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_X_CLK */
#define BTSS_FWONLY_DC_X_CLK_DC_X_CLK_Pos       0UL
#define BTSS_FWONLY_DC_X_CLK_DC_X_CLK_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.ENCRYPTION_KEY0 */
#define BTSS_FWONLY_ENCRYPTION_KEY0_ENCRYPTION_KEY0_Pos 0UL
#define BTSS_FWONLY_ENCRYPTION_KEY0_ENCRYPTION_KEY0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ENCRYPTION_KEY1 */
#define BTSS_FWONLY_ENCRYPTION_KEY1_ENCRYPTION_KEY1_Pos 0UL
#define BTSS_FWONLY_ENCRYPTION_KEY1_ENCRYPTION_KEY1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ENCRYPTION_KEY2 */
#define BTSS_FWONLY_ENCRYPTION_KEY2_ENCRYPTION_KEY2_Pos 0UL
#define BTSS_FWONLY_ENCRYPTION_KEY2_ENCRYPTION_KEY2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ENCRYPTION_KEY3 */
#define BTSS_FWONLY_ENCRYPTION_KEY3_ENCRYPTION_KEY3_Pos 0UL
#define BTSS_FWONLY_ENCRYPTION_KEY3_ENCRYPTION_KEY3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SCOPE_CFG_2 */
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZB_REQ_FROM_GCI_GPIO_POLARITY_Pos 0UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZB_REQ_FROM_GCI_GPIO_POLARITY_Msk 0x1UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZB_PRI_FROM_GCI_GPIO_POLARITY_Pos 1UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZB_PRI_FROM_GCI_GPIO_POLARITY_Msk 0x2UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_SCOPE_CFG_RSRV_Pos 2UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_SCOPE_CFG_RSRV_Msk 0x3CUL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZBPRI_LATCH_TIME_Pos 6UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_ZBPRI_LATCH_TIME_Msk 0xFC0UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_SCOPE_DBG_Pos 12UL
#define BTSS_FWONLY_SCOPE_CFG_2_SCOPE_CFG_2_SCOPE_DBG_Msk 0x7FFF000UL
/* BTSS_FWONLY.SCOPE_CFG_0 */
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_SCOPE_EN_Pos 0UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_SCOPE_EN_Msk 0x1UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_HP_PREEMPT_ENABLE_Pos 1UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_HP_PREEMPT_ENABLE_Msk 0x2UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_LP_PREEMPT_ENABLE_Pos 2UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_LP_PREEMPT_ENABLE_Msk 0x4UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_PRI_HW_OVERRIDE_EN_Pos 3UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_PRI_HW_OVERRIDE_EN_Msk 0x8UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_PRI_HW_OVERRIDE_VALUE_Pos 4UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_PRI_HW_OVERRIDE_VALUE_Msk 0x30UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_OVERRIDE_EN_Pos 6UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_OVERRIDE_EN_Msk 0x40UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_OVERRIDE_VALUE_Pos 7UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_OVERRIDE_VALUE_Msk 0x80UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_PRI_OVERRIDE_EN_Pos 8UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_PRI_OVERRIDE_EN_Msk 0x100UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_PRI_OVERRIDE_VALUE_Pos 9UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_PRI_OVERRIDE_VALUE_Msk 0x200UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT2GCI_HW_SCOPE_SEL1_Pos 10UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT2GCI_HW_SCOPE_SEL1_Msk 0x400UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT2GCI_HW_SCOPE_SEL2_Pos 11UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT2GCI_HW_SCOPE_SEL2_Msk 0x800UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_OVERRIDE_EN_Pos 12UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_OVERRIDE_EN_Msk 0x1000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_OVERRIDE_VALUE_Pos 13UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_OVERRIDE_VALUE_Msk 0x2000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_POLARITY_Pos 14UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_REQ_POLARITY_Msk 0x4000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_OVERRIDE_EN_Pos 15UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_OVERRIDE_EN_Msk 0x8000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_OVERRIDE_VALUE_Pos 16UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_OVERRIDE_VALUE_Msk 0x10000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_POLARITY_Pos 17UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_RX_POLARITY_Msk 0x20000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_OVERRIDE_EN_Pos 18UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_OVERRIDE_EN_Msk 0x40000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_OVERRIDE_VALUE_Pos 19UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_OVERRIDE_VALUE_Msk 0x80000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_POLARITY_Pos 20UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BTCX_BT_TX_POLARITY_Msk 0x100000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_OVERRIDE_EN_Pos 21UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_OVERRIDE_EN_Msk 0x200000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_OVERRIDE_VALUE_Pos 22UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_OVERRIDE_VALUE_Msk 0x400000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_OVERRIDE_EN_Pos 23UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_OVERRIDE_EN_Msk 0x800000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_OVERRIDE_VALUE_Pos 24UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_OVERRIDE_VALUE_Msk 0x1000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_Pos 25UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_Msk 0x2000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_Pos 26UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_Msk 0x4000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_POLARITY_Pos 27UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_BT_GRANT_POLARITY_Msk 0x8000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_POLARITY_Pos 28UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_GRANT_POLARITY_Msk 0x10000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_TOOLONG_OVERRIDE_EN_Pos 29UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_TOOLONG_OVERRIDE_EN_Msk 0x20000000UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_TOOLONG_OVERRIDE_VALUE_Pos 30UL
#define BTSS_FWONLY_SCOPE_CFG_0_SCOPE_CFG_0_ZB_REQ_TOOLONG_OVERRIDE_VALUE_Msk 0x40000000UL
/* BTSS_FWONLY.SCOPE_CFG_1 */
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_GRANT_TIMER_VALUE_Pos 0UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_GRANT_TIMER_VALUE_Msk 0xFFUL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_ZB_GRANT_TIMER_VALUE_Pos 8UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_ZB_GRANT_TIMER_VALUE_Msk 0xFF00UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_ZB_REQ_TOOLONG_TIMER_VALUE_Pos 16UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_ZB_REQ_TOOLONG_TIMER_VALUE_Msk 0xFF0000UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_TX_PRI_Pos 24UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_TX_PRI_Msk 0x3000000UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_RX_PRI_Pos 26UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_BT_RX_PRI_Msk 0xC000000UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_QUICK_KILL_BTTX_EN_Pos 28UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_QUICK_KILL_BTTX_EN_Msk 0x10000000UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_SCOPE_STATE_MODE_Pos 29UL
#define BTSS_FWONLY_SCOPE_CFG_1_SCOPE_CFG_1_SCOPE_STATE_MODE_Msk 0x20000000UL
/* BTSS_FWONLY.LCU_DEBUG_STAT */
#define BTSS_FWONLY_LCU_DEBUG_STAT_LCU_DEBUG_STAT_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_STAT_LCU_DEBUG_STAT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY0 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY0_LCU_DEBUG_HISTORY0_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY0_LCU_DEBUG_HISTORY0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY1 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY1_LCU_DEBUG_HISTORY1_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY1_LCU_DEBUG_HISTORY1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY2 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY2_LCU_DEBUG_HISTORY2_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY2_LCU_DEBUG_HISTORY2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY3 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY3_LCU_DEBUG_HISTORY3_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY3_LCU_DEBUG_HISTORY3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY4 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY4_LCU_DEBUG_HISTORY4_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY4_LCU_DEBUG_HISTORY4_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY5 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY5_LCU_DEBUG_HISTORY5_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY5_LCU_DEBUG_HISTORY5_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY6 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY6_LCU_DEBUG_HISTORY6_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY6_LCU_DEBUG_HISTORY6_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LCU_DEBUG_HISTORY7 */
#define BTSS_FWONLY_LCU_DEBUG_HISTORY7_LCU_DEBUG_HISTORY7_Pos 0UL
#define BTSS_FWONLY_LCU_DEBUG_HISTORY7_LCU_DEBUG_HISTORY7_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_NCLK_CTL */
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_NCLK_CTL_Pos 0UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_NCLK_CTL_Msk 0x1UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BTSCLK_LDX_Pos 1UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BTSCLK_LDX_Msk 0x2UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_LD_IMMEDIATE_Pos 2UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_LD_IMMEDIATE_Msk 0x4UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_ADV_STATUS_CLR_Pos 4UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_DC_ADV_STATUS_CLR_Msk 0x10UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_REALIGN_CTL_Pos 5UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_REALIGN_CTL_Msk 0x7E0UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_SCLK_ALIGN_STATUS_CLR_Pos 17UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_SCLK_ALIGN_STATUS_CLR_Msk 0x20000UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_SCLK_ADV_STATUS_CLR_Pos 18UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_SCLK_ADV_STATUS_CLR_Msk 0x40000UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_NCLK_ADV_STATUS_CLR_Pos 19UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_NCLK_ADV_STATUS_CLR_Msk 0x80000UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BT_CLK_ECO_ENABLE_Pos 20UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BT_CLK_ECO_ENABLE_Msk 0x100000UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BT_CLK_ECO_ENABLE2_Pos 24UL
#define BTSS_FWONLY_DC_NCLK_CTL_DC_NCLK_CTL_BT_CLK_ECO_ENABLE2_Msk 0x1000000UL
/* BTSS_FWONLY.SLOT_CTL */
#define BTSS_FWONLY_SLOT_CTL_SLOT_CTL_Pos       0UL
#define BTSS_FWONLY_SLOT_CTL_SLOT_CTL_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_CKOFF */
#define BTSS_FWONLY_PCX_CKOFF_PCX_CKOFF_Pos     0UL
#define BTSS_FWONLY_PCX_CKOFF_PCX_CKOFF_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PCXCLKDIFF */
#define BTSS_FWONLY_DC_PCXCLKDIFF_DC_PCXCLKDIFF_PCXCLK_SEL_Pos 0UL
#define BTSS_FWONLY_DC_PCXCLKDIFF_DC_PCXCLKDIFF_PCXCLK_SEL_Msk 0xFUL
#define BTSS_FWONLY_DC_PCXCLKDIFF_DC_PCXCLKDIFF_CLOCK_DIFF_Pos 4UL
#define BTSS_FWONLY_DC_PCXCLKDIFF_DC_PCXCLKDIFF_CLOCK_DIFF_Msk 0xFFFFFFF0UL
/* BTSS_FWONLY.DC_PCX_PCLKDIFF */
#define BTSS_FWONLY_DC_PCX_PCLKDIFF_DC_PCX_PCLKDIFF_PCX_PCLK_DIFF_CTRL_Pos 0UL
#define BTSS_FWONLY_DC_PCX_PCLKDIFF_DC_PCX_PCLKDIFF_PCX_PCLK_DIFF_CTRL_Msk 0xFFFFUL
#define BTSS_FWONLY_DC_PCX_PCLKDIFF_DC_PCX_PCLKDIFF_CLOCK_PHASE_DIFF_Pos 16UL
#define BTSS_FWONLY_DC_PCX_PCLKDIFF_DC_PCX_PCLKDIFF_CLOCK_PHASE_DIFF_Msk 0x1FF0000UL
/* BTSS_FWONLY.DC_SLOT_OFFSET */
#define BTSS_FWONLY_DC_SLOT_OFFSET_DC_SLOT_OFFSET_Pos 0UL
#define BTSS_FWONLY_DC_SLOT_OFFSET_DC_SLOT_OFFSET_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_RX_ANYTHING_TIME */
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_RTX_ANYTHING_ANYTIME_T_Pos 0UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_RTX_ANYTHING_ANYTIME_T_Msk 0x7FFUL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_EN_Pos 11UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_EN_Msk 0x800UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_EN_Pos 12UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_EN_Msk 0x1000UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_PC_SW_ANY_PHASE_EN_Pos 13UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_PC_SW_ANY_PHASE_EN_Msk 0x2000UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_OFFSET_Pos 14UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_OFFSET_Msk 0xC000UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANY_START_TIME_Pos 16UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_TX_RX_ANY_START_TIME_Msk 0x7FF0000UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_SAM_CTRL_Pos 27UL
#define BTSS_FWONLY_TX_RX_ANYTHING_TIME_TX_RX_ANYTHING_TIME_SAM_CTRL_Msk 0xF8000000UL
/* BTSS_FWONLY.DC_SMPL_CTL */
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_SLOT_SMPL_CTL_3_0_Pos 0UL
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_SLOT_SMPL_CTL_3_0_Msk 0xFUL
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_DC_AUTO_NEWCON_EN_Pos 4UL
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_DC_AUTO_NEWCON_EN_Msk 0x10UL
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_SLOT_SMPL_CTL_22_4_Pos 5UL
#define BTSS_FWONLY_DC_SMPL_CTL_DC_SMPL_CTL_SLOT_SMPL_CTL_22_4_Msk 0xFFFFE0UL
/* BTSS_FWONLY.SR_OP_STATE */
#define BTSS_FWONLY_SR_OP_STATE_SR_OP_STATE_Pos 0UL
#define BTSS_FWONLY_SR_OP_STATE_SR_OP_STATE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_LCU_SUBSTATE0 */
#define BTSS_FWONLY_DI_LCU_SUBSTATE0_DI_LCU_SUBSTATE0_Pos 0UL
#define BTSS_FWONLY_DI_LCU_SUBSTATE0_DI_LCU_SUBSTATE0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_LCU_SUBSTATE1 */
#define BTSS_FWONLY_DI_LCU_SUBSTATE1_DI_LCU_SUBSTATE1_Pos 0UL
#define BTSS_FWONLY_DI_LCU_SUBSTATE1_DI_LCU_SUBSTATE1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIMAX_CAP_PCLK */
#define BTSS_FWONLY_WIMAX_CAP_PCLK_WIMAX_CAP_PCLK_WIMAX_TXCONFX_ST_Pos 10UL
#define BTSS_FWONLY_WIMAX_CAP_PCLK_WIMAX_CAP_PCLK_WIMAX_TXCONFX_ST_Msk 0x400UL
#define BTSS_FWONLY_WIMAX_CAP_PCLK_WIMAX_CAP_PCLK_WIMAX_CTRL_20_0_Pos 11UL
#define BTSS_FWONLY_WIMAX_CAP_PCLK_WIMAX_CAP_PCLK_WIMAX_CTRL_20_0_Msk 0xFFFFF800UL
/* BTSS_FWONLY.PC0_HS_CAP_CLK */
#define BTSS_FWONLY_PC0_HS_CAP_CLK_PC0_HS_CAP_CLK_Pos 0UL
#define BTSS_FWONLY_PC0_HS_CAP_CLK_PC0_HS_CAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC1_HS_CAP_CLK */
#define BTSS_FWONLY_PC1_HS_CAP_CLK_PC1_HS_CAP_CLK_Pos 0UL
#define BTSS_FWONLY_PC1_HS_CAP_CLK_PC1_HS_CAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC2_HS_CAP_CLK */
#define BTSS_FWONLY_PC2_HS_CAP_CLK_PC2_HS_CAP_CLK_Pos 0UL
#define BTSS_FWONLY_PC2_HS_CAP_CLK_PC2_HS_CAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC3_HS_CAP_CLK */
#define BTSS_FWONLY_PC3_HS_CAP_CLK_PC3_HS_CAP_CLK_Pos 0UL
#define BTSS_FWONLY_PC3_HS_CAP_CLK_PC3_HS_CAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PC4_HS_CAP_CLK */
#define BTSS_FWONLY_PC4_HS_CAP_CLK_PC4_HS_CAP_CLK_Pos 0UL
#define BTSS_FWONLY_PC4_HS_CAP_CLK_PC4_HS_CAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_HOPST */
#define BTSS_FWONLY_DC_HOPST_DC_HOPST_Pos       0UL
#define BTSS_FWONLY_DC_HOPST_DC_HOPST_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.DC_N_CLK_OFT */
#define BTSS_FWONLY_DC_N_CLK_OFT_DC_N_CLK_OFT_Pos 0UL
#define BTSS_FWONLY_DC_N_CLK_OFT_DC_N_CLK_OFT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_N_PCLK_OFT */
#define BTSS_FWONLY_DC_N_PCLK_OFT_DC_N_PCLK_OFT_Pos 0UL
#define BTSS_FWONLY_DC_N_PCLK_OFT_DC_N_PCLK_OFT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_WIN_PKT0 */
#define BTSS_FWONLY_DC_WIN_PKT0_DC_WIN_PKT0_Pos 0UL
#define BTSS_FWONLY_DC_WIN_PKT0_DC_WIN_PKT0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_WIN_PKT1 */
#define BTSS_FWONLY_DC_WIN_PKT1_DC_WIN_PKT1_Pos 0UL
#define BTSS_FWONLY_DC_WIN_PKT1_DC_WIN_PKT1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_WIN_PKT3 */
#define BTSS_FWONLY_DC_WIN_PKT3_DC_WIN_PKT3_Pos 0UL
#define BTSS_FWONLY_DC_WIN_PKT3_DC_WIN_PKT3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_WIN_TXCONFX */
#define BTSS_FWONLY_DC_WIN_TXCONFX_DC_WIN_TXCONFX_Pos 0UL
#define BTSS_FWONLY_DC_WIN_TXCONFX_DC_WIN_TXCONFX_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TXCONFX_ST */
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_TXCONFX_ST_PRE_Pos 0UL
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_TXCONFX_ST_PRE_Msk 0x1UL
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_COEX_DATA_OUT_7_0_Pos 1UL
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_COEX_DATA_OUT_7_0_Msk 0x1FEUL
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_TXCONFX_ST_CTR_22_0_Pos 9UL
#define BTSS_FWONLY_TXCONFX_ST_TXCONFX_ST_TXCONFX_ST_CTR_22_0_Msk 0xFFFFFE00UL
/* BTSS_FWONLY.DC_ICOEX */
#define BTSS_FWONLY_DC_ICOEX_DC_ICOEX_Pos       0UL
#define BTSS_FWONLY_DC_ICOEX_DC_ICOEX_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.DC_ICOEX_FREQ0 */
#define BTSS_FWONLY_DC_ICOEX_FREQ0_DC_ICOEX_FREQ0_Pos 0UL
#define BTSS_FWONLY_DC_ICOEX_FREQ0_DC_ICOEX_FREQ0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_ICOEX_FREQ1 */
#define BTSS_FWONLY_DC_ICOEX_FREQ1_DC_ICOEX_FREQ1_Pos 0UL
#define BTSS_FWONLY_DC_ICOEX_FREQ1_DC_ICOEX_FREQ1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_ICOEX_FREQ2 */
#define BTSS_FWONLY_DC_ICOEX_FREQ2_DC_ICOEX_FREQ2_Pos 0UL
#define BTSS_FWONLY_DC_ICOEX_FREQ2_DC_ICOEX_FREQ2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_ICOEX_FREQ3 */
#define BTSS_FWONLY_DC_ICOEX_FREQ3_DC_ICOEX_FREQ3_Pos 0UL
#define BTSS_FWONLY_DC_ICOEX_FREQ3_DC_ICOEX_FREQ3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RPA_RESLV_STATUS_1 */
#define BTSS_FWONLY_RPA_RESLV_STATUS_1_RPA_RESLV_STATUS_1_Pos 0UL
#define BTSS_FWONLY_RPA_RESLV_STATUS_1_RPA_RESLV_STATUS_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RPA_RESLV_STATUS_2 */
#define BTSS_FWONLY_RPA_RESLV_STATUS_2_RPA_RESLV_STATUS_2_Pos 0UL
#define BTSS_FWONLY_RPA_RESLV_STATUS_2_RPA_RESLV_STATUS_2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SYS_CLK_CAPTD */
#define BTSS_FWONLY_SYS_CLK_CAPTD_SYS_CLK_CAPTD_Pos 0UL
#define BTSS_FWONLY_SYS_CLK_CAPTD_SYS_CLK_CAPTD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SYS_PCLK_CAPTD */
#define BTSS_FWONLY_SYS_PCLK_CAPTD_SYS_PCLK_CAPTD_Pos 0UL
#define BTSS_FWONLY_SYS_PCLK_CAPTD_SYS_PCLK_CAPTD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_SYNCH_WORD1_LO */
#define BTSS_FWONLY_FW_SYNCH_WORD1_LO_FW_SYNCH_WORD1_LO_Pos 0UL
#define BTSS_FWONLY_FW_SYNCH_WORD1_LO_FW_SYNCH_WORD1_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_SYNCH_WORD1_HI */
#define BTSS_FWONLY_FW_SYNCH_WORD1_HI_FW_SYNCH_WORD1_HI_Pos 0UL
#define BTSS_FWONLY_FW_SYNCH_WORD1_HI_FW_SYNCH_WORD1_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_SYNCH_WORD2_LO */
#define BTSS_FWONLY_FW_SYNCH_WORD2_LO_FW_SYNCH_WORD2_LO_Pos 0UL
#define BTSS_FWONLY_FW_SYNCH_WORD2_LO_FW_SYNCH_WORD2_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.FW_SYNCH_WORD2_HI */
#define BTSS_FWONLY_FW_SYNCH_WORD2_HI_FW_SYNCH_WORD2_HI_Pos 0UL
#define BTSS_FWONLY_FW_SYNCH_WORD2_HI_FW_SYNCH_WORD2_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LTE_SNAP_CTRL */
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_FRAME_SNAP_CTRL_Pos 0UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_FRAME_SNAP_CTRL_Msk 0xFUL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_MWS_RX_SNAP_CTRL_Pos 4UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_MWS_RX_SNAP_CTRL_Msk 0xF0UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_MWS_TX_SNAP_CTRL_Pos 8UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_MWS_TX_SNAP_CTRL_Msk 0xF00UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_FRAME_SYNC_SEL_Pos 12UL
#define BTSS_FWONLY_LTE_SNAP_CTRL_LTE_SNAP_CTRL_LTE_FRAME_SYNC_SEL_Msk 0x1000UL
/* BTSS_FWONLY.LTE_FRAME_SNAP_CLK */
#define BTSS_FWONLY_LTE_FRAME_SNAP_CLK_LTE_FRAME_SNAP_CLK_Pos 0UL
#define BTSS_FWONLY_LTE_FRAME_SNAP_CLK_LTE_FRAME_SNAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LTE_MWS_RX_SNAP_CLK */
#define BTSS_FWONLY_LTE_MWS_RX_SNAP_CLK_LTE_MWS_RX_SNAP_CLK_Pos 0UL
#define BTSS_FWONLY_LTE_MWS_RX_SNAP_CLK_LTE_MWS_RX_SNAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LTE_MWS_TX_SNAP_CLK */
#define BTSS_FWONLY_LTE_MWS_TX_SNAP_CLK_LTE_MWS_TX_SNAP_CLK_Pos 0UL
#define BTSS_FWONLY_LTE_MWS_TX_SNAP_CLK_LTE_MWS_TX_SNAP_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LTE_SNAP_PCLK */
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_FRAME_SNAP_PCLK_8_0_Pos 0UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_FRAME_SNAP_PCLK_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_FRAME_SYNC_SNAP_Pos 9UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_FRAME_SYNC_SNAP_Msk 0x200UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_RX_SNAP_PCLK_8_0_Pos 10UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_RX_SNAP_PCLK_8_0_Msk 0x7FC00UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_RX_SNAP_Pos 19UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_RX_SNAP_Msk 0x80000UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_TX_SNAP_PCLK_8_0_Pos 20UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_TX_SNAP_PCLK_8_0_Msk 0x1FF00000UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_TX_SNAP_Pos 29UL
#define BTSS_FWONLY_LTE_SNAP_PCLK_LTE_SNAP_PCLK_LTE_MWS_TX_SNAP_Msk 0x20000000UL
/* BTSS_FWONLY.LTE_COEX_WIN0 */
#define BTSS_FWONLY_LTE_COEX_WIN0_LTE_COEX_WIN0_Pos 0UL
#define BTSS_FWONLY_LTE_COEX_WIN0_LTE_COEX_WIN0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LTE_COEX_WIN1 */
#define BTSS_FWONLY_LTE_COEX_WIN1_LTE_COEX_WIN1_Pos 0UL
#define BTSS_FWONLY_LTE_COEX_WIN1_LTE_COEX_WIN1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SYNCH_TRIGGER_OFFSET */
#define BTSS_FWONLY_SYNCH_TRIGGER_OFFSET_SYNCH_TRIGGER_OFFSET_Pos 0UL
#define BTSS_FWONLY_SYNCH_TRIGGER_OFFSET_SYNCH_TRIGGER_OFFSET_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_TRIGGER_SLOT */
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_SLOT_EXT_SYNCH_TRIGGER_SLOT_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_SLOT_EXT_SYNCH_TRIGGER_SLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.EXT_SYNCH_TRIGGER_PSLOT */
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_PSLOT_EXT_SYNCH_TRIGGER_PSLOT_Pos 0UL
#define BTSS_FWONLY_EXT_SYNCH_TRIGGER_PSLOT_EXT_SYNCH_TRIGGER_PSLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_TRIGGER_CFG */
#define BTSS_FWONLY_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_Msk 0x3FFFFUL
#define BTSS_FWONLY_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_PROG_WARMUP_BITS_Pos 18UL
#define BTSS_FWONLY_PROG_BT_TRIGGER_CFG_PROG_BT_TRIGGER_CFG_PROG_WARMUP_BITS_Msk 0x3FC0000UL
/* BTSS_FWONLY.RTX_START_SEPARATE */
#define BTSS_FWONLY_RTX_START_SEPARATE_RTX_START_SEPARATE_Pos 0UL
#define BTSS_FWONLY_RTX_START_SEPARATE_RTX_START_SEPARATE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_N_CLK_WAKE_CNT */
#define BTSS_FWONLY_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_Pos 0UL
#define BTSS_FWONLY_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_Msk 0x1FFFFUL
#define BTSS_FWONLY_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_DC_N_PCLK_WAKE_CNT_Pos 17UL
#define BTSS_FWONLY_DC_N_CLK_WAKE_CNT_DC_N_CLK_WAKE_CNT_DC_N_PCLK_WAKE_CNT_Msk 0x3FE0000UL
/* BTSS_FWONLY.DC_ACODE_DLY */
#define BTSS_FWONLY_DC_ACODE_DLY_DC_ACODE_DLY_Pos 0UL
#define BTSS_FWONLY_DC_ACODE_DLY_DC_ACODE_DLY_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_CR_OP_ST_EN_CNT */
#define BTSS_FWONLY_DC_CR_OP_ST_EN_CNT_DC_CR_OP_ST_EN_CNT_Pos 0UL
#define BTSS_FWONLY_DC_CR_OP_ST_EN_CNT_DC_CR_OP_ST_EN_CNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_RTX_START_CNT */
#define BTSS_FWONLY_DC_RTX_START_CNT_DC_RTX_START_CNT_DC_RTX_START_CNT_Pos 0UL
#define BTSS_FWONLY_DC_RTX_START_CNT_DC_RTX_START_CNT_DC_RTX_START_CNT_Msk 0x1FFUL
#define BTSS_FWONLY_DC_RTX_START_CNT_DC_RTX_START_CNT_RTX_RF_START_OFFSET_Pos 16UL
#define BTSS_FWONLY_DC_RTX_START_CNT_DC_RTX_START_CNT_RTX_RF_START_OFFSET_Msk 0x1FF0000UL
/* BTSS_FWONLY.DC_PLL_EN_CNT */
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_DC_PLL_EN_CNT_Pos 0UL
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_DC_PLL_EN_CNT_Msk 0x1FFUL
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_RX_RF_START_DLY_Pos 16UL
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_RX_RF_START_DLY_Msk 0xFF0000UL
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_RXFSM_DLY_AMNT_Pos 24UL
#define BTSS_FWONLY_DC_PLL_EN_CNT_DC_PLL_EN_CNT_RXFSM_DLY_AMNT_Msk 0x7F000000UL
/* BTSS_FWONLY.GCI_COEX_OUT_MASK */
#define BTSS_FWONLY_GCI_COEX_OUT_MASK_GCI_COEX_OUT_MASK_Pos 0UL
#define BTSS_FWONLY_GCI_COEX_OUT_MASK_GCI_COEX_OUT_MASK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PG_CKOFF */
#define BTSS_FWONLY_DC_PG_CKOFF_DC_PG_CKOFF_Pos 0UL
#define BTSS_FWONLY_DC_PG_CKOFF_DC_PG_CKOFF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_INQ_CKOFF */
#define BTSS_FWONLY_DC_INQ_CKOFF_DC_INQ_CKOFF_Pos 0UL
#define BTSS_FWONLY_DC_INQ_CKOFF_DC_INQ_CKOFF_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_MSS_PC_INDX */
#define BTSS_FWONLY_DC_MSS_PC_INDX_DC_MSS_PC_INDX_Pos 0UL
#define BTSS_FWONLY_DC_MSS_PC_INDX_DC_MSS_PC_INDX_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PHY_STATUS */
#define BTSS_FWONLY_PHY_STATUS_PHY_STATUS_Pos   0UL
#define BTSS_FWONLY_PHY_STATUS_PHY_STATUS_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.SR_STATUS0 */
#define BTSS_FWONLY_SR_STATUS0_SR_STATUS0_Pos   0UL
#define BTSS_FWONLY_SR_STATUS0_SR_STATUS0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PC_CTX_IDX */
#define BTSS_FWONLY_DC_PC_CTX_IDX_DC_PC_CTX_IDX_Pos 0UL
#define BTSS_FWONLY_DC_PC_CTX_IDX_DC_PC_CTX_IDX_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_IND_D_PTR */
#define BTSS_FWONLY_DC_IND_D_PTR_DC_IND_D_PTR_Pos 0UL
#define BTSS_FWONLY_DC_IND_D_PTR_DC_IND_D_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RTX_DMA_CTL */
#define BTSS_FWONLY_RTX_DMA_CTL_RTX_DMA_CTL_RTX_DMA_CTL_Pos 0UL
#define BTSS_FWONLY_RTX_DMA_CTL_RTX_DMA_CTL_RTX_DMA_CTL_Msk 0x3FUL
#define BTSS_FWONLY_RTX_DMA_CTL_RTX_DMA_CTL_WIB_RTX_DMA_CTL_Pos 8UL
#define BTSS_FWONLY_RTX_DMA_CTL_RTX_DMA_CTL_WIB_RTX_DMA_CTL_Msk 0xFF00UL
/* BTSS_FWONLY.BPETS_CNTR1 */
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_ARMEVENTCAPTURE_Pos 0UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_ARMEVENTCAPTURE_Msk 0x1UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_ENABLEFALLINGEDGE_Pos 1UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_ENABLEFALLINGEDGE_Msk 0x2UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_RXEVENTSTART_Pos 2UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_RXEVENTSTART_Msk 0x4UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_TXDONESEL_Pos 3UL
#define BTSS_FWONLY_BPETS_CNTR1_BPETS_CNTR1_TXDONESEL_Msk 0x8UL
/* BTSS_FWONLY.BPETS_TXSTAMP */
#define BTSS_FWONLY_BPETS_TXSTAMP_BPETS_TXSTAMP_Pos 0UL
#define BTSS_FWONLY_BPETS_TXSTAMP_BPETS_TXSTAMP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BPETS_RXSTAMP */
#define BTSS_FWONLY_BPETS_RXSTAMP_BPETS_RXSTAMP_Pos 0UL
#define BTSS_FWONLY_BPETS_RXSTAMP_BPETS_RXSTAMP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BPETS_STAMPDELTA */
#define BTSS_FWONLY_BPETS_STAMPDELTA_BPETS_STAMPDELTA_Pos 0UL
#define BTSS_FWONLY_BPETS_STAMPDELTA_BPETS_STAMPDELTA_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BPL_SW_CNTL1 */
#define BTSS_FWONLY_BPL_SW_CNTL1_BPL_SW_CNTL1_BPL_SW_TX_CNTL_Pos 0UL
#define BTSS_FWONLY_BPL_SW_CNTL1_BPL_SW_CNTL1_BPL_SW_TX_CNTL_Msk 0x1UL
#define BTSS_FWONLY_BPL_SW_CNTL1_BPL_SW_CNTL1_BPL_SW_RX_CNTL_Pos 1UL
#define BTSS_FWONLY_BPL_SW_CNTL1_BPL_SW_CNTL1_BPL_SW_RX_CNTL_Msk 0x2UL
/* BTSS_FWONLY.ECI_STATUS */
#define BTSS_FWONLY_ECI_STATUS_ECI_STATUS_Pos   0UL
#define BTSS_FWONLY_ECI_STATUS_ECI_STATUS_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.SYNCH_WIN */
#define BTSS_FWONLY_SYNCH_WIN_SYNCH_WIN_Pos     0UL
#define BTSS_FWONLY_SYNCH_WIN_SYNCH_WIN_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.FW_SWITCH_CTL */
#define BTSS_FWONLY_FW_SWITCH_CTL_FW_SWITCH_CTL_Pos 0UL
#define BTSS_FWONLY_FW_SWITCH_CTL_FW_SWITCH_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.NATIVE_CLK_32BITS_CTRL1 */
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_EN_Pos 0UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_EN_Msk 0x1UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CLR_Pos 1UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CLR_Msk 0x2UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_OFFSET_LOAD_Pos 2UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_CTRL1_NATIVE_CLK_32BITS_OFFSET_LOAD_Msk 0x4UL
/* BTSS_FWONLY.NATIVE_CLK_32BITS_CTRL2 */
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL2_NATIVE_CLK_32BITS_CTRL2_Pos 0UL
#define BTSS_FWONLY_NATIVE_CLK_32BITS_CTRL2_NATIVE_CLK_32BITS_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT8_CFG */
#define BTSS_FWONLY_PROG_BT_INT8_CFG_PROG_BT_INT8_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT8_CFG_PROG_BT_INT8_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT9_CFG */
#define BTSS_FWONLY_PROG_BT_INT9_CFG_PROG_BT_INT9_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT9_CFG_PROG_BT_INT9_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT10_CFG */
#define BTSS_FWONLY_PROG_BT_INT10_CFG_PROG_BT_INT10_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT10_CFG_PROG_BT_INT10_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT11_CFG */
#define BTSS_FWONLY_PROG_BT_INT11_CFG_PROG_BT_INT11_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT11_CFG_PROG_BT_INT11_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT12_CFG */
#define BTSS_FWONLY_PROG_BT_INT12_CFG_PROG_BT_INT12_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT12_CFG_PROG_BT_INT12_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT13_CFG */
#define BTSS_FWONLY_PROG_BT_INT13_CFG_PROG_BT_INT13_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT13_CFG_PROG_BT_INT13_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT14_CFG */
#define BTSS_FWONLY_PROG_BT_INT14_CFG_PROG_BT_INT14_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT14_CFG_PROG_BT_INT14_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PROG_BT_INT15_CFG */
#define BTSS_FWONLY_PROG_BT_INT15_CFG_PROG_BT_INT15_CFG_Pos 0UL
#define BTSS_FWONLY_PROG_BT_INT15_CFG_PROG_BT_INT15_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TX_POWER_HI */
#define BTSS_FWONLY_TX_POWER_HI_TX_POWER_HI_Pos 0UL
#define BTSS_FWONLY_TX_POWER_HI_TX_POWER_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MAC_DEBUG_MUX */
#define BTSS_FWONLY_MAC_DEBUG_MUX_MAC_DEBUG_MUX_Pos 0UL
#define BTSS_FWONLY_MAC_DEBUG_MUX_MAC_DEBUG_MUX_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_PKT_FILTER_CFG */
#define BTSS_FWONLY_WIB_ADV_PKT_FILTER_CFG_WIB_ADV_PKT_FILTER_CFG_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_PKT_FILTER_CFG_WIB_ADV_PKT_FILTER_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_PKT_FILTER_TGLCNT */
#define BTSS_FWONLY_WIB_ADV_PKT_FILTER_TGLCNT_WIB_ADV_PKT_FILTER_TGLCNT_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_PKT_FILTER_TGLCNT_WIB_ADV_PKT_FILTER_TGLCNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_T_IFS */
#define BTSS_FWONLY_WIB_T_IFS_WIB_T_IFS_Pos     0UL
#define BTSS_FWONLY_WIB_T_IFS_WIB_T_IFS_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_T_IFS_HI */
#define BTSS_FWONLY_WIB_T_IFS_HI_WIB_T_IFS_HI_Pos 0UL
#define BTSS_FWONLY_WIB_T_IFS_HI_WIB_T_IFS_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ACCESS_CODE_DLY */
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_Pos 0UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_Msk 0x3FFUL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACODE_DLY_RSVD6_Pos 10UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACODE_DLY_RSVD6_Msk 0xFC00UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_ACODE_DLY_Pos 16UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_ACODE_DLY_Msk 0xFF0000UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_CLK_ADJ_EN_Pos 24UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_LELR_CLK_ADJ_EN_Msk 0x1000000UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACODE_DLY_RSVD7_Pos 25UL
#define BTSS_FWONLY_ACCESS_CODE_DLY_ACCESS_CODE_DLY_ACODE_DLY_RSVD7_Msk 0xFE000000UL
/* BTSS_FWONLY.WIB_RESYNC_CLK */
#define BTSS_FWONLY_WIB_RESYNC_CLK_WIB_RESYNC_CLK_Pos 0UL
#define BTSS_FWONLY_WIB_RESYNC_CLK_WIB_RESYNC_CLK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_RTX_START */
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_WIB_AUX_RTX_START_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_WIB_AUX_RTX_START_Msk 0xFFFFUL
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_ACCESS_CODE_DLY_1M_Pos 16UL
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_ACCESS_CODE_DLY_1M_Msk 0xFF0000UL
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_ACCESS_CODE_DLY_2M_Pos 24UL
#define BTSS_FWONLY_WIB_AUX_RTX_START_WIB_AUX_RTX_START_ACCESS_CODE_DLY_2M_Msk 0xFF000000UL
/* BTSS_FWONLY.WIB_TIME_OFFSET */
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_TIME_OFFSET_Pos 0UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_TIME_OFFSET_Msk 0xFFFFUL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_ACODE_DLY_Pos 16UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_ACODE_DLY_Msk 0x1FF0000UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_CLK_ADJ_EN_Pos 25UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_CLK_ADJ_EN_Msk 0x2000000UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_CLK_Pos 26UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_CLK_Msk 0xC000000UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_INVALID_CRC_CTL_Pos 28UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_INVALID_CRC_CTL_Msk 0x10000000UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_RESYNC_MASK_Pos 29UL
#define BTSS_FWONLY_WIB_TIME_OFFSET_WIB_TIME_OFFSET_WIB_RESYNC_MASK_Msk 0x20000000UL
/* BTSS_FWONLY.WIB_CR_OP_STATE */
#define BTSS_FWONLY_WIB_CR_OP_STATE_WIB_CR_OP_STATE_Pos 0UL
#define BTSS_FWONLY_WIB_CR_OP_STATE_WIB_CR_OP_STATE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TX_PYLD_INFO */
#define BTSS_FWONLY_WIB_TX_PYLD_INFO_WIB_TX_PYLD_INFO_Pos 0UL
#define BTSS_FWONLY_WIB_TX_PYLD_INFO_WIB_TX_PYLD_INFO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ACCESS */
#define BTSS_FWONLY_WIB_ACCESS_WIB_ACCESS_Pos   0UL
#define BTSS_FWONLY_WIB_ACCESS_WIB_ACCESS_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_ACS */
#define BTSS_FWONLY_WIB_ADV_ACS_WIB_ADV_ACS_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_ACS_WIB_ADV_ACS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTRL_REG */
#define BTSS_FWONLY_WIB_CTRL_REG_WIB_CTRL_REG_Pos 0UL
#define BTSS_FWONLY_WIB_CTRL_REG_WIB_CTRL_REG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DF_CTRL1_REG */
#define BTSS_FWONLY_WIB_DF_CTRL1_REG_WIB_DF_CTRL1_REG_Pos 0UL
#define BTSS_FWONLY_WIB_DF_CTRL1_REG_WIB_DF_CTRL1_REG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DF_CTRL2_REG */
#define BTSS_FWONLY_WIB_DF_CTRL2_REG_WIB_DF_CTRL2_REG_Pos 0UL
#define BTSS_FWONLY_WIB_DF_CTRL2_REG_WIB_DF_CTRL2_REG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DF_CTRL3_REG */
#define BTSS_FWONLY_WIB_DF_CTRL3_REG_WIB_DF_CTRL3_REG_WIB_DF_HDR_Pos 0UL
#define BTSS_FWONLY_WIB_DF_CTRL3_REG_WIB_DF_CTRL3_REG_WIB_DF_HDR_Msk 0xFFFFUL
#define BTSS_FWONLY_WIB_DF_CTRL3_REG_WIB_DF_CTRL3_REG_WIB_PYLD_HDR_Pos 16UL
#define BTSS_FWONLY_WIB_DF_CTRL3_REG_WIB_DF_CTRL3_REG_WIB_PYLD_HDR_Msk 0xFFFF0000UL
/* BTSS_FWONLY.WIB_DF_CTRL4_REG */
#define BTSS_FWONLY_WIB_DF_CTRL4_REG_WIB_DF_CTRL4_REG_Pos 0UL
#define BTSS_FWONLY_WIB_DF_CTRL4_REG_WIB_DF_CTRL4_REG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DF_CTRL5_REG */
#define BTSS_FWONLY_WIB_DF_CTRL5_REG_WIB_DF_CTRL5_REG_WIB_PYLD_HDR_Pos 0UL
#define BTSS_FWONLY_WIB_DF_CTRL5_REG_WIB_DF_CTRL5_REG_WIB_PYLD_HDR_Msk 0xFFFFUL
#define BTSS_FWONLY_WIB_DF_CTRL5_REG_WIB_DF_CTRL5_REG_WIB_RXD_SUPP_INFO_Pos 16UL
#define BTSS_FWONLY_WIB_DF_CTRL5_REG_WIB_DF_CTRL5_REG_WIB_RXD_SUPP_INFO_Msk 0xFF0000UL
/* BTSS_FWONLY.WIB_PKT_LOG */
#define BTSS_FWONLY_WIB_PKT_LOG_WIB_PKT_LOG_Pos 0UL
#define BTSS_FWONLY_WIB_PKT_LOG_WIB_PKT_LOG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DF_SPARE_REG */
#define BTSS_FWONLY_WIB_DF_SPARE_REG_WIB_DF_SPARE_REG_Pos 0UL
#define BTSS_FWONLY_WIB_DF_SPARE_REG_WIB_DF_SPARE_REG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CHAN */
#define BTSS_FWONLY_WIB_CHAN_WIB_CHAN_Pos       0UL
#define BTSS_FWONLY_WIB_CHAN_WIB_CHAN_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SEED */
#define BTSS_FWONLY_WIB_SEED_WIB_SEED_Pos       0UL
#define BTSS_FWONLY_WIB_SEED_WIB_SEED_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TXA_LO */
#define BTSS_FWONLY_WIB_TXA_LO_WIB_TXA_LO_Pos   0UL
#define BTSS_FWONLY_WIB_TXA_LO_WIB_TXA_LO_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TXA_HI */
#define BTSS_FWONLY_WIB_TXA_HI_WIB_TXA_HI_Pos   0UL
#define BTSS_FWONLY_WIB_TXA_HI_WIB_TXA_HI_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADVA_LO */
#define BTSS_FWONLY_WIB_ADVA_LO_WIB_ADVA_LO_Pos 0UL
#define BTSS_FWONLY_WIB_ADVA_LO_WIB_ADVA_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADVA_HI */
#define BTSS_FWONLY_WIB_ADVA_HI_WIB_ADVA_HI_Pos 0UL
#define BTSS_FWONLY_WIB_ADVA_HI_WIB_ADVA_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SCANA_LO */
#define BTSS_FWONLY_WIB_SCANA_LO_WIB_SCANA_LO_Pos 0UL
#define BTSS_FWONLY_WIB_SCANA_LO_WIB_SCANA_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SCANA_HI */
#define BTSS_FWONLY_WIB_SCANA_HI_WIB_SCANA_HI_Pos 0UL
#define BTSS_FWONLY_WIB_SCANA_HI_WIB_SCANA_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_LFSR */
#define BTSS_FWONLY_WIB_CONN_LFSR_WIB_CONN_LFSR_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_LFSR_WIB_CONN_LFSR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_INTERLAT_TIMER */
#define BTSS_FWONLY_WIB_INTERLAT_TIMER_WIB_INTERLAT_TIMER_Pos 0UL
#define BTSS_FWONLY_WIB_INTERLAT_TIMER_WIB_INTERLAT_TIMER_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_T0_CNT */
#define BTSS_FWONLY_WIB_T0_CNT_WIB_T0_CNT_Pos   0UL
#define BTSS_FWONLY_WIB_T0_CNT_WIB_T0_CNT_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_COEX_WIN0 */
#define BTSS_FWONLY_WIB_COEX_WIN0_WIB_COEX_WIN0_Pos 0UL
#define BTSS_FWONLY_WIB_COEX_WIN0_WIB_COEX_WIN0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_COEX_WIN1 */
#define BTSS_FWONLY_WIB_COEX_WIN1_WIB_COEX_WIN1_Pos 0UL
#define BTSS_FWONLY_WIB_COEX_WIN1_WIB_COEX_WIN1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_INITA_LO */
#define BTSS_FWONLY_WIB_INITA_LO_WIB_INITA_LO_Pos 0UL
#define BTSS_FWONLY_WIB_INITA_LO_WIB_INITA_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_INITA_HI */
#define BTSS_FWONLY_WIB_INITA_HI_WIB_INITA_HI_Pos 0UL
#define BTSS_FWONLY_WIB_INITA_HI_WIB_INITA_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SCANA_LR_LO */
#define BTSS_FWONLY_WIB_SCANA_LR_LO_WIB_SCANA_LR_LO_Pos 0UL
#define BTSS_FWONLY_WIB_SCANA_LR_LO_WIB_SCANA_LR_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SCANA_LR_HI */
#define BTSS_FWONLY_WIB_SCANA_LR_HI_WIB_SCANA_LR_HI_Pos 0UL
#define BTSS_FWONLY_WIB_SCANA_LR_HI_WIB_SCANA_LR_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_INITA_LR_LO */
#define BTSS_FWONLY_WIB_INITA_LR_LO_WIB_INITA_LR_LO_Pos 0UL
#define BTSS_FWONLY_WIB_INITA_LR_LO_WIB_INITA_LR_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_INITA_LR_HI */
#define BTSS_FWONLY_WIB_INITA_LR_HI_WIB_INITA_LR_HI_Pos 0UL
#define BTSS_FWONLY_WIB_INITA_LR_HI_WIB_INITA_LR_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AA */
#define BTSS_FWONLY_WIB_AA_WIB_AA_Pos           0UL
#define BTSS_FWONLY_WIB_AA_WIB_AA_Msk           0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_PKT_END_MAX_CNT */
#define BTSS_FWONLY_WIB_PKT_END_MAX_CNT_WIB_PKT_END_MAX_CNT_Pos 0UL
#define BTSS_FWONLY_WIB_PKT_END_MAX_CNT_WIB_PKT_END_MAX_CNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SES_KEY0 */
#define BTSS_FWONLY_WIB_SES_KEY0_WIB_SES_KEY0_Pos 0UL
#define BTSS_FWONLY_WIB_SES_KEY0_WIB_SES_KEY0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SES_KEY1 */
#define BTSS_FWONLY_WIB_SES_KEY1_WIB_SES_KEY1_Pos 0UL
#define BTSS_FWONLY_WIB_SES_KEY1_WIB_SES_KEY1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SES_KEY2 */
#define BTSS_FWONLY_WIB_SES_KEY2_WIB_SES_KEY2_Pos 0UL
#define BTSS_FWONLY_WIB_SES_KEY2_WIB_SES_KEY2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SES_KEY3 */
#define BTSS_FWONLY_WIB_SES_KEY3_WIB_SES_KEY3_Pos 0UL
#define BTSS_FWONLY_WIB_SES_KEY3_WIB_SES_KEY3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR_IV0 */
#define BTSS_FWONLY_WIB_CTR_IV0_WIB_CTR_IV0_Pos 0UL
#define BTSS_FWONLY_WIB_CTR_IV0_WIB_CTR_IV0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR_IV1 */
#define BTSS_FWONLY_WIB_CTR_IV1_WIB_CTR_IV1_Pos 0UL
#define BTSS_FWONLY_WIB_CTR_IV1_WIB_CTR_IV1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR_IV2 */
#define BTSS_FWONLY_WIB_CTR_IV2_WIB_CTR_IV2_Pos 0UL
#define BTSS_FWONLY_WIB_CTR_IV2_WIB_CTR_IV2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR_IV3 */
#define BTSS_FWONLY_WIB_CTR_IV3_WIB_CTR_IV3_Pos 0UL
#define BTSS_FWONLY_WIB_CTR_IV3_WIB_CTR_IV3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR0_IV0 */
#define BTSS_FWONLY_WIB_CTR0_IV0_WIB_CTR0_IV0_Pos 0UL
#define BTSS_FWONLY_WIB_CTR0_IV0_WIB_CTR0_IV0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR0_IV1 */
#define BTSS_FWONLY_WIB_CTR0_IV1_WIB_CTR0_IV1_Pos 0UL
#define BTSS_FWONLY_WIB_CTR0_IV1_WIB_CTR0_IV1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR0_IV2 */
#define BTSS_FWONLY_WIB_CTR0_IV2_WIB_CTR0_IV2_Pos 0UL
#define BTSS_FWONLY_WIB_CTR0_IV2_WIB_CTR0_IV2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR0_IV3 */
#define BTSS_FWONLY_WIB_CTR0_IV3_WIB_CTR0_IV3_Pos 0UL
#define BTSS_FWONLY_WIB_CTR0_IV3_WIB_CTR0_IV3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR2_IV0 */
#define BTSS_FWONLY_WIB_CTR2_IV0_WIB_CTR2_IV0_Pos 0UL
#define BTSS_FWONLY_WIB_CTR2_IV0_WIB_CTR2_IV0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR2_IV1 */
#define BTSS_FWONLY_WIB_CTR2_IV1_WIB_CTR2_IV1_Pos 0UL
#define BTSS_FWONLY_WIB_CTR2_IV1_WIB_CTR2_IV1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR2_IV2 */
#define BTSS_FWONLY_WIB_CTR2_IV2_WIB_CTR2_IV2_Pos 0UL
#define BTSS_FWONLY_WIB_CTR2_IV2_WIB_CTR2_IV2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTR2_IV3 */
#define BTSS_FWONLY_WIB_CTR2_IV3_WIB_CTR2_IV3_Pos 0UL
#define BTSS_FWONLY_WIB_CTR2_IV3_WIB_CTR2_IV3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RDCTR0_IV0 */
#define BTSS_FWONLY_WIB_RDCTR0_IV0_WIB_RDCTR0_IV0_Pos 0UL
#define BTSS_FWONLY_WIB_RDCTR0_IV0_WIB_RDCTR0_IV0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RDCTR0_IV1 */
#define BTSS_FWONLY_WIB_RDCTR0_IV1_WIB_RDCTR0_IV1_Pos 0UL
#define BTSS_FWONLY_WIB_RDCTR0_IV1_WIB_RDCTR0_IV1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RDCTR0_IV2 */
#define BTSS_FWONLY_WIB_RDCTR0_IV2_WIB_RDCTR0_IV2_Pos 0UL
#define BTSS_FWONLY_WIB_RDCTR0_IV2_WIB_RDCTR0_IV2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RDCTR0_IV3 */
#define BTSS_FWONLY_WIB_RDCTR0_IV3_WIB_RDCTR0_IV3_Pos 0UL
#define BTSS_FWONLY_WIB_RDCTR0_IV3_WIB_RDCTR0_IV3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RTX_START */
#define BTSS_FWONLY_WIB_RTX_START_WIB_RTX_START_Pos 0UL
#define BTSS_FWONLY_WIB_RTX_START_WIB_RTX_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_WH_LIST1_HI */
#define BTSS_FWONLY_WIB_WH_LIST1_HI_WIB_WH_LIST1_HI_Pos 0UL
#define BTSS_FWONLY_WIB_WH_LIST1_HI_WIB_WH_LIST1_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_REPL_PKT */
#define BTSS_FWONLY_WIB_REPL_PKT_WIB_REPL_PKT_Pos 0UL
#define BTSS_FWONLY_WIB_REPL_PKT_WIB_REPL_PKT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RTX_CTRL */
#define BTSS_FWONLY_WIB_RTX_CTRL_WIB_RTX_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_RTX_CTRL_WIB_RTX_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RTX_CTRL2 */
#define BTSS_FWONLY_WIB_RTX_CTRL2_WIB_RTX_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_RTX_CTRL2_WIB_RTX_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AES_KEYVALID */
#define BTSS_FWONLY_WIB_AES_KEYVALID_WIB_AES_KEYVALID_Pos 0UL
#define BTSS_FWONLY_WIB_AES_KEYVALID_WIB_AES_KEYVALID_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_MIC_B0 */
#define BTSS_FWONLY_WIB_MIC_B0_WIB_MIC_B0_Pos   0UL
#define BTSS_FWONLY_WIB_MIC_B0_WIB_MIC_B0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ERROR_INJ */
#define BTSS_FWONLY_WIB_ERROR_INJ_WIB_ERROR_INJ_Pos 0UL
#define BTSS_FWONLY_WIB_ERROR_INJ_WIB_ERROR_INJ_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CFG */
#define BTSS_FWONLY_CIPHER_CFG_CIPHER_CFG_Pos   0UL
#define BTSS_FWONLY_CIPHER_CFG_CIPHER_CFG_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_NEW_PKT_TYPE_CTRL */
#define BTSS_FWONLY_WIB_NEW_PKT_TYPE_CTRL_WIB_NEW_PKT_TYPE_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_NEW_PKT_TYPE_CTRL_WIB_NEW_PKT_TYPE_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_EXT_CTRL */
#define BTSS_FWONLY_WIB_ADV_EXT_CTRL_WIB_ADV_EXT_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_EXT_CTRL_WIB_ADV_EXT_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_PTR_CTRL */
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL_WIB_AUX_PTR_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL_WIB_AUX_PTR_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_PTR_CTRL2 */
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL2_WIB_AUX_PTR_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL2_WIB_AUX_PTR_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_PTR_CTRL3 */
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL3_WIB_AUX_PTR_CTRL3_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL3_WIB_AUX_PTR_CTRL3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_PTR_CTRL4 */
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL4_WIB_AUX_PTR_CTRL4_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL4_WIB_AUX_PTR_CTRL4_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AUX_PTR_CTRL5 */
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL5_WIB_AUX_PTR_CTRL5_Pos 0UL
#define BTSS_FWONLY_WIB_AUX_PTR_CTRL5_WIB_AUX_PTR_CTRL5_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_ISO_CRC_SEED */
#define BTSS_FWONLY_ADV_ISO_CRC_SEED_ADV_ISO_CRC_SEED_Pos 0UL
#define BTSS_FWONLY_ADV_ISO_CRC_SEED_ADV_ISO_CRC_SEED_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_FHC_CTRL */
#define BTSS_FWONLY_WIB_FHC_CTRL_WIB_FHC_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_FHC_CTRL_WIB_FHC_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.USED_CHANNEL0 */
#define BTSS_FWONLY_USED_CHANNEL0_USED_CHANNEL0_Pos 0UL
#define BTSS_FWONLY_USED_CHANNEL0_USED_CHANNEL0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.USED_CHANNEL1 */
#define BTSS_FWONLY_USED_CHANNEL1_USED_CHANNEL1_Pos 0UL
#define BTSS_FWONLY_USED_CHANNEL1_USED_CHANNEL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ISO_ACCESS_CODE */
#define BTSS_FWONLY_ISO_ACCESS_CODE_ISO_ACCESS_CODE_Pos 0UL
#define BTSS_FWONLY_ISO_ACCESS_CODE_ISO_ACCESS_CODE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_EVENT_COUNTER */
#define BTSS_FWONLY_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_Pos 0UL
#define BTSS_FWONLY_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_Msk 0xFFFFUL
#define BTSS_FWONLY_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_WIB_PKT_STATUS_Pos 16UL
#define BTSS_FWONLY_WIB_EVENT_COUNTER_WIB_EVENT_COUNTER_WIB_PKT_STATUS_Msk 0x7FF0000UL
/* BTSS_FWONLY.HW_FW_THRESLD */
#define BTSS_FWONLY_HW_FW_THRESLD_HW_FW_THRESLD_HW_FW_THRESLD_Pos 0UL
#define BTSS_FWONLY_HW_FW_THRESLD_HW_FW_THRESLD_HW_FW_THRESLD_Msk 0x3FFFFFUL
#define BTSS_FWONLY_HW_FW_THRESLD_HW_FW_THRESLD_WIB_SCAN_EVNT_CNT_Pos 22UL
#define BTSS_FWONLY_HW_FW_THRESLD_HW_FW_THRESLD_WIB_SCAN_EVNT_CNT_Msk 0x3C00000UL
/* BTSS_FWONLY.WIB_SYNC_INFO_CTRL */
#define BTSS_FWONLY_WIB_SYNC_INFO_CTRL_WIB_SYNC_INFO_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_SYNC_INFO_CTRL_WIB_SYNC_INFO_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_SYNC_INFO_CTRL2 */
#define BTSS_FWONLY_WIB_SYNC_INFO_CTRL2_WIB_SYNC_INFO_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_SYNC_INFO_CTRL2_WIB_SYNC_INFO_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_EXT_LOG */
#define BTSS_FWONLY_ADV_EXT_LOG_ADV_EXT_LOG_Pos 0UL
#define BTSS_FWONLY_ADV_EXT_LOG_ADV_EXT_LOG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_EXT_STATUS */
#define BTSS_FWONLY_ADV_EXT_STATUS_ADV_EXT_STATUS_Pos 0UL
#define BTSS_FWONLY_ADV_EXT_STATUS_ADV_EXT_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LELR_ACCS_TERM */
#define BTSS_FWONLY_LELR_ACCS_TERM_LELR_ACCS_TERM_LELR_ACCS_TERM_Pos 0UL
#define BTSS_FWONLY_LELR_ACCS_TERM_LELR_ACCS_TERM_LELR_ACCS_TERM_Msk 0x7FFFUL
#define BTSS_FWONLY_LELR_ACCS_TERM_LELR_ACCS_TERM_LELR_PREAMBL_ACCS_LEN_Pos 15UL
#define BTSS_FWONLY_LELR_ACCS_TERM_LELR_ACCS_TERM_LELR_PREAMBL_ACCS_LEN_Msk 0xFFFF8000UL
/* BTSS_FWONLY.LELR_CTRL */
#define BTSS_FWONLY_LELR_CTRL_LELR_CTRL_LELR_CTRL_Pos 0UL
#define BTSS_FWONLY_LELR_CTRL_LELR_CTRL_LELR_CTRL_Msk 0xFFFFUL
#define BTSS_FWONLY_LELR_CTRL_LELR_CTRL_WIB_WARMUP_CTRL_Pos 16UL
#define BTSS_FWONLY_LELR_CTRL_LELR_CTRL_WIB_WARMUP_CTRL_Msk 0xFFFF0000UL
/* BTSS_FWONLY.LELR_CTRL2 */
#define BTSS_FWONLY_LELR_CTRL2_LELR_CTRL2_Pos   0UL
#define BTSS_FWONLY_LELR_CTRL2_LELR_CTRL2_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.LELR_STATUS */
#define BTSS_FWONLY_LELR_STATUS_LELR_STATUS_Pos 0UL
#define BTSS_FWONLY_LELR_STATUS_LELR_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LELR_RX_AA */
#define BTSS_FWONLY_LELR_RX_AA_LELR_RX_AA_Pos   0UL
#define BTSS_FWONLY_LELR_RX_AA_LELR_RX_AA_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_EXT_DBG1 */
#define BTSS_FWONLY_ADV_EXT_DBG1_ADV_EXT_DBG1_Pos 0UL
#define BTSS_FWONLY_ADV_EXT_DBG1_ADV_EXT_DBG1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_EXT_DBG2 */
#define BTSS_FWONLY_ADV_EXT_DBG2_ADV_EXT_DBG2_Pos 0UL
#define BTSS_FWONLY_ADV_EXT_DBG2_ADV_EXT_DBG2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DI_TEST_CTL2 */
#define BTSS_FWONLY_DI_TEST_CTL2_DI_TEST_CTL2_Pos 0UL
#define BTSS_FWONLY_DI_TEST_CTL2_DI_TEST_CTL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_MCMP_CTRL1 */
#define BTSS_FWONLY_WIB_MCMP_CTRL1_WIB_MCMP_CTRL1_Pos 0UL
#define BTSS_FWONLY_WIB_MCMP_CTRL1_WIB_MCMP_CTRL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_MCMP_CTRL2 */
#define BTSS_FWONLY_WIB_MCMP_CTRL2_WIB_MCMP_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_MCMP_CTRL2_WIB_MCMP_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CRC_FILTER_NO_WL_0 */
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WIB_RXED_ADDRESS_SAVED_23_0_Pos 0UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WIB_RXED_ADDRESS_SAVED_23_0_Msk 0xFFFFFFUL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WHLIST_MATCH_IDX_Pos 24UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WHLIST_MATCH_IDX_Msk 0x7F000000UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WL_MATCHD_SAVED_Pos 31UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_0_WIB_CRC_FILTER_NO_WL_0_WL_MATCHD_SAVED_Msk 0x80000000UL
/* BTSS_FWONLY.WIB_CRC_FILTER_NO_WL_1 */
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_1_WIB_CRC_FILTER_NO_WL_1_Pos 0UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_1_WIB_CRC_FILTER_NO_WL_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CRC_FILTER_NO_WL_2 */
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_2_WIB_CRC_FILTER_NO_WL_2_Pos 0UL
#define BTSS_FWONLY_WIB_CRC_FILTER_NO_WL_2_WIB_CRC_FILTER_NO_WL_2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CTRL_REG2 */
#define BTSS_FWONLY_WIB_CTRL_REG2_WIB_CTRL_REG2_Pos 0UL
#define BTSS_FWONLY_WIB_CTRL_REG2_WIB_CTRL_REG2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_ADV_ACS1 */
#define BTSS_FWONLY_WIB_LE2M_ADV_ACS1_WIB_LE2M_ADV_ACS1_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_ADV_ACS1_WIB_LE2M_ADV_ACS1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_ADV_ACS2 */
#define BTSS_FWONLY_WIB_LE2M_ADV_ACS2_WIB_LE2M_ADV_ACS2_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_ADV_ACS2_WIB_LE2M_ADV_ACS2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_DATA_ACS1 */
#define BTSS_FWONLY_WIB_LE2M_DATA_ACS1_WIB_LE2M_DATA_ACS1_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_DATA_ACS1_WIB_LE2M_DATA_ACS1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_DATA_ACS2 */
#define BTSS_FWONLY_WIB_LE2M_DATA_ACS2_WIB_LE2M_DATA_ACS2_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_DATA_ACS2_WIB_LE2M_DATA_ACS2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL1 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_18_0_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_18_0_Msk 0x7FFFFUL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_19_Pos 19UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_19_Msk 0x80000UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_25_20_Pos 20UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_25_20_Msk 0x3F00000UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_26_Pos 26UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_26_Msk 0x4000000UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_30_27_Pos 27UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_30_27_Msk 0x78000000UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_31_Pos 31UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_WIB_CONN_TRX_CTRL1_BIT_31_Msk 0x80000000UL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL2 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL2_WIB_CONN_TRX_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL2_WIB_CONN_TRX_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL3 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL3_WIB_CONN_TRX_CTRL3_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL3_WIB_CONN_TRX_CTRL3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL4 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL4_WIB_CONN_TRX_CTRL4_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL4_WIB_CONN_TRX_CTRL4_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL5 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL5_WIB_CONN_TRX_CTRL5_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL5_WIB_CONN_TRX_CTRL5_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_CTRL6 */
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL6_WIB_CONN_TRX_CTRL6_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_CTRL6_WIB_CONN_TRX_CTRL6_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_START_TIMING */
#define BTSS_FWONLY_WIB_CONN_TRX_START_TIMING_WIB_CONN_TRX_START_TIMING_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_START_TIMING_WIB_CONN_TRX_START_TIMING_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_RF_READY_TIMING */
#define BTSS_FWONLY_WIB_CONN_TRX_RF_READY_TIMING_WIB_CONN_TRX_RF_READY_TIMING_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_RF_READY_TIMING_WIB_CONN_TRX_RF_READY_TIMING_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_RESYNC_PSLOT */
#define BTSS_FWONLY_PCX_RESYNC_PSLOT_PCX_RESYNC_PSLOT_Pos 0UL
#define BTSS_FWONLY_PCX_RESYNC_PSLOT_PCX_RESYNC_PSLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PCX_RESYNC_SLOT */
#define BTSS_FWONLY_PCX_RESYNC_SLOT_PCX_RESYNC_SLOT_Pos 0UL
#define BTSS_FWONLY_PCX_RESYNC_SLOT_PCX_RESYNC_SLOT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TX_CRC */
#define BTSS_FWONLY_WIB_TX_CRC_WIB_TX_CRC_Pos   0UL
#define BTSS_FWONLY_WIB_TX_CRC_WIB_TX_CRC_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RX_CRC_SYNDROME */
#define BTSS_FWONLY_WIB_RX_CRC_SYNDROME_WIB_RX_CRC_SYNDROME_Pos 0UL
#define BTSS_FWONLY_WIB_RX_CRC_SYNDROME_WIB_RX_CRC_SYNDROME_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RTX_START_SEPARATE */
#define BTSS_FWONLY_WIB_RTX_START_SEPARATE_WIB_RTX_START_SEPARATE_Pos 0UL
#define BTSS_FWONLY_WIB_RTX_START_SEPARATE_WIB_RTX_START_SEPARATE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CONN_TRX_STATUS1 */
#define BTSS_FWONLY_WIB_CONN_TRX_STATUS1_WIB_CONN_TRX_STATUS1_WIB_TRX_SEQ_SUBEVENT_CNT_Pos 0UL
#define BTSS_FWONLY_WIB_CONN_TRX_STATUS1_WIB_CONN_TRX_STATUS1_WIB_TRX_SEQ_SUBEVENT_CNT_Msk 0x3FFUL
#define BTSS_FWONLY_WIB_CONN_TRX_STATUS1_WIB_CONN_TRX_STATUS1_WIB_TRX_SEQ_STATUS_Pos 10UL
#define BTSS_FWONLY_WIB_CONN_TRX_STATUS1_WIB_CONN_TRX_STATUS1_WIB_TRX_SEQ_STATUS_Msk 0x3C00UL
/* BTSS_FWONLY.WIB_ADV_CYPHER_CTRL */
#define BTSS_FWONLY_WIB_ADV_CYPHER_CTRL_WIB_ADV_CYPHER_CTRL_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_CYPHER_CTRL_WIB_ADV_CYPHER_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_AES_COUNTER1 */
#define BTSS_FWONLY_WIB_ADV_AES_COUNTER1_WIB_ADV_AES_COUNTER1_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_AES_COUNTER1_WIB_ADV_AES_COUNTER1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_AES_COUNTER2 */
#define BTSS_FWONLY_WIB_ADV_AES_COUNTER2_WIB_ADV_AES_COUNTER2_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_AES_COUNTER2_WIB_ADV_AES_COUNTER2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_PREAMBLE_SIZE */
#define BTSS_FWONLY_WIB_PREAMBLE_SIZE_WIB_PREAMBLE_SIZE_Pos 0UL
#define BTSS_FWONLY_WIB_PREAMBLE_SIZE_WIB_PREAMBLE_SIZE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_SYNC_WORD1 */
#define BTSS_FWONLY_WIB_LE2M_SYNC_WORD1_WIB_LE2M_SYNC_WORD1_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_SYNC_WORD1_WIB_LE2M_SYNC_WORD1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_LE2M_SYNC_WORD2 */
#define BTSS_FWONLY_WIB_LE2M_SYNC_WORD2_WIB_LE2M_SYNC_WORD2_Pos 0UL
#define BTSS_FWONLY_WIB_LE2M_SYNC_WORD2_WIB_LE2M_SYNC_WORD2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_STATUS_0 */
#define BTSS_FWONLY_CIPHER_CALC_STATUS_0_CIPHER_CALC_STATUS_0_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_STATUS_0_CIPHER_CALC_STATUS_0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_STATUS_1 */
#define BTSS_FWONLY_CIPHER_CALC_STATUS_1_CIPHER_CALC_STATUS_1_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_STATUS_1_CIPHER_CALC_STATUS_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_STATUS_2 */
#define BTSS_FWONLY_CIPHER_CALC_STATUS_2_CIPHER_CALC_STATUS_2_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_STATUS_2_CIPHER_CALC_STATUS_2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_STATUS_3 */
#define BTSS_FWONLY_CIPHER_CALC_STATUS_3_CIPHER_CALC_STATUS_3_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_STATUS_3_CIPHER_CALC_STATUS_3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_STATUS_4 */
#define BTSS_FWONLY_CIPHER_CALC_STATUS_4_CIPHER_CALC_STATUS_4_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_STATUS_4_CIPHER_CALC_STATUS_4_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_1 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_1_CIPHER_CALC_CFG_1_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_1_CIPHER_CALC_CFG_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_2 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_2_CIPHER_CALC_CFG_2_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_2_CIPHER_CALC_CFG_2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_3 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_3_CIPHER_CALC_CFG_3_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_3_CIPHER_CALC_CFG_3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_4 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_4_CIPHER_CALC_CFG_4_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_4_CIPHER_CALC_CFG_4_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_5 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_5_CIPHER_CALC_CFG_5_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_5_CIPHER_CALC_CFG_5_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_6 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_6_CIPHER_CALC_CFG_6_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_6_CIPHER_CALC_CFG_6_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_7 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_7_CIPHER_CALC_CFG_7_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_7_CIPHER_CALC_CFG_7_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_8 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_8_CIPHER_CALC_CFG_8_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_8_CIPHER_CALC_CFG_8_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_9 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_9_CIPHER_CALC_CFG_9_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_9_CIPHER_CALC_CFG_9_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_10 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_10_CIPHER_CALC_CFG_10_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_10_CIPHER_CALC_CFG_10_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_11 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_11_CIPHER_CALC_CFG_11_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_11_CIPHER_CALC_CFG_11_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_12 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_12_CIPHER_CALC_CFG_12_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_12_CIPHER_CALC_CFG_12_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_13 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_13_CIPHER_CALC_CFG_13_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_13_CIPHER_CALC_CFG_13_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_14 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_14_CIPHER_CALC_CFG_14_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_14_CIPHER_CALC_CFG_14_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_15 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_15_CIPHER_CALC_CFG_15_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_15_CIPHER_CALC_CFG_15_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_16 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_16_CIPHER_CALC_CFG_16_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_16_CIPHER_CALC_CFG_16_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_17 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_17_CIPHER_CALC_CFG_17_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_17_CIPHER_CALC_CFG_17_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_CFG_18 */
#define BTSS_FWONLY_CIPHER_CALC_CFG_18_CIPHER_CALC_CFG_18_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_CFG_18_CIPHER_CALC_CFG_18_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_CAP_SYNCCNT */
#define BTSS_FWONLY_DC_CAP_SYNCCNT_DC_CAP_SYNCCNT_Pos 0UL
#define BTSS_FWONLY_DC_CAP_SYNCCNT_DC_CAP_SYNCCNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TXPKTCTR_LO */
#define BTSS_FWONLY_WIB_TXPKTCTR_LO_WIB_TXPKTCTR_LO_Pos 0UL
#define BTSS_FWONLY_WIB_TXPKTCTR_LO_WIB_TXPKTCTR_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_TXPKTCTR_HI */
#define BTSS_FWONLY_WIB_TXPKTCTR_HI_WIB_TXPKTCTR_HI_Pos 0UL
#define BTSS_FWONLY_WIB_TXPKTCTR_HI_WIB_TXPKTCTR_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RXPKTCTR_LO */
#define BTSS_FWONLY_WIB_RXPKTCTR_LO_WIB_RXPKTCTR_LO_Pos 0UL
#define BTSS_FWONLY_WIB_RXPKTCTR_LO_WIB_RXPKTCTR_LO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RXPKTCTR_HI */
#define BTSS_FWONLY_WIB_RXPKTCTR_HI_WIB_RXPKTCTR_HI_Pos 0UL
#define BTSS_FWONLY_WIB_RXPKTCTR_HI_WIB_RXPKTCTR_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AES_STATUS */
#define BTSS_FWONLY_WIB_AES_STATUS_WIB_AES_STATUS_Pos 0UL
#define BTSS_FWONLY_WIB_AES_STATUS_WIB_AES_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_AES2_STATUS */
#define BTSS_FWONLY_WIB_AES2_STATUS_WIB_AES2_STATUS_Pos 0UL
#define BTSS_FWONLY_WIB_AES2_STATUS_WIB_AES2_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RX_STATUS */
#define BTSS_FWONLY_WIB_RX_STATUS_WIB_RX_STATUS_Pos 0UL
#define BTSS_FWONLY_WIB_RX_STATUS_WIB_RX_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.INIT_TX_SYSRAM_ADDR_BUF1 */
#define BTSS_FWONLY_INIT_TX_SYSRAM_ADDR_BUF1_INIT_TX_SYSRAM_ADDR_BUF1_Pos 0UL
#define BTSS_FWONLY_INIT_TX_SYSRAM_ADDR_BUF1_INIT_TX_SYSRAM_ADDR_BUF1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.INIT_TX_SYSRAM_ADDR_BUF2 */
#define BTSS_FWONLY_INIT_TX_SYSRAM_ADDR_BUF2_INIT_TX_SYSRAM_ADDR_BUF2_Pos 0UL
#define BTSS_FWONLY_INIT_TX_SYSRAM_ADDR_BUF2_INIT_TX_SYSRAM_ADDR_BUF2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.INIT_RX_SYSRAM_ADDR */
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_INIT_RX_SYSRAM_ADDR_Pos 0UL
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_INIT_RX_SYSRAM_ADDR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.INIT_RX_SYSRAM_ADDR_MLSE */
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_MLSE_INIT_RX_SYSRAM_ADDR_MLSE_Pos 0UL
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_MLSE_INIT_RX_SYSRAM_ADDR_MLSE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.INIT_RX_SYSRAM_ADDR_KEYSTREAM */
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_KEYSTREAM_INIT_RX_SYSRAM_ADDR_KEYSTREAM_Pos 0UL
#define BTSS_FWONLY_INIT_RX_SYSRAM_ADDR_KEYSTREAM_INIT_RX_SYSRAM_ADDR_KEYSTREAM_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TASK_IND3 */
#define BTSS_FWONLY_TASK_IND3_TASK_IND3_Pos     0UL
#define BTSS_FWONLY_TASK_IND3_TASK_IND3_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.RESOLVE_IRKX_EN */
#define BTSS_FWONLY_RESOLVE_IRKX_EN_RESOLVE_IRKX_EN_Pos 0UL
#define BTSS_FWONLY_RESOLVE_IRKX_EN_RESOLVE_IRKX_EN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RPA_RESLV_STATUS_3 */
#define BTSS_FWONLY_RPA_RESLV_STATUS_3_RPA_RESLV_STATUS_3_Pos 0UL
#define BTSS_FWONLY_RPA_RESLV_STATUS_3_RPA_RESLV_STATUS_3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CRC_CAPTURED */
#define BTSS_FWONLY_WIB_CRC_CAPTURED_WIB_CRC_CAPTURED_Pos 0UL
#define BTSS_FWONLY_WIB_CRC_CAPTURED_WIB_CRC_CAPTURED_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_CRC_CAPTURED_MLSE */
#define BTSS_FWONLY_WIB_CRC_CAPTURED_MLSE_WIB_CRC_CAPTURED_MLSE_Pos 0UL
#define BTSS_FWONLY_WIB_CRC_CAPTURED_MLSE_WIB_CRC_CAPTURED_MLSE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_TX_CTRL1 */
#define BTSS_FWONLY_WIB_HADM_TX_CTRL1_WIB_HADM_TX_CTRL1_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_TX_CTRL1_WIB_HADM_TX_CTRL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_RX_CTRL1 */
#define BTSS_FWONLY_WIB_HADM_RX_CTRL1_WIB_HADM_RX_CTRL1_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_RX_CTRL1_WIB_HADM_RX_CTRL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_RX_CTRL2 */
#define BTSS_FWONLY_WIB_HADM_RX_CTRL2_WIB_HADM_RX_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_RX_CTRL2_WIB_HADM_RX_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_MISC_CTRL1 */
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL1_WIB_HADM_MISC_CTRL1_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL1_WIB_HADM_MISC_CTRL1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_MISC_CTRL2 */
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL2_WIB_HADM_MISC_CTRL2_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL2_WIB_HADM_MISC_CTRL2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_HADM_MISC_CTRL3 */
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL3_WIB_HADM_MISC_CTRL3_Pos 0UL
#define BTSS_FWONLY_WIB_HADM_MISC_CTRL3_WIB_HADM_MISC_CTRL3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ACCESS_HI */
#define BTSS_FWONLY_WIB_ACCESS_HI_WIB_ACCESS_HI_Pos 0UL
#define BTSS_FWONLY_WIB_ACCESS_HI_WIB_ACCESS_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_ADV_ACS_HI */
#define BTSS_FWONLY_WIB_ADV_ACS_HI_WIB_ADV_ACS_HI_Pos 0UL
#define BTSS_FWONLY_WIB_ADV_ACS_HI_WIB_ADV_ACS_HI_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_DATA_LEN_OVR */
#define BTSS_FWONLY_WIB_DATA_LEN_OVR_WIB_DATA_LEN_OVR_Pos 0UL
#define BTSS_FWONLY_WIB_DATA_LEN_OVR_WIB_DATA_LEN_OVR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WIB_RTX_CTRL3 */
#define BTSS_FWONLY_WIB_RTX_CTRL3_WIB_RTX_CTRL3_Pos 0UL
#define BTSS_FWONLY_WIB_RTX_CTRL3_WIB_RTX_CTRL3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK00_CTL */
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK00_CTL_BTSCH_BANK00_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK01_CTL */
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK01_CTL_BTSCH_BANK01_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK02_CTL */
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK02_CTL_BTSCH_BANK02_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK03_CTL */
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK03_CTL_BTSCH_BANK03_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK04_CTL */
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK04_CTL_BTSCH_BANK04_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK05_CTL */
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK05_CTL_BTSCH_BANK05_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK06_CTL */
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK06_CTL_BTSCH_BANK06_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK07_CTL */
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK07_CTL_BTSCH_BANK07_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK08_CTL */
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK08_CTL_BTSCH_BANK08_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK09_CTL */
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK09_CTL_BTSCH_BANK09_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK10_CTL */
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK10_CTL_BTSCH_BANK10_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK11_CTL */
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK11_CTL_BTSCH_BANK11_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK12_CTL */
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK12_CTL_BTSCH_BANK12_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK13_CTL */
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK13_CTL_BTSCH_BANK13_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK14_CTL */
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK14_CTL_BTSCH_BANK14_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK15_CTL */
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_ENABLE_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_ENABLE_ONCE_Pos 1UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_ENABLE_ONCE_Msk 0x2UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_DROP_EN_Pos 2UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_DROP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_IRQ_EN_Pos 3UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_IRQ_EN_Msk 0x78UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_DROP_THD_Pos 7UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_DROP_THD_Msk 0x780UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_REPEAT_EN_Pos 11UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_REPEAT_EN_Msk 0x800UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_TICK_Pos 14UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_TICK_Msk 0x4000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_WRMODE_Pos 15UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_WRMODE_Msk 0x8000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_EVENT_SEL_Pos 16UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_EVENT_SEL_Msk 0x70000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_RISING_SEL_Pos 19UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_RISING_SEL_Msk 0x180000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_FALLING_SEL_Pos 21UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_FALLING_SEL_Msk 0x600000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_SLOT_MODE_EN_Pos 23UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_SLOT_MODE_EN_Msk 0x800000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_FRAME_MODE_EN_Pos 24UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_FRAME_MODE_EN_Msk 0x1000000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_SRC_SEL_Pos 25UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_SRC_SEL_Msk 0x6000000UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_REPEAT_COUNT_Pos 27UL
#define BTSS_FWONLY_BTSCH_BANK15_CTL_BTSCH_BANK15_CTL_REPEAT_COUNT_Msk 0x78000000UL
/* BTSS_FWONLY.BTSCH_BANK00_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK00_TIME_CTL_BTSCH_BANK00_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK00_TIME_CTL_BTSCH_BANK00_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK01_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK01_TIME_CTL_BTSCH_BANK01_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK01_TIME_CTL_BTSCH_BANK01_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK02_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK02_TIME_CTL_BTSCH_BANK02_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK02_TIME_CTL_BTSCH_BANK02_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK03_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK03_TIME_CTL_BTSCH_BANK03_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK03_TIME_CTL_BTSCH_BANK03_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK04_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK04_TIME_CTL_BTSCH_BANK04_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK04_TIME_CTL_BTSCH_BANK04_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK05_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK05_TIME_CTL_BTSCH_BANK05_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK05_TIME_CTL_BTSCH_BANK05_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK06_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK06_TIME_CTL_BTSCH_BANK06_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK06_TIME_CTL_BTSCH_BANK06_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK07_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK07_TIME_CTL_BTSCH_BANK07_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK07_TIME_CTL_BTSCH_BANK07_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK08_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK08_TIME_CTL_BTSCH_BANK08_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK08_TIME_CTL_BTSCH_BANK08_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK09_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK09_TIME_CTL_BTSCH_BANK09_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK09_TIME_CTL_BTSCH_BANK09_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK10_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK10_TIME_CTL_BTSCH_BANK10_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK10_TIME_CTL_BTSCH_BANK10_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK11_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK11_TIME_CTL_BTSCH_BANK11_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK11_TIME_CTL_BTSCH_BANK11_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK12_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK12_TIME_CTL_BTSCH_BANK12_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK12_TIME_CTL_BTSCH_BANK12_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK13_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK13_TIME_CTL_BTSCH_BANK13_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK13_TIME_CTL_BTSCH_BANK13_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK14_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK14_TIME_CTL_BTSCH_BANK14_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK14_TIME_CTL_BTSCH_BANK14_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK15_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK15_TIME_CTL_BTSCH_BANK15_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK15_TIME_CTL_BTSCH_BANK15_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK00_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK00_DELTA_TIME_CTL_BTSCH_BANK00_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK00_DELTA_TIME_CTL_BTSCH_BANK00_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK01_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK01_DELTA_TIME_CTL_BTSCH_BANK01_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK01_DELTA_TIME_CTL_BTSCH_BANK01_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK02_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK02_DELTA_TIME_CTL_BTSCH_BANK02_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK02_DELTA_TIME_CTL_BTSCH_BANK02_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK03_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK03_DELTA_TIME_CTL_BTSCH_BANK03_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK03_DELTA_TIME_CTL_BTSCH_BANK03_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK04_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK04_DELTA_TIME_CTL_BTSCH_BANK04_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK04_DELTA_TIME_CTL_BTSCH_BANK04_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK05_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK05_DELTA_TIME_CTL_BTSCH_BANK05_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK05_DELTA_TIME_CTL_BTSCH_BANK05_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK06_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK06_DELTA_TIME_CTL_BTSCH_BANK06_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK06_DELTA_TIME_CTL_BTSCH_BANK06_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK07_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK07_DELTA_TIME_CTL_BTSCH_BANK07_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK07_DELTA_TIME_CTL_BTSCH_BANK07_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK08_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK08_DELTA_TIME_CTL_BTSCH_BANK08_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK08_DELTA_TIME_CTL_BTSCH_BANK08_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK09_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK09_DELTA_TIME_CTL_BTSCH_BANK09_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK09_DELTA_TIME_CTL_BTSCH_BANK09_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK10_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK10_DELTA_TIME_CTL_BTSCH_BANK10_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK10_DELTA_TIME_CTL_BTSCH_BANK10_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK11_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK11_DELTA_TIME_CTL_BTSCH_BANK11_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK11_DELTA_TIME_CTL_BTSCH_BANK11_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK12_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK12_DELTA_TIME_CTL_BTSCH_BANK12_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK12_DELTA_TIME_CTL_BTSCH_BANK12_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK13_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK13_DELTA_TIME_CTL_BTSCH_BANK13_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK13_DELTA_TIME_CTL_BTSCH_BANK13_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK14_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK14_DELTA_TIME_CTL_BTSCH_BANK14_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK14_DELTA_TIME_CTL_BTSCH_BANK14_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK15_DELTA_TIME_CTL */
#define BTSS_FWONLY_BTSCH_BANK15_DELTA_TIME_CTL_BTSCH_BANK15_DELTA_TIME_CTL_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK15_DELTA_TIME_CTL_BTSCH_BANK15_DELTA_TIME_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK00_CFG */
#define BTSS_FWONLY_BTSCH_BANK00_CFG_BTSCH_BANK00_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK00_CFG_BTSCH_BANK00_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK00_CFG_BTSCH_BANK00_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK00_CFG_BTSCH_BANK00_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK01_CFG */
#define BTSS_FWONLY_BTSCH_BANK01_CFG_BTSCH_BANK01_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK01_CFG_BTSCH_BANK01_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK01_CFG_BTSCH_BANK01_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK01_CFG_BTSCH_BANK01_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK02_CFG */
#define BTSS_FWONLY_BTSCH_BANK02_CFG_BTSCH_BANK02_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK02_CFG_BTSCH_BANK02_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK02_CFG_BTSCH_BANK02_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK02_CFG_BTSCH_BANK02_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK03_CFG */
#define BTSS_FWONLY_BTSCH_BANK03_CFG_BTSCH_BANK03_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK03_CFG_BTSCH_BANK03_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK03_CFG_BTSCH_BANK03_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK03_CFG_BTSCH_BANK03_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK04_CFG */
#define BTSS_FWONLY_BTSCH_BANK04_CFG_BTSCH_BANK04_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK04_CFG_BTSCH_BANK04_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK04_CFG_BTSCH_BANK04_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK04_CFG_BTSCH_BANK04_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK05_CFG */
#define BTSS_FWONLY_BTSCH_BANK05_CFG_BTSCH_BANK05_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK05_CFG_BTSCH_BANK05_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK05_CFG_BTSCH_BANK05_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK05_CFG_BTSCH_BANK05_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK06_CFG */
#define BTSS_FWONLY_BTSCH_BANK06_CFG_BTSCH_BANK06_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK06_CFG_BTSCH_BANK06_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK06_CFG_BTSCH_BANK06_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK06_CFG_BTSCH_BANK06_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK07_CFG */
#define BTSS_FWONLY_BTSCH_BANK07_CFG_BTSCH_BANK07_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK07_CFG_BTSCH_BANK07_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK07_CFG_BTSCH_BANK07_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK07_CFG_BTSCH_BANK07_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK08_CFG */
#define BTSS_FWONLY_BTSCH_BANK08_CFG_BTSCH_BANK08_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK08_CFG_BTSCH_BANK08_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK08_CFG_BTSCH_BANK08_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK08_CFG_BTSCH_BANK08_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK09_CFG */
#define BTSS_FWONLY_BTSCH_BANK09_CFG_BTSCH_BANK09_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK09_CFG_BTSCH_BANK09_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK09_CFG_BTSCH_BANK09_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK09_CFG_BTSCH_BANK09_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK10_CFG */
#define BTSS_FWONLY_BTSCH_BANK10_CFG_BTSCH_BANK10_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK10_CFG_BTSCH_BANK10_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK10_CFG_BTSCH_BANK10_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK10_CFG_BTSCH_BANK10_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK11_CFG */
#define BTSS_FWONLY_BTSCH_BANK11_CFG_BTSCH_BANK11_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK11_CFG_BTSCH_BANK11_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK11_CFG_BTSCH_BANK11_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK11_CFG_BTSCH_BANK11_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK12_CFG */
#define BTSS_FWONLY_BTSCH_BANK12_CFG_BTSCH_BANK12_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK12_CFG_BTSCH_BANK12_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK12_CFG_BTSCH_BANK12_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK12_CFG_BTSCH_BANK12_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK13_CFG */
#define BTSS_FWONLY_BTSCH_BANK13_CFG_BTSCH_BANK13_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK13_CFG_BTSCH_BANK13_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK13_CFG_BTSCH_BANK13_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK13_CFG_BTSCH_BANK13_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK14_CFG */
#define BTSS_FWONLY_BTSCH_BANK14_CFG_BTSCH_BANK14_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK14_CFG_BTSCH_BANK14_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK14_CFG_BTSCH_BANK14_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK14_CFG_BTSCH_BANK14_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK15_CFG */
#define BTSS_FWONLY_BTSCH_BANK15_CFG_BTSCH_BANK15_CFG_STR_ADDR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK15_CFG_BTSCH_BANK15_CFG_STR_ADDR_Msk 0xFUL
#define BTSS_FWONLY_BTSCH_BANK15_CFG_BTSCH_BANK15_CFG_LENGTH_Pos 4UL
#define BTSS_FWONLY_BTSCH_BANK15_CFG_BTSCH_BANK15_CFG_LENGTH_Msk 0xF0UL
/* BTSS_FWONLY.BTSCH_BANK00_PTR */
#define BTSS_FWONLY_BTSCH_BANK00_PTR_BTSCH_BANK00_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK00_PTR_BTSCH_BANK00_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK01_PTR */
#define BTSS_FWONLY_BTSCH_BANK01_PTR_BTSCH_BANK01_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK01_PTR_BTSCH_BANK01_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK02_PTR */
#define BTSS_FWONLY_BTSCH_BANK02_PTR_BTSCH_BANK02_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK02_PTR_BTSCH_BANK02_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK03_PTR */
#define BTSS_FWONLY_BTSCH_BANK03_PTR_BTSCH_BANK03_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK03_PTR_BTSCH_BANK03_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK04_PTR */
#define BTSS_FWONLY_BTSCH_BANK04_PTR_BTSCH_BANK04_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK04_PTR_BTSCH_BANK04_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK05_PTR */
#define BTSS_FWONLY_BTSCH_BANK05_PTR_BTSCH_BANK05_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK05_PTR_BTSCH_BANK05_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK06_PTR */
#define BTSS_FWONLY_BTSCH_BANK06_PTR_BTSCH_BANK06_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK06_PTR_BTSCH_BANK06_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK07_PTR */
#define BTSS_FWONLY_BTSCH_BANK07_PTR_BTSCH_BANK07_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK07_PTR_BTSCH_BANK07_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK08_PTR */
#define BTSS_FWONLY_BTSCH_BANK08_PTR_BTSCH_BANK08_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK08_PTR_BTSCH_BANK08_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK09_PTR */
#define BTSS_FWONLY_BTSCH_BANK09_PTR_BTSCH_BANK09_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK09_PTR_BTSCH_BANK09_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK10_PTR */
#define BTSS_FWONLY_BTSCH_BANK10_PTR_BTSCH_BANK10_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK10_PTR_BTSCH_BANK10_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK11_PTR */
#define BTSS_FWONLY_BTSCH_BANK11_PTR_BTSCH_BANK11_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK11_PTR_BTSCH_BANK11_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK12_PTR */
#define BTSS_FWONLY_BTSCH_BANK12_PTR_BTSCH_BANK12_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK12_PTR_BTSCH_BANK12_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK13_PTR */
#define BTSS_FWONLY_BTSCH_BANK13_PTR_BTSCH_BANK13_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK13_PTR_BTSCH_BANK13_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK14_PTR */
#define BTSS_FWONLY_BTSCH_BANK14_PTR_BTSCH_BANK14_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK14_PTR_BTSCH_BANK14_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTSCH_BANK15_PTR */
#define BTSS_FWONLY_BTSCH_BANK15_PTR_BTSCH_BANK15_PTR_Pos 0UL
#define BTSS_FWONLY_BTSCH_BANK15_PTR_BTSCH_BANK15_PTR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.IRK_LIST_MEM_START */
#define BTSS_FWONLY_IRK_LIST_MEM_START_IRK_LIST_MEM_START_Pos 0UL
#define BTSS_FWONLY_IRK_LIST_MEM_START_IRK_LIST_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.IRK_LIST_MEM_END */
#define BTSS_FWONLY_IRK_LIST_MEM_END_IRK_LIST_MEM_END_Pos 0UL
#define BTSS_FWONLY_IRK_LIST_MEM_END_IRK_LIST_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WHITE_LIST_MEM_START */
#define BTSS_FWONLY_WHITE_LIST_MEM_START_WHITE_LIST_MEM_START_Pos 0UL
#define BTSS_FWONLY_WHITE_LIST_MEM_START_WHITE_LIST_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WHITE_LIST_MEM_HI_START */
#define BTSS_FWONLY_WHITE_LIST_MEM_HI_START_WHITE_LIST_MEM_HI_START_Pos 0UL
#define BTSS_FWONLY_WHITE_LIST_MEM_HI_START_WHITE_LIST_MEM_HI_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.WHITE_LIST_MEM_END */
#define BTSS_FWONLY_WHITE_LIST_MEM_END_WHITE_LIST_MEM_END_Pos 0UL
#define BTSS_FWONLY_WHITE_LIST_MEM_END_WHITE_LIST_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CRC_MEM_START */
#define BTSS_FWONLY_CRC_MEM_START_CRC_MEM_START_Pos 0UL
#define BTSS_FWONLY_CRC_MEM_START_CRC_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CRC_MEM_END */
#define BTSS_FWONLY_CRC_MEM_END_CRC_MEM_END_Pos 0UL
#define BTSS_FWONLY_CRC_MEM_END_CRC_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_MEM_START */
#define BTSS_FWONLY_CIPHER_CALC_MEM_START_CIPHER_CALC_MEM_START_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_MEM_START_CIPHER_CALC_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.CIPHER_CALC_MEM_END */
#define BTSS_FWONLY_CIPHER_CALC_MEM_END_CIPHER_CALC_MEM_END_Pos 0UL
#define BTSS_FWONLY_CIPHER_CALC_MEM_END_CIPHER_CALC_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADI_MEM_START */
#define BTSS_FWONLY_ADI_MEM_START_ADI_MEM_START_Pos 0UL
#define BTSS_FWONLY_ADI_MEM_START_ADI_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADI_MEM_END */
#define BTSS_FWONLY_ADI_MEM_END_ADI_MEM_END_Pos 0UL
#define BTSS_FWONLY_ADI_MEM_END_ADI_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_ADDR_MEM_START */
#define BTSS_FWONLY_ADV_ADDR_MEM_START_ADV_ADDR_MEM_START_Pos 0UL
#define BTSS_FWONLY_ADV_ADDR_MEM_START_ADV_ADDR_MEM_START_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.ADV_ADDR_MEM_END */
#define BTSS_FWONLY_ADV_ADDR_MEM_END_ADV_ADDR_MEM_END_Pos 0UL
#define BTSS_FWONLY_ADV_ADDR_MEM_END_ADV_ADDR_MEM_END_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PSKSYNCWORDLOW32BIT */
#define BTSS_FWONLY_PSKSYNCWORDLOW32BIT_PSKSYNCWORDLOW32BIT_Pos 0UL
#define BTSS_FWONLY_PSKSYNCWORDLOW32BIT_PSKSYNCWORDLOW32BIT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PSKSYNCWORDHIGH16BIT */
#define BTSS_FWONLY_PSKSYNCWORDHIGH16BIT_PSKSYNCWORDHIGH16BIT_Pos 0UL
#define BTSS_FWONLY_PSKSYNCWORDHIGH16BIT_PSKSYNCWORDHIGH16BIT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RXPSKCTRL1_0 */
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_2_0_Pos 0UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_2_0_Msk 0x7UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_5_3_Pos 3UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_5_3_Msk 0x38UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_8_6_Pos 6UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_8_6_Msk 0x1C0UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_11_9_Pos 9UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_11_9_Msk 0xE00UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_1_0_Pos 12UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_1_0_Msk 0x3000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_3_2_Pos 14UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_3_2_Msk 0xC000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_14_12_Pos 16UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_14_12_Msk 0x70000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_17_15_Pos 19UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_17_15_Msk 0x380000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_20_18_Pos 22UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_20_18_Msk 0x1C00000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_23_21_Pos 25UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RX8PSKLUT_23_21_Msk 0xE000000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_5_4_Pos 28UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_5_4_Msk 0x30000000UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_7_6_Pos 30UL
#define BTSS_FWONLY_RXPSKCTRL1_0_RXPSKCTRL1_0_RXQPSKLUT_7_6_Msk 0xC0000000UL
/* BTSS_FWONLY.RXPSKCTRL3 */
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_STOPCNTFROMHEC_Pos 0UL
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_STOPCNTFROMHEC_Msk 0xFFUL
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_TTRKTHRESHNEG_Pos 8UL
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_TTRKTHRESHNEG_Msk 0xF00UL
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_TTRKTHRESHPOS_Pos 12UL
#define BTSS_FWONLY_RXPSKCTRL3_RXPSKCTRL3_TTRKTHRESHPOS_Msk 0xF000UL
/* BTSS_FWONLY.RXPSKCTRL2_4 */
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_FORCEFREQOFF_Pos 0UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_FORCEFREQOFF_Msk 0xFFFUL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_FORCEFREQOFFEN_Pos 12UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_FORCEFREQOFFEN_Msk 0x1000UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_RX_STOVRVAL_Pos 13UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_RX_STOVRVAL_Msk 0x2000UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_RX_STOVR_Pos 14UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_RX_STOVR_Msk 0x4000UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_PSKFREERUN_Pos 15UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_PSKFREERUN_Msk 0x8000UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_ENDPSKSYNC_Pos 16UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_ENDPSKSYNC_Msk 0xFF0000UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_ENDPSKGUARD_Pos 24UL
#define BTSS_FWONLY_RXPSKCTRL2_4_RXPSKCTRL2_4_ENDPSKGUARD_Msk 0xFF000000UL
/* BTSS_FWONLY.TXQPSKLUTCTRL_RXPSKPHERR1 */
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_PSKERRTHRQPSK_Pos 0UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_PSKERRTHRQPSK_Msk 0x7FUL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_PSKERRTHR8PSK_Pos 8UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_PSKERRTHR8PSK_Msk 0x7F00UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_2_0_Pos 16UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_2_0_Msk 0x70000UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_5_3_Pos 19UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_5_3_Msk 0x380000UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_8_6_Pos 22UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_8_6_Msk 0x1C00000UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_11_9_Pos 25UL
#define BTSS_FWONLY_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUTCTRL_RXPSKPHERR1_TXQPSKLUT_11_9_Msk 0xE000000UL
/* BTSS_FWONLY.TX8PSKLUTCTRL1_0 */
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_2_0_Pos 0UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_2_0_Msk 0x7UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_5_3_Pos 3UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_5_3_Msk 0x38UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_8_6_Pos 6UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_8_6_Msk 0x1C0UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_11_9_Pos 9UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_11_9_Msk 0xE00UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_14_12_Pos 16UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_14_12_Msk 0x70000UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_17_15_Pos 19UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_17_15_Msk 0x380000UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_20_18_Pos 22UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_20_18_Msk 0x1C00000UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_23_21_Pos 25UL
#define BTSS_FWONLY_TX8PSKLUTCTRL1_0_TX8PSKLUTCTRL1_0_TX8PSKLUT_23_21_Msk 0xE000000UL
/* BTSS_FWONLY.RXPSKMAGERR */
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_MAGERRCNT_Pos 0UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_MAGERRCNT_Msk 0xFFFUL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL4THRLO_Pos 12UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL4THRLO_Msk 0x1000UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL4THRHI_Pos 13UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL4THRHI_Msk 0x2000UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL8THRLO_Pos 14UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL8THRLO_Msk 0x4000UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL8THRHI_Pos 15UL
#define BTSS_FWONLY_RXPSKMAGERR_RXPSKMAGERR_SEL8THRHI_Msk 0x8000UL
/* BTSS_FWONLY.RXPSKPHERRACCUM_AVGMAXRO */
#define BTSS_FWONLY_RXPSKPHERRACCUM_AVGMAXRO_RXPSKPHERRACCUM_AVGMAXRO_PHERRAVGMAX_Pos 0UL
#define BTSS_FWONLY_RXPSKPHERRACCUM_AVGMAXRO_RXPSKPHERRACCUM_AVGMAXRO_PHERRAVGMAX_Msk 0x7FFUL
#define BTSS_FWONLY_RXPSKPHERRACCUM_AVGMAXRO_RXPSKPHERRACCUM_AVGMAXRO_PHERRACCUM_Pos 16UL
#define BTSS_FWONLY_RXPSKPHERRACCUM_AVGMAXRO_RXPSKPHERRACCUM_AVGMAXRO_PHERRACCUM_Msk 0xFFFF0000UL
/* BTSS_FWONLY.RXPSKPHERRCNT_SYMBOLCNTRO */
#define BTSS_FWONLY_RXPSKPHERRCNT_SYMBOLCNTRO_RXPSKPHERRCNT_SYMBOLCNTRO_SYMBOLCNT_Pos 0UL
#define BTSS_FWONLY_RXPSKPHERRCNT_SYMBOLCNTRO_RXPSKPHERRCNT_SYMBOLCNTRO_SYMBOLCNT_Msk 0xFFFUL
#define BTSS_FWONLY_RXPSKPHERRCNT_SYMBOLCNTRO_RXPSKPHERRCNT_SYMBOLCNTRO_PHERRCNT_Pos 16UL
#define BTSS_FWONLY_RXPSKPHERRCNT_SYMBOLCNTRO_RXPSKPHERRCNT_SYMBOLCNTRO_PHERRCNT_Msk 0xFFF0000UL
/* BTSS_FWONLY.RXPSKPHERRMAGCNTRO */
#define BTSS_FWONLY_RXPSKPHERRMAGCNTRO_RXPSKPHERRMAGCNTRO_Pos 0UL
#define BTSS_FWONLY_RXPSKPHERRMAGCNTRO_RXPSKPHERRMAGCNTRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PSKCORDICMAGRO */
#define BTSS_FWONLY_PSKCORDICMAGRO_PSKCORDICMAGRO_Pos 0UL
#define BTSS_FWONLY_PSKCORDICMAGRO_PSKCORDICMAGRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.QPSKGAIN */
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_QPSKGAIN_Pos 0UL
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_QPSKGAIN_Msk 0x7FUL
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_ENABLEQPSKGAIN_Pos 7UL
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_ENABLEQPSKGAIN_Msk 0x80UL
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_LIMITU_A_BLK_Pos 8UL
#define BTSS_FWONLY_QPSKGAIN_QPSKGAIN_LIMITU_A_BLK_Msk 0x7F00UL
/* BTSS_FWONLY.RXBLOCKSELBDR_EDR */
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_ADCCLKSEL_EDR_Pos 0UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_ADCCLKSEL_EDR_Msk 0x1UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_RXIFSEL_EDR_Pos 1UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_RXIFSEL_EDR_Msk 0x6UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPCSDFSEL_EDR_Pos 6UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPCSDFSEL_EDR_Msk 0x40UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPRXRASEL_EDR_Pos 8UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPRXRASEL_EDR_Msk 0x100UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPC2PSEL_EDR_Pos 10UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPC2PSEL_EDR_Msk 0x400UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_DIRMODBIQUADSEL_EDR_Pos 12UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_DIRMODBIQUADSEL_EDR_Msk 0x1000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCENLINTAB_EDR_Pos 13UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCENLINTAB_EDR_Msk 0x2000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCLUTRAMSEL_EDR_Pos 14UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCLUTRAMSEL_EDR_Msk 0xC000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_ADCCLKSEL_BDR_Pos 16UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_ADCCLKSEL_BDR_Msk 0x10000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_RXIFSEL_BDR_Pos 17UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_RXIFSEL_BDR_Msk 0x60000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_TXRFSEL_BDR_Pos 19UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_TXRFSEL_BDR_Msk 0x180000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPCSDFSEL_BDR_Pos 22UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPCSDFSEL_BDR_Msk 0x400000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPRXRASEL_BDR_Pos 24UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPRXRASEL_BDR_Msk 0x1000000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPC2PSEL_BDR_Pos 26UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_LPC2PSEL_BDR_Msk 0x4000000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_DIRMODBIQUADSEL_BDR_Pos 28UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_DIRMODBIQUADSEL_BDR_Msk 0x10000000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCENLINTAB_BDR_Pos 29UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCENLINTAB_BDR_Msk 0x20000000UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCLUTRAMSEL_BDR_Pos 30UL
#define BTSS_FWONLY_RXBLOCKSELBDR_EDR_RXBLOCKSELBDR_EDR_BTAGCLUTRAMSEL_BDR_Msk 0xC0000000UL
/* BTSS_FWONLY.TX_DIGGAINQ2_Q1 */
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ2_Pos 0UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ2_Msk 0x1FUL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ1_Pos 5UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ1_Msk 0x3E0UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ0_Pos 10UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ0_Msk 0x7C00UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINP0_Pos 16UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINP0_Msk 0x1F0000UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ4_Pos 21UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ4_Msk 0x3E00000UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ3_Pos 26UL
#define BTSS_FWONLY_TX_DIGGAINQ2_Q1_TX_DIGGAINQ2_Q1_TXDIGGAINQ3_Msk 0x7C000000UL
/* BTSS_FWONLY.TX_DIGGAINQ4_Q3 */
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP3_Pos 0UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP3_Msk 0x1FUL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP2_Pos 5UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP2_Msk 0x3E0UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP1_Pos 10UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP1_Msk 0x7C00UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP4_Pos 16UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_TXDIGGAINP4_Msk 0x1F0000UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_FSKAMP8PSK_Pos 21UL
#define BTSS_FWONLY_TX_DIGGAINQ4_Q3_TX_DIGGAINQ4_Q3_FSKAMP8PSK_Msk 0x7E00000UL
/* BTSS_FWONLY.BDRMLSE2_1 */
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K1_MULT_VALUE_Pos 0UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K1_MULT_VALUE_Msk 0x7UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K1_MULT_VALUE_Pos 3UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K1_MULT_VALUE_Msk 0x38UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K2_MULT_VALUE_Pos 6UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K2_MULT_VALUE_Msk 0x1C0UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K2_MULT_VALUE_Pos 9UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K2_MULT_VALUE_Msk 0xE00UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K1_SHFT_Pos 12UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K1_SHFT_Msk 0xF000UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K1_SHFT_Pos 16UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K1_SHFT_Msk 0xF0000UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K2_SHFT_Pos 20UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLL_K2_SHFT_Msk 0xF00000UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K2_SHFT_Pos 24UL
#define BTSS_FWONLY_BDRMLSE2_1_BDRMLSE2_1_MLSE_PARAMS_IN_PLLWIDE_K2_SHFT_Msk 0xF000000UL
/* BTSS_FWONLY.BDRMLSE4_3 */
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_PLLWIDEINITBITS_Pos 0UL
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_PLLWIDEINITBITS_Msk 0x3FUL
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_FRACDEL_Pos 7UL
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_FRACDEL_Msk 0x780UL
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_INTDEL_Pos 11UL
#define BTSS_FWONLY_BDRMLSE4_3_BDRMLSE4_3_MLSE_PARAMS_IN_INTDEL_Msk 0x1800UL
/* BTSS_FWONLY.WEAKSYMBTHRESDQPSK_D8PSK */
#define BTSS_FWONLY_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESD8PSK_11_0_Pos 0UL
#define BTSS_FWONLY_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESD8PSK_11_0_Msk 0xFFFUL
#define BTSS_FWONLY_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_11_0_Pos 16UL
#define BTSS_FWONLY_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_D8PSK_WEAKSYMBTHRESDQPSK_11_0_Msk 0xFFF0000UL
/* BTSS_FWONLY.PSKACCCNTRO */
#define BTSS_FWONLY_PSKACCCNTRO_PSKACCCNTRO_Pos 0UL
#define BTSS_FWONLY_PSKACCCNTRO_PSKACCCNTRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTMMDINJENSEL */
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJ_EN_Pos 0UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJ_EN_Msk 0x1UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJLUTLEN_Pos 2UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJLUTLEN_Msk 0xFCUL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJGFSKBITPAT_Pos 8UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJGFSKBITPAT_Msk 0xFF00UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJSEL_Pos 16UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJSEL_Msk 0x30000UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJDC_Pos 18UL
#define BTSS_FWONLY_BTMMDINJENSEL_BTMMDINJENSEL_MMDINJDC_Msk 0xFFFC0000UL
/* BTSS_FWONLY.BTMMDINJCAPDELAY */
#define BTSS_FWONLY_BTMMDINJCAPDELAY_BTMMDINJCAPDELAY_Pos 0UL
#define BTSS_FWONLY_BTMMDINJCAPDELAY_BTMMDINJCAPDELAY_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.HADMMEASK1_01 */
#define BTSS_FWONLY_HADMMEASK1_01_HADMMEASK1_01_HADM_PLL_K1_1_Pos 0UL
#define BTSS_FWONLY_HADMMEASK1_01_HADMMEASK1_01_HADM_PLL_K1_1_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK1_01_HADMMEASK1_01_HADM_PLL_K1_0_Pos 16UL
#define BTSS_FWONLY_HADMMEASK1_01_HADMMEASK1_01_HADM_PLL_K1_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK1_23 */
#define BTSS_FWONLY_HADMMEASK1_23_HADMMEASK1_23_HADM_PLL_K1_3_Pos 0UL
#define BTSS_FWONLY_HADMMEASK1_23_HADMMEASK1_23_HADM_PLL_K1_3_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK1_23_HADMMEASK1_23_HADM_PLL_K1_2_Pos 16UL
#define BTSS_FWONLY_HADMMEASK1_23_HADMMEASK1_23_HADM_PLL_K1_2_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK1_45 */
#define BTSS_FWONLY_HADMMEASK1_45_HADMMEASK1_45_HADM_PLL_K1_5_Pos 0UL
#define BTSS_FWONLY_HADMMEASK1_45_HADMMEASK1_45_HADM_PLL_K1_5_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK1_45_HADMMEASK1_45_HADM_PLL_K1_4_Pos 16UL
#define BTSS_FWONLY_HADMMEASK1_45_HADMMEASK1_45_HADM_PLL_K1_4_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK1_67 */
#define BTSS_FWONLY_HADMMEASK1_67_HADMMEASK1_67_HADM_PLL_K1_7_Pos 0UL
#define BTSS_FWONLY_HADMMEASK1_67_HADMMEASK1_67_HADM_PLL_K1_7_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK1_67_HADMMEASK1_67_HADM_PLL_K1_6_Pos 16UL
#define BTSS_FWONLY_HADMMEASK1_67_HADMMEASK1_67_HADM_PLL_K1_6_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK1_89 */
#define BTSS_FWONLY_HADMMEASK1_89_HADMMEASK1_89_HADM_PLL_K1_9_Pos 0UL
#define BTSS_FWONLY_HADMMEASK1_89_HADMMEASK1_89_HADM_PLL_K1_9_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK1_89_HADMMEASK1_89_HADM_PLL_K1_8_Pos 16UL
#define BTSS_FWONLY_HADMMEASK1_89_HADMMEASK1_89_HADM_PLL_K1_8_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK2_01 */
#define BTSS_FWONLY_HADMMEASK2_01_HADMMEASK2_01_HADM_PLL_K2_1_Pos 0UL
#define BTSS_FWONLY_HADMMEASK2_01_HADMMEASK2_01_HADM_PLL_K2_1_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK2_01_HADMMEASK2_01_HADM_PLL_K2_0_Pos 16UL
#define BTSS_FWONLY_HADMMEASK2_01_HADMMEASK2_01_HADM_PLL_K2_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK2_23 */
#define BTSS_FWONLY_HADMMEASK2_23_HADMMEASK2_23_HADM_PLL_K2_3_Pos 0UL
#define BTSS_FWONLY_HADMMEASK2_23_HADMMEASK2_23_HADM_PLL_K2_3_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK2_23_HADMMEASK2_23_HADM_PLL_K2_2_Pos 16UL
#define BTSS_FWONLY_HADMMEASK2_23_HADMMEASK2_23_HADM_PLL_K2_2_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK2_45 */
#define BTSS_FWONLY_HADMMEASK2_45_HADMMEASK2_45_HADM_PLL_K2_5_Pos 0UL
#define BTSS_FWONLY_HADMMEASK2_45_HADMMEASK2_45_HADM_PLL_K2_5_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK2_45_HADMMEASK2_45_HADM_PLL_K2_4_Pos 16UL
#define BTSS_FWONLY_HADMMEASK2_45_HADMMEASK2_45_HADM_PLL_K2_4_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK2_67 */
#define BTSS_FWONLY_HADMMEASK2_67_HADMMEASK2_67_HADM_PLL_K2_7_Pos 0UL
#define BTSS_FWONLY_HADMMEASK2_67_HADMMEASK2_67_HADM_PLL_K2_7_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK2_67_HADMMEASK2_67_HADM_PLL_K2_6_Pos 16UL
#define BTSS_FWONLY_HADMMEASK2_67_HADMMEASK2_67_HADM_PLL_K2_6_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK2_89 */
#define BTSS_FWONLY_HADMMEASK2_89_HADMMEASK2_89_HADM_PLL_K2_9_Pos 0UL
#define BTSS_FWONLY_HADMMEASK2_89_HADMMEASK2_89_HADM_PLL_K2_9_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK2_89_HADMMEASK2_89_HADM_PLL_K2_8_Pos 16UL
#define BTSS_FWONLY_HADMMEASK2_89_HADMMEASK2_89_HADM_PLL_K2_8_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASK12_F */
#define BTSS_FWONLY_HADMMEASK12_F_HADMMEASK12_F_HADM_PLL_K1_F_Pos 0UL
#define BTSS_FWONLY_HADMMEASK12_F_HADMMEASK12_F_HADM_PLL_K1_F_Msk 0x3FFFUL
#define BTSS_FWONLY_HADMMEASK12_F_HADMMEASK12_F_HADM_PLL_K2_F_Pos 16UL
#define BTSS_FWONLY_HADMMEASK12_F_HADMMEASK12_F_HADM_PLL_K2_F_Msk 0x3FFF0000UL
/* BTSS_FWONLY.HADMMEASITER0123 */
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_0_Pos 0UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_0_Msk 0xFFUL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_1_Pos 8UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_1_Msk 0xFF00UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_2_Pos 16UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_2_Msk 0xFF0000UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_3_Pos 24UL
#define BTSS_FWONLY_HADMMEASITER0123_HADMMEASITER0123_HADM_PLL_K_ITER_3_Msk 0xFF000000UL
/* BTSS_FWONLY.HADMMEASITER4567 */
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_4_Pos 0UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_4_Msk 0xFFUL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_5_Pos 8UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_5_Msk 0xFF00UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_6_Pos 16UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_6_Msk 0xFF0000UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_7_Pos 24UL
#define BTSS_FWONLY_HADMMEASITER4567_HADMMEASITER4567_HADM_PLL_K_ITER_7_Msk 0xFF000000UL
/* BTSS_FWONLY.HADMMEASITER89F */
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_8_Pos 0UL
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_8_Msk 0xFFUL
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_9_Pos 8UL
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_9_Msk 0xFF00UL
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_F_Pos 16UL
#define BTSS_FWONLY_HADMMEASITER89F_HADMMEASITER89F_HADM_PLL_K_ITER_F_Msk 0xFF0000UL
/* BTSS_FWONLY.HADMCTRL */
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_MODE_Pos 0UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_MODE_Msk 0x3UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_ROLE_Pos 2UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_ROLE_Msk 0x4UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_TONE_AMP_Pos 3UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_TONE_AMP_Msk 0x7FF8UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_MEAS_DLY_Pos 15UL
#define BTSS_FWONLY_HADMCTRL_HADMCTRL_HADM_MEAS_DLY_Msk 0xFFF8000UL
/* BTSS_FWONLY.HADMNCOSTEP */
#define BTSS_FWONLY_HADMNCOSTEP_HADMNCOSTEP_HADM_NCO_STEP_LOW_Pos 0UL
#define BTSS_FWONLY_HADMNCOSTEP_HADMNCOSTEP_HADM_NCO_STEP_LOW_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMNCOSTEP_HADMNCOSTEP_HADM_NCO_STEP_HIGH_Pos 16UL
#define BTSS_FWONLY_HADMNCOSTEP_HADMNCOSTEP_HADM_NCO_STEP_HIGH_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMCAL_DCOCCTRL */
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCEN_Pos 0UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCEN_Msk 0x1UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCLOOPGAIN_Pos 1UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCLOOPGAIN_Msk 0x1EUL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCACCLEN_Pos 5UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_DCOCACCLEN_Msk 0x20UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_HADMCALCSFEN_Pos 6UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_HADMCALCSFEN_Msk 0x40UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_HADMCALALPHA_Pos 7UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_HADMCALALPHA_Msk 0x180UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_POSTRAIQLOFTCOMPEN_OVRVAL_Pos 9UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_POSTRAIQLOFTCOMPEN_OVRVAL_Msk 0x200UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_POSTRAIQLOFTCOMPEN_OVR_Pos 10UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_POSTRAIQLOFTCOMPEN_OVR_Msk 0x400UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_MODE0MASK_Pos 11UL
#define BTSS_FWONLY_HADMCAL_DCOCCTRL_HADMCAL_DCOCCTRL_MODE0MASK_Msk 0x3800UL
/* BTSS_FWONLY.HADMCALPHASORIQ */
#define BTSS_FWONLY_HADMCALPHASORIQ_HADMCALPHASORIQ_HADMCALPHASORQ_Pos 0UL
#define BTSS_FWONLY_HADMCALPHASORIQ_HADMCALPHASORIQ_HADMCALPHASORQ_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMCALPHASORIQ_HADMCALPHASORIQ_HADMCALPHASORI_Pos 16UL
#define BTSS_FWONLY_HADMCALPHASORIQ_HADMCALPHASORIQ_HADMCALPHASORI_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMFREQPHASEEST */
#define BTSS_FWONLY_HADMFREQPHASEEST_HADMFREQPHASEEST_HADMPHASEEST_Pos 0UL
#define BTSS_FWONLY_HADMFREQPHASEEST_HADMFREQPHASEEST_HADMPHASEEST_Msk 0x7FFFUL
#define BTSS_FWONLY_HADMFREQPHASEEST_HADMFREQPHASEEST_HADMFREQEST_Pos 16UL
#define BTSS_FWONLY_HADMFREQPHASEEST_HADMFREQPHASEEST_HADMFREQEST_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMCALPHASORIQ1 */
#define BTSS_FWONLY_HADMCALPHASORIQ1_HADMCALPHASORIQ1_HADMCALPHASORQ1_Pos 0UL
#define BTSS_FWONLY_HADMCALPHASORIQ1_HADMCALPHASORIQ1_HADMCALPHASORQ1_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMCALPHASORIQ1_HADMCALPHASORIQ1_HADMCALPHASORI1_Pos 16UL
#define BTSS_FWONLY_HADMCALPHASORIQ1_HADMCALPHASORIQ1_HADMCALPHASORI1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMFREQPHASEEST1 */
#define BTSS_FWONLY_HADMFREQPHASEEST1_HADMFREQPHASEEST1_HADMPHASEEST1_Pos 0UL
#define BTSS_FWONLY_HADMFREQPHASEEST1_HADMFREQPHASEEST1_HADMPHASEEST1_Msk 0x7FFFUL
#define BTSS_FWONLY_HADMFREQPHASEEST1_HADMFREQPHASEEST1_HADMFREQEST1_Pos 16UL
#define BTSS_FWONLY_HADMFREQPHASEEST1_HADMFREQPHASEEST1_HADMFREQEST1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMCALPHASORIQ2 */
#define BTSS_FWONLY_HADMCALPHASORIQ2_HADMCALPHASORIQ2_HADMCALPHASORQ2_Pos 0UL
#define BTSS_FWONLY_HADMCALPHASORIQ2_HADMCALPHASORIQ2_HADMCALPHASORQ2_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMCALPHASORIQ2_HADMCALPHASORIQ2_HADMCALPHASORI2_Pos 16UL
#define BTSS_FWONLY_HADMCALPHASORIQ2_HADMCALPHASORIQ2_HADMCALPHASORI2_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMFREQPHASEEST2 */
#define BTSS_FWONLY_HADMFREQPHASEEST2_HADMFREQPHASEEST2_HADMPHASEEST2_Pos 0UL
#define BTSS_FWONLY_HADMFREQPHASEEST2_HADMFREQPHASEEST2_HADMPHASEEST2_Msk 0x7FFFUL
#define BTSS_FWONLY_HADMFREQPHASEEST2_HADMFREQPHASEEST2_HADMFREQEST2_Pos 16UL
#define BTSS_FWONLY_HADMFREQPHASEEST2_HADMFREQPHASEEST2_HADMFREQEST2_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMCALPHASORIQ3 */
#define BTSS_FWONLY_HADMCALPHASORIQ3_HADMCALPHASORIQ3_HADMCALPHASORQ3_Pos 0UL
#define BTSS_FWONLY_HADMCALPHASORIQ3_HADMCALPHASORIQ3_HADMCALPHASORQ3_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMCALPHASORIQ3_HADMCALPHASORIQ3_HADMCALPHASORI3_Pos 16UL
#define BTSS_FWONLY_HADMCALPHASORIQ3_HADMCALPHASORIQ3_HADMCALPHASORI3_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMFREQPHASEEST3 */
#define BTSS_FWONLY_HADMFREQPHASEEST3_HADMFREQPHASEEST3_HADMPHASEEST3_Pos 0UL
#define BTSS_FWONLY_HADMFREQPHASEEST3_HADMFREQPHASEEST3_HADMPHASEEST3_Msk 0x7FFFUL
#define BTSS_FWONLY_HADMFREQPHASEEST3_HADMFREQPHASEEST3_HADMFREQEST3_Pos 16UL
#define BTSS_FWONLY_HADMFREQPHASEEST3_HADMFREQPHASEEST3_HADMFREQEST3_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMMODE0FREQEST1 */
#define BTSS_FWONLY_HADMMODE0FREQEST1_HADMMODE0FREQEST1_MODE0FREQEST1_Pos 0UL
#define BTSS_FWONLY_HADMMODE0FREQEST1_HADMMODE0FREQEST1_MODE0FREQEST1_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMMODE0FREQEST1_HADMMODE0FREQEST1_MODE0WT1_Pos 16UL
#define BTSS_FWONLY_HADMMODE0FREQEST1_HADMMODE0FREQEST1_MODE0WT1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMMODE0FREQEST2 */
#define BTSS_FWONLY_HADMMODE0FREQEST2_HADMMODE0FREQEST2_MODE0FREQEST2_Pos 0UL
#define BTSS_FWONLY_HADMMODE0FREQEST2_HADMMODE0FREQEST2_MODE0FREQEST2_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMMODE0FREQEST2_HADMMODE0FREQEST2_MODE0WT2_Pos 16UL
#define BTSS_FWONLY_HADMMODE0FREQEST2_HADMMODE0FREQEST2_MODE0WT2_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMMODE0FREQEST3 */
#define BTSS_FWONLY_HADMMODE0FREQEST3_HADMMODE0FREQEST3_MODE0FREQEST3_Pos 0UL
#define BTSS_FWONLY_HADMMODE0FREQEST3_HADMMODE0FREQEST3_MODE0FREQEST3_Msk 0xFFFFUL
#define BTSS_FWONLY_HADMMODE0FREQEST3_HADMMODE0FREQEST3_MODE0WT3_Pos 16UL
#define BTSS_FWONLY_HADMMODE0FREQEST3_HADMMODE0FREQEST3_MODE0WT3_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMPUCTRLTX_HADMPUCTRLTXBLE */
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTOBLE_Pos 0UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTDBLE_Pos 8UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTO_Pos 16UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTD_Pos 24UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPURX_Pos 30UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPURX_Msk 0x40000000UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTX_Pos 31UL
#define BTSS_FWONLY_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUCTRLTX_HADMPUCTRLTXBLE_HADMPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.HADMTONEPUCTRL_HADMTONEPUCTRLBLE */
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTOBLE_Pos 0UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTDBLE_Pos 8UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTO_Pos 16UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTD_Pos 24UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPURX_Pos 30UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPURX_Msk 0x40000000UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTX_Pos 31UL
#define BTSS_FWONLY_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUCTRL_HADMTONEPUCTRLBLE_HADMTONEPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.BTADCCAPCTRL */
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPTRIG_SEL_Pos 0UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPTRIG_SEL_Msk 0xFUL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPPTRSEL_Pos 4UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPPTRSEL_Msk 0xF0UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPPTRSEL_EN_Pos 14UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPPTRSEL_EN_Msk 0x4000UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPTRIG_EN_Pos 15UL
#define BTSS_FWONLY_BTADCCAPCTRL_BTADCCAPCTRL_ADCCAPTRIG_EN_Msk 0x8000UL
/* BTSS_FWONLY.BTBPETSCTRL */
#define BTSS_FWONLY_BTBPETSCTRL_BTBPETSCTRL_BTBPETS_EN_Pos 0UL
#define BTSS_FWONLY_BTBPETSCTRL_BTBPETSCTRL_BTBPETS_EN_Msk 0x1UL
#define BTSS_FWONLY_BTBPETSCTRL_BTBPETSCTRL_BTBPETS_RXSTART_Pos 1UL
#define BTSS_FWONLY_BTBPETSCTRL_BTBPETSCTRL_BTBPETS_RXSTART_Msk 0x2UL
/* BTSS_FWONLY.AGCTONESTATUS0 */
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_ADCRSSIZSYNCHADMTONE0_Pos 0UL
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_ADCRSSIZSYNCHADMTONE0_Msk 0xFFUL
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_GAINPTRZSYNCHADMTONE0_Pos 8UL
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_GAINPTRZSYNCHADMTONE0_Msk 0x1F00UL
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_LNARSSIHADMTONE0_Pos 16UL
#define BTSS_FWONLY_AGCTONESTATUS0_AGCTONESTATUS0_LNARSSIHADMTONE0_Msk 0xFF0000UL
/* BTSS_FWONLY.AGCTONESTATUS1 */
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_ADCRSSIZSYNCHADMTONE1_Pos 0UL
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_ADCRSSIZSYNCHADMTONE1_Msk 0xFFUL
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_GAINPTRZSYNCHADMTONE1_Pos 8UL
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_GAINPTRZSYNCHADMTONE1_Msk 0x1F00UL
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_LNARSSIHADMTONE1_Pos 16UL
#define BTSS_FWONLY_AGCTONESTATUS1_AGCTONESTATUS1_LNARSSIHADMTONE1_Msk 0xFF0000UL
/* BTSS_FWONLY.AGCTONESTATUS2 */
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_ADCRSSIZSYNCHADMTONE2_Pos 0UL
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_ADCRSSIZSYNCHADMTONE2_Msk 0xFFUL
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_GAINPTRZSYNCHADMTONE2_Pos 8UL
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_GAINPTRZSYNCHADMTONE2_Msk 0x1F00UL
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_LNARSSIHADMTONE2_Pos 16UL
#define BTSS_FWONLY_AGCTONESTATUS2_AGCTONESTATUS2_LNARSSIHADMTONE2_Msk 0xFF0000UL
/* BTSS_FWONLY.AGCTONESTATUS3 */
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_ADCRSSIZSYNCHADMTONE3_Pos 0UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_ADCRSSIZSYNCHADMTONE3_Msk 0xFFUL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_GAINPTRZSYNCHADMTONE3_Pos 8UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_GAINPTRZSYNCHADMTONE3_Msk 0x1F00UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_LNARSSIHADMTONE3_Pos 16UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_LNARSSIHADMTONE3_Msk 0xFF0000UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_AGCFREEZEOPTIONHADMTONE_Pos 31UL
#define BTSS_FWONLY_AGCTONESTATUS3_AGCTONESTATUS3_AGCFREEZEOPTIONHADMTONE_Msk 0x80000000UL
/* BTSS_FWONLY.SYNCAARDBK */
#define BTSS_FWONLY_SYNCAARDBK_SYNCAARDBK_Pos   0UL
#define BTSS_FWONLY_SYNCAARDBK_SYNCAARDBK_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.DCOFFCOMPI_Q */
#define BTSS_FWONLY_DCOFFCOMPI_Q_DCOFFCOMPI_Q_DCOFFCOMPQ0_Pos 0UL
#define BTSS_FWONLY_DCOFFCOMPI_Q_DCOFFCOMPI_Q_DCOFFCOMPQ0_Msk 0x7FFUL
#define BTSS_FWONLY_DCOFFCOMPI_Q_DCOFFCOMPI_Q_DCOFFCOMPI0_Pos 16UL
#define BTSS_FWONLY_DCOFFCOMPI_Q_DCOFFCOMPI_Q_DCOFFCOMPI0_Msk 0x7FF0000UL
/* BTSS_FWONLY.DCOFFCOMPI_Q1 */
#define BTSS_FWONLY_DCOFFCOMPI_Q1_DCOFFCOMPI_Q1_DCOFFCOMPQ1_Pos 0UL
#define BTSS_FWONLY_DCOFFCOMPI_Q1_DCOFFCOMPI_Q1_DCOFFCOMPQ1_Msk 0x7FFUL
#define BTSS_FWONLY_DCOFFCOMPI_Q1_DCOFFCOMPI_Q1_DCOFFCOMPI1_Pos 16UL
#define BTSS_FWONLY_DCOFFCOMPI_Q1_DCOFFCOMPI_Q1_DCOFFCOMPI1_Msk 0x7FF0000UL
/* BTSS_FWONLY.DCOFFCOMPI_Q2 */
#define BTSS_FWONLY_DCOFFCOMPI_Q2_DCOFFCOMPI_Q2_DCOFFCOMPQ2_Pos 0UL
#define BTSS_FWONLY_DCOFFCOMPI_Q2_DCOFFCOMPI_Q2_DCOFFCOMPQ2_Msk 0x7FFUL
#define BTSS_FWONLY_DCOFFCOMPI_Q2_DCOFFCOMPI_Q2_DCOFFCOMPI2_Pos 16UL
#define BTSS_FWONLY_DCOFFCOMPI_Q2_DCOFFCOMPI_Q2_DCOFFCOMPI2_Msk 0x7FF0000UL
/* BTSS_FWONLY.DCOFFCOMPI_Q3 */
#define BTSS_FWONLY_DCOFFCOMPI_Q3_DCOFFCOMPI_Q3_DCOFFCOMPQ3_Pos 0UL
#define BTSS_FWONLY_DCOFFCOMPI_Q3_DCOFFCOMPI_Q3_DCOFFCOMPQ3_Msk 0x7FFUL
#define BTSS_FWONLY_DCOFFCOMPI_Q3_DCOFFCOMPI_Q3_DCOFFCOMPI3_Pos 16UL
#define BTSS_FWONLY_DCOFFCOMPI_Q3_DCOFFCOMPI_Q3_DCOFFCOMPI3_Msk 0x7FF0000UL
/* BTSS_FWONLY.DCOFFCOMPI_Q4 */
#define BTSS_FWONLY_DCOFFCOMPI_Q4_DCOFFCOMPI_Q4_DCOFFCOMPQ4_Pos 0UL
#define BTSS_FWONLY_DCOFFCOMPI_Q4_DCOFFCOMPI_Q4_DCOFFCOMPQ4_Msk 0x7FFUL
#define BTSS_FWONLY_DCOFFCOMPI_Q4_DCOFFCOMPI_Q4_DCOFFCOMPI4_Pos 16UL
#define BTSS_FWONLY_DCOFFCOMPI_Q4_DCOFFCOMPI_Q4_DCOFFCOMPI4_Msk 0x7FF0000UL
/* BTSS_FWONLY.IQCOMP0 */
#define BTSS_FWONLY_IQCOMP0_IQCOMP0_THETA0_Pos  0UL
#define BTSS_FWONLY_IQCOMP0_IQCOMP0_THETA0_Msk  0x3FUL
#define BTSS_FWONLY_IQCOMP0_IQCOMP0_KAPPA0_Pos  6UL
#define BTSS_FWONLY_IQCOMP0_IQCOMP0_KAPPA0_Msk  0xFC0UL
/* BTSS_FWONLY.IQCOMP2_1 */
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_THETA1_Pos 0UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_THETA1_Msk 0x3FUL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_KAPPA1_Pos 6UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_KAPPA1_Msk 0xFC0UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_THETA2_Pos 16UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_THETA2_Msk 0x3F0000UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_KAPPA2_Pos 22UL
#define BTSS_FWONLY_IQCOMP2_1_IQCOMP2_1_KAPPA2_Msk 0xFC00000UL
/* BTSS_FWONLY.IQCOMP4_3 */
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_THETA3_Pos 0UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_THETA3_Msk 0x3FUL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_KAPPA3_Pos 6UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_KAPPA3_Msk 0xFC0UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_THETA4_Pos 16UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_THETA4_Msk 0x3F0000UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_KAPPA4_Pos 22UL
#define BTSS_FWONLY_IQCOMP4_3_IQCOMP4_3_KAPPA4_Msk 0xFC00000UL
/* BTSS_FWONLY.HADMRXANTOFFSETHADMEN */
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADM_EN_Pos 0UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADM_EN_Msk 0x1UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTONEENOVRVAL_Pos 1UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTONEENOVRVAL_Msk 0x2UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTONEENOVR_Pos 2UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTONEENOVR_Msk 0x4UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMNAPN1_Pos 3UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMNAPN1_Msk 0x18UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTPM_Pos 5UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMTPM_Msk 0xFFE0UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADM_RXANTSWITCHINGTIMEOFFSET_Pos 16UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADM_RXANTSWITCHINGTIMEOFFSET_Msk 0x3FFF0000UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMANTSWRX_Pos 30UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMANTSWRX_Msk 0x40000000UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMANTSWTX_Pos 31UL
#define BTSS_FWONLY_HADMRXANTOFFSETHADMEN_HADMRXANTOFFSETHADMEN_HADMANTSWTX_Msk 0x80000000UL
/* BTSS_FWONLY.HADMRXSAMPLEOFFSETDUR */
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADM_RXSAMPLEOFFSET_Pos 0UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADM_RXSAMPLEOFFSET_Msk 0x7FFUL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEDSRATE_Pos 11UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEDSRATE_Msk 0x3800UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEEN_Pos 14UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEEN_Msk 0x4000UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEMUXEN_Pos 15UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEMUXEN_Msk 0x8000UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADM_RXSAMPLEDUR_Pos 16UL
#define BTSS_FWONLY_HADMRXSAMPLEOFFSETDUR_HADMRXSAMPLEOFFSETDUR_HADM_RXSAMPLEDUR_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMRXSAMPLERTTENDUR */
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTEN_Pos 0UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTEN_Msk 0x1UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTSEL_Pos 1UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTSEL_Msk 0x2UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTOVR_Pos 2UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTOVR_Msk 0x4UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTOVRVAL_Pos 3UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRTTSTOVRVAL_Msk 0x8UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLEOFFSETRTT_Pos 4UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLEOFFSETRTT_Msk 0xFFF0UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLEDURRTT_Pos 16UL
#define BTSS_FWONLY_HADMRXSAMPLERTTENDUR_HADMRXSAMPLERTTENDUR_HADMRXSAMPLEDURRTT_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMRXSAMPLESYNCTDDSRATE */
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTDSRATE_Pos 0UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTDSRATE_Msk 0x7UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTEBSEL_Pos 3UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTEBSEL_Msk 0x18UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTOUTINDEX_Pos 5UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTOUTINDEX_Msk 0x20UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMPRERADSPERIOD_Pos 6UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMPRERADSPERIOD_Msk 0x1C0UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTMUXEN_Pos 9UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLERTTMUXEN_Msk 0x200UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLEMUXSEL_Pos 10UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLEMUXSEL_Msk 0x400UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTD_Pos 16UL
#define BTSS_FWONLY_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTDDSRATE_HADMRXSAMPLESYNCTD_Msk 0xFFFF0000UL
/* BTSS_FWONLY.HADMRXSAMPLECNTSTA */
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNT_Pos 0UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNT_Msk 0xFFFUL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLERTTSLCTLSAMPCNT_Pos 12UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLERTTSLCTLSAMPCNT_Msk 0xF000UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLERTTSTOPSTATUS_Pos 16UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA_HADMRXSAMPLECNTSTA_HADMRXSAMPLERTTSTOPSTATUS_Msk 0x30000UL
/* BTSS_FWONLY.HADMRXSAMPLECNTSTA1 */
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNT1_Pos 0UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNT1_Msk 0xFFFUL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLERTTSLCTLSAMPCNT1_Pos 12UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLERTTSLCTLSAMPCNT1_Msk 0xF000UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLERTTSTOPSTATUS1_Pos 16UL
#define BTSS_FWONLY_HADMRXSAMPLECNTSTA1_HADMRXSAMPLECNTSTA1_HADMRXSAMPLERTTSTOPSTATUS1_Msk 0x30000UL
/* BTSS_FWONLY.HADMCALPUOVR */
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXPUOVR_Pos 0UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXPUOVR_Msk 0x1UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXPUOVRVAL_Pos 1UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXPUOVRVAL_Msk 0x2UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DSADCPUOVR_Pos 2UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DSADCPUOVR_Msk 0x4UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DSADCPUOVRVAL_Pos 3UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DSADCPUOVRVAL_Msk 0x8UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_AGCENABLEOVR_Pos 4UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_AGCENABLEOVR_Msk 0x10UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_AGCENABLEOVRVAL_Pos 5UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_AGCENABLEOVRVAL_Msk 0x20UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DEM_CLK48_REQOVR_Pos 6UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DEM_CLK48_REQOVR_Msk 0x40UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DEM_CLK48_REQOVRVAL_Pos 7UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_DEM_CLK48_REQOVRVAL_Msk 0x80UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RA_CLK48_REQOVR_Pos 8UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RA_CLK48_REQOVR_Msk 0x100UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RA_CLK48_REQOVRVAL_Pos 9UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RA_CLK48_REQOVRVAL_Msk 0x200UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXEQENZOVR_Pos 10UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXEQENZOVR_Msk 0x400UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXEQENZOVRVAL_Pos 11UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RXEQENZOVRVAL_Msk 0x800UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RX_ST_HEADOVR_Pos 12UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RX_ST_HEADOVR_Msk 0x1000UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RX_ST_HEADOVRVAL_Pos 13UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_RX_ST_HEADOVRVAL_Msk 0x2000UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_CAL_ENABLEOVR_Pos 14UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_CAL_ENABLEOVR_Msk 0x4000UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_CAL_ENABLEOVRVAL_Pos 15UL
#define BTSS_FWONLY_HADMCALPUOVR_HADMCALPUOVR_HADMCAL_CAL_ENABLEOVRVAL_Msk 0x8000UL
/* BTSS_FWONLY.DSADCPURXPUCTRLCAL */
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTOCAL_Pos 0UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTOCAL_Msk 0xFFUL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTDCAL_Pos 8UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTDCAL_Msk 0x3F00UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPURXCAL_Pos 14UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPURXCAL_Msk 0x4000UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTXCAL_Pos 15UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_RXPUTXCAL_Msk 0x8000UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTOCAL_Pos 16UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTOCAL_Msk 0xFF0000UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTDCAL_Pos 24UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTDCAL_Msk 0x3F000000UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPURXCAL_Pos 30UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPURXCAL_Msk 0x40000000UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTXCAL_Pos 31UL
#define BTSS_FWONLY_DSADCPURXPUCTRLCAL_DSADCPURXPUCTRLCAL_DSADCPUTXCAL_Msk 0x80000000UL
/* BTSS_FWONLY.DEMCKPUAGCPUCTRLCAL */
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTOCAL_Pos 0UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTOCAL_Msk 0xFFUL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTDCAL_Pos 8UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTDCAL_Msk 0x3F00UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPURXCAL_Pos 14UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPURXCAL_Msk 0x4000UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTXCAL_Pos 15UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_AGCPUTXCAL_Msk 0x8000UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTOCAL_Pos 16UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTOCAL_Msk 0xFF0000UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTDCAL_Pos 24UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTDCAL_Msk 0x3F000000UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPURXCAL_Pos 30UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPURXCAL_Msk 0x40000000UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTXCAL_Pos 31UL
#define BTSS_FWONLY_DEMCKPUAGCPUCTRLCAL_DEMCKPUAGCPUCTRLCAL_DEMCKPUTXCAL_Msk 0x80000000UL
/* BTSS_FWONLY.TXIDACPUCTRL_TXIDACPUCTRLBLE */
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTOBLE_Pos 0UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTDBLE_Pos 8UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTO_Pos 16UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTD_Pos 24UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPURX_Pos 30UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPURX_Msk 0x40000000UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTX_Pos 31UL
#define BTSS_FWONLY_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUCTRL_TXIDACPUCTRLBLE_TXIDACPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.TXLOPUCTRL_TXLOPUCTRLBLE */
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTOBLE_Pos 0UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTDBLE_Pos 8UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTO_Pos 16UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTD_Pos 24UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPURX_Pos 30UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPURX_Msk 0x40000000UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTX_Pos 31UL
#define BTSS_FWONLY_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUCTRL_TXLOPUCTRLBLE_TXLOPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.AGCCTRL3 */
#define BTSS_FWONLY_AGCCTRL3_AGCCTRL3_AGCCTRL_SPARE_Pos 0UL
#define BTSS_FWONLY_AGCCTRL3_AGCCTRL3_AGCCTRL_SPARE_Msk 0xFFFFUL
#define BTSS_FWONLY_AGCCTRL3_AGCCTRL3_AGCCTRL_SPARE_BLE_Pos 16UL
#define BTSS_FWONLY_AGCCTRL3_AGCCTRL3_AGCCTRL_SPARE_BLE_Msk 0xFFFF0000UL
/* BTSS_FWONLY.CLIPPINGDET */
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPTHRESH_Pos 0UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPTHRESH_Msk 0xFUL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPLATENCY_Pos 4UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPLATENCY_Msk 0xF0UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_MINLIMITU_A_Pos 8UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_MINLIMITU_A_Msk 0x7F00UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPDETEN_Pos 15UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPDETEN_Msk 0x8000UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPTHRESH_BLE_Pos 16UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPTHRESH_BLE_Msk 0xF0000UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPLATENCY_BLE_Pos 20UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_CLIPLATENCY_BLE_Msk 0xF00000UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_MINLIMITU_A_BLE_Pos 24UL
#define BTSS_FWONLY_CLIPPINGDET_CLIPPINGDET_MINLIMITU_A_BLE_Msk 0x7F000000UL
/* BTSS_FWONLY.ANALOGGAINLMT */
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITU_A_Pos 0UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITU_A_Msk 0x7FUL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITL_A_Pos 8UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITL_A_Msk 0x7F00UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITU_A_BLE_Pos 16UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITU_A_BLE_Msk 0x7F0000UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITL_A_BLE_Pos 24UL
#define BTSS_FWONLY_ANALOGGAINLMT_ANALOGGAINLMT_LIMITL_A_BLE_Msk 0x7F000000UL
/* BTSS_FWONLY.DCOFFESTCTRL1_0 */
#define BTSS_FWONLY_DCOFFESTCTRL1_0_DCOFFESTCTRL1_0_SMALLDELTA_0_Pos 0UL
#define BTSS_FWONLY_DCOFFESTCTRL1_0_DCOFFESTCTRL1_0_SMALLDELTA_0_Msk 0xFFFFUL
#define BTSS_FWONLY_DCOFFESTCTRL1_0_DCOFFESTCTRL1_0_SMALLDELTA_1_Pos 16UL
#define BTSS_FWONLY_DCOFFESTCTRL1_0_DCOFFESTCTRL1_0_SMALLDELTA_1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.DCOFFESTCTRL3_2 */
#define BTSS_FWONLY_DCOFFESTCTRL3_2_DCOFFESTCTRL3_2_LARGEDELTA_0_Pos 0UL
#define BTSS_FWONLY_DCOFFESTCTRL3_2_DCOFFESTCTRL3_2_LARGEDELTA_0_Msk 0xFFFFUL
#define BTSS_FWONLY_DCOFFESTCTRL3_2_DCOFFESTCTRL3_2_LARGEDELTA_1_Pos 16UL
#define BTSS_FWONLY_DCOFFESTCTRL3_2_DCOFFESTCTRL3_2_LARGEDELTA_1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.DCOFFESTCTRL4 */
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_LNATHRESH_Pos 0UL
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_LNATHRESH_Msk 0xFFUL
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_ACQSCALE_Pos 8UL
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_ACQSCALE_Msk 0xF00UL
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_TRKSCALE_Pos 12UL
#define BTSS_FWONLY_DCOFFESTCTRL4_DCOFFESTCTRL4_TRKSCALE_Msk 0xF000UL
/* BTSS_FWONLY.DCOFFESTCTRL5_HPFEQSWITCH */
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DELAYEQSWITCH_Pos 0UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DELAYEQSWITCH_Msk 0x3FUL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DELAYHPFSWITCH_Pos 8UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DELAYHPFSWITCH_Msk 0x3F00UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_QUICKADJEN_Pos 16UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_QUICKADJEN_Msk 0x10000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_ACQTHRESHSEL_Pos 17UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_ACQTHRESHSEL_Msk 0x20000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_LATCHDCSIG_Pos 18UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_LATCHDCSIG_Msk 0x40000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DCSIGSEL_Pos 19UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DCSIGSEL_Msk 0x80000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_GFSKTRKRATE_Pos 20UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_GFSKTRKRATE_Msk 0x300000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_GFSKTRKEN_Pos 22UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_GFSKTRKEN_Msk 0x400000UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFCAP_Pos 23UL
#define BTSS_FWONLY_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFESTCTRL5_HPFEQSWITCH_DCOFFCAP_Msk 0xFF800000UL
/* BTSS_FWONLY.RSSIDCSTATUS_RSSIMINMAXRO */
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_LNARSSIMAX_Pos 0UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_LNARSSIMAX_Msk 0xFFUL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_LNARSSIMIN_Pos 8UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_LNARSSIMIN_Msk 0xFF00UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_RSSIOUT_Pos 16UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_RSSIOUT_Msk 0x7F0000UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_DCOFFSYNC_Pos 23UL
#define BTSS_FWONLY_RSSIDCSTATUS_RSSIMINMAXRO_RSSIDCSTATUS_RSSIMINMAXRO_DCOFFSYNC_Msk 0xFF800000UL
/* BTSS_FWONLY.SQUELCHCTRL_ADJFCCTRL */
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCOFFTHRESH_Pos 0UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCOFFTHRESH_Msk 0xFFUL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCCNTSEL_Pos 8UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCCNTSEL_Msk 0x300UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_ADJFCEN_Pos 10UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_ADJFCEN_Msk 0x400UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCDIRSEL_Pos 11UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_DCDIRSEL_Msk 0x800UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_PSYNCPEAKOFFSET_Pos 12UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_PSYNCPEAKOFFSET_Msk 0xF000UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_RSSISQTHRESH_Pos 16UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_RSSISQTHRESH_Msk 0x7F0000UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_SQUELCHEN_Pos 23UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_SQUELCHEN_Msk 0x800000UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_GPSYNCPEAKOFFSET_Pos 24UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_GPSYNCPEAKOFFSET_Msk 0xF000000UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_GSYNCPEAKOFFSET_Pos 28UL
#define BTSS_FWONLY_SQUELCHCTRL_ADJFCCTRL_SQUELCHCTRL_ADJFCCTRL_GSYNCPEAKOFFSET_Msk 0xF0000000UL
/* BTSS_FWONLY.LOOPCOEFFCTRL1_0 */
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPCOEFF0_Pos 0UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPCOEFF0_Msk 0x1FFFUL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_RXIQCONJ_Pos 13UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_RXIQCONJ_Msk 0x2000UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPCOEFF1_Pos 16UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPCOEFF1_Msk 0x1FFF0000UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPMULT_Pos 29UL
#define BTSS_FWONLY_LOOPCOEFFCTRL1_0_LOOPCOEFFCTRL1_0_PSKLOOPMULT_Msk 0xE0000000UL
/* BTSS_FWONLY.LOOPCOEFFCTRL3_2 */
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPCOEFF0_Pos 0UL
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPCOEFF0_Msk 0x1FFFUL
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPCOEFF1_Pos 16UL
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPCOEFF1_Msk 0x1FFF0000UL
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPMULT_Pos 29UL
#define BTSS_FWONLY_LOOPCOEFFCTRL3_2_LOOPCOEFFCTRL3_2_TEDLOOPMULT_Msk 0xE0000000UL
/* BTSS_FWONLY.SYNCCTRL */
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCTHRESH_Pos 0UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCTHRESH_Msk 0x7FUL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_RXDDFSBYPASS_Pos 7UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_RXDDFSBYPASS_Msk 0x80UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_CODELEN_Pos 8UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_CODELEN_Msk 0x7F00UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_RXIQSWAP_Pos 15UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_RXIQSWAP_Msk 0x8000UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH0_OUT_RBK_Pos 16UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH0_OUT_RBK_Msk 0x7F0000UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH0_P_RBK_Pos 23UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH0_P_RBK_Msk 0x800000UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH1_OUT_RBK_Pos 24UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH1_OUT_RBK_Msk 0x7F000000UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH1_P_RBK_Pos 31UL
#define BTSS_FWONLY_SYNCCTRL_SYNCCTRL_SYNCH1_P_RBK_Msk 0x80000000UL
/* BTSS_FWONLY.IFFREQ */
#define BTSS_FWONLY_IFFREQ_IFFREQ_IFFREQ_Pos    0UL
#define BTSS_FWONLY_IFFREQ_IFFREQ_IFFREQ_Msk    0x3FFUL
#define BTSS_FWONLY_IFFREQ_IFFREQ_FREQDEV_Pos   10UL
#define BTSS_FWONLY_IFFREQ_IFFREQ_FREQDEV_Msk   0x3C00UL
#define BTSS_FWONLY_IFFREQ_IFFREQ_WIBDEV_Pos    14UL
#define BTSS_FWONLY_IFFREQ_IFFREQ_WIBDEV_Msk    0x4000UL
/* BTSS_FWONLY.AGCOVR */
#define BTSS_FWONLY_AGCOVR_AGCOVR_AGCOVRVAL_Pos 0UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_AGCOVRVAL_Msk 0x1FUL
#define BTSS_FWONLY_AGCOVR_AGCOVR_AGCOVR_Pos    6UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_AGCOVR_Msk    0x40UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_REG_VAL_Pos 16UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_REG_VAL_Msk 0xFF0000UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_FORCE_SEL_Pos 30UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_FORCE_SEL_Msk 0x40000000UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_FORCE_EN_Pos 31UL
#define BTSS_FWONLY_AGCOVR_AGCOVR_FPGA_DSM_FORCE_EN_Msk 0x80000000UL
/* BTSS_FWONLY.AGCCTRL0_AGCCTRL0BLE */
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYDECRBLE_Pos 0UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYDECRBLE_Msk 0xFUL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYINCRBLE_Pos 4UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYINCRBLE_Msk 0xF0UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_ALPHABLE_Pos 8UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_ALPHABLE_Msk 0x700UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_DIFFRSSITHENBLE_Pos 11UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_DIFFRSSITHENBLE_Msk 0x800UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYDECR_Pos 16UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYDECR_Msk 0xF0000UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYINCR_Pos 20UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_AGCLATENCYINCR_Msk 0xF00000UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_ALPHA_Pos 24UL
#define BTSS_FWONLY_AGCCTRL0_AGCCTRL0BLE_AGCCTRL0_AGCCTRL0BLE_ALPHA_Msk 0x7000000UL
/* BTSS_FWONLY.AGCCTRL1_AGCCTRL1BLE */
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_TARGETADCRSSIGBLE_Pos 0UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_TARGETADCRSSIGBLE_Msk 0x7FUL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_CLIPDETENBLE_Pos 7UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_CLIPDETENBLE_Msk 0x80UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_SATDETENBLE_Pos 8UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_SATDETENBLE_Msk 0x100UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_SPURCANCELSELBLE_Pos 9UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_SPURCANCELSELBLE_Msk 0x600UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_WRSSIENBLE_Pos 11UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_WRSSIENBLE_Msk 0x800UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_BLEGAINTABLEENABLE_Pos 12UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_BLEGAINTABLEENABLE_Msk 0x1000UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_TARGETADCRSSIG_Pos 16UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_TARGETADCRSSIG_Msk 0x7F0000UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_AGCFREERUN_Pos 23UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_AGCFREERUN_Msk 0x800000UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_AGCHYSTERESIS_Pos 24UL
#define BTSS_FWONLY_AGCCTRL1_AGCCTRL1BLE_AGCCTRL1_AGCCTRL1BLE_AGCHYSTERESIS_Msk 0x7F000000UL
/* BTSS_FWONLY.AGCSTATUS_AGCSTATUS2RO */
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_ADCRSSIZSYNC_Pos 0UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_ADCRSSIZSYNC_Msk 0xFFUL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_GAINPTRZSYNC_Pos 8UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_GAINPTRZSYNC_Msk 0x1F00UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_LNARSSI_Pos 16UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_LNARSSI_Msk 0xFF0000UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_GAINPTR_Pos 24UL
#define BTSS_FWONLY_AGCSTATUS_AGCSTATUS2RO_AGCSTATUS_AGCSTATUS2RO_GAINPTR_Msk 0x1F000000UL
/* BTSS_FWONLY.TSSICTRL */
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIPADEL_Pos 0UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIPADEL_Msk 0xFUL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSITXDEL_Pos 4UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSITXDEL_Msk 0xF0UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSI_DONE_PD_Pos 12UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSI_DONE_PD_Msk 0x1000UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIRAMPSEL_Pos 13UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIRAMPSEL_Msk 0x2000UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIONESHOT_Pos 14UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIONESHOT_Msk 0x4000UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIEN_Pos 15UL
#define BTSS_FWONLY_TSSICTRL_TSSICTRL_TSSIEN_Msk 0x8000UL
/* BTSS_FWONLY.TSSISTATUSRO */
#define BTSS_FWONLY_TSSISTATUSRO_TSSISTATUSRO_Pos 0UL
#define BTSS_FWONLY_TSSISTATUSRO_TSSISTATUSRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TESTCTRL_TESTCTRL2 */
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_PKTBODYLEN_Pos 0UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_PKTBODYLEN_Msk 0xFFFUL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_SYNCWORDSEL_Pos 12UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_SYNCWORDSEL_Msk 0x1000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTEN_Pos 16UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTEN_Msk 0x10000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPRBS15_Pos 17UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPRBS15_Msk 0x20000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTDCEN_Pos 18UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTDCEN_Msk 0x1C0000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPATTERN_Pos 21UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPATTERN_Msk 0xE00000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTLFSREN_Pos 24UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTLFSREN_Msk 0x1000000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPKTEN_Pos 25UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTPKTEN_Msk 0x2000000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTMODE_Pos 26UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_TESTMODE_Msk 0xC000000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_RXRATEOVR_Pos 28UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_RXRATEOVR_Msk 0x70000000UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_RF_CLK_INV_Pos 31UL
#define BTSS_FWONLY_TESTCTRL_TESTCTRL2_TESTCTRL_TESTCTRL2_RF_CLK_INV_Msk 0x80000000UL
/* BTSS_FWONLY.PAVCTRLCTRL_AGCPUCTRLBLE */
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_AGCPUTOBLE_Pos 0UL
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_AGCPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_AGCPUTDBLE_Pos 8UL
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_AGCPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_PA_VCTRL_CTRL_Pos 16UL
#define BTSS_FWONLY_PAVCTRLCTRL_AGCPUCTRLBLE_PAVCTRLCTRL_AGCPUCTRLBLE_PA_VCTRL_CTRL_Msk 0xFFFF0000UL
/* BTSS_FWONLY.TXPUCTRL_TXPUCTRLBLE */
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTOBLE_Pos 0UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTDBLE_Pos 8UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTO_Pos 16UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTD_Pos 24UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPURX_Pos 30UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPURX_Msk 0x40000000UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTX_Pos 31UL
#define BTSS_FWONLY_TXPUCTRL_TXPUCTRLBLE_TXPUCTRL_TXPUCTRLBLE_TXPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.RXPUCTRL_RXPUCTRLBLE */
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTOBLE_Pos 0UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTDBLE_Pos 8UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTO_Pos 16UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTD_Pos 24UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPURX_Pos 30UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPURX_Msk 0x40000000UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTX_Pos 31UL
#define BTSS_FWONLY_RXPUCTRL_RXPUCTRLBLE_RXPUCTRL_RXPUCTRLBLE_RXPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.SYNTHPUCTRL_SYNTHPUCTRLBLE */
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTOBLE_Pos 0UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTDBLE_Pos 8UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTO_Pos 16UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTD_Pos 24UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPURX_Pos 30UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPURX_Msk 0x40000000UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTX_Pos 31UL
#define BTSS_FWONLY_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUCTRL_SYNTHPUCTRLBLE_SYNTHPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.PAPUCTRL_PAPUCTRLBLE */
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTOBLE_Pos 0UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTDBLE_Pos 8UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTO_Pos 16UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTD_Pos 24UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPURX_Pos 30UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPURX_Msk 0x40000000UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTX_Pos 31UL
#define BTSS_FWONLY_PAPUCTRL_PAPUCTRLBLE_PAPUCTRL_PAPUCTRLBLE_PAPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.PARAMPCTRL_PARAMPCTRLBLE */
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTOBLE_Pos 0UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTDBLE_Pos 8UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTO_Pos 16UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTO_Msk 0xFF0000UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTD_Pos 24UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTD_Msk 0x3F000000UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPRX_Pos 30UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPRX_Msk 0x40000000UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTX_Pos 31UL
#define BTSS_FWONLY_PARAMPCTRL_PARAMPCTRLBLE_PARAMPCTRL_PARAMPCTRLBLE_PARAMPTX_Msk 0x80000000UL
/* BTSS_FWONLY.VCOLOPUCTRL_VCOLOPUCTRLBLE */
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTOBLE_Pos 0UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTDBLE_Pos 8UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTO_Pos 16UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTD_Pos 24UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPURX_Pos 30UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPURX_Msk 0x40000000UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTX_Pos 31UL
#define BTSS_FWONLY_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUCTRL_VCOLOPUCTRLBLE_VCOLOPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.DSADCPUCTRL_DSADCPUCTRLBLE */
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTOBLE_Pos 0UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTDBLE_Pos 8UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTO_Pos 16UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTD_Pos 24UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPURX_Pos 30UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPURX_Msk 0x40000000UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTX_Pos 31UL
#define BTSS_FWONLY_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUCTRL_DSADCPUCTRLBLE_DSADCPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.TRPUCTRL_TRPUCTRLBLE */
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTOBLE_Pos 0UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTDBLE_Pos 8UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTO_Pos 16UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTD_Pos 24UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPURX_Pos 30UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPURX_Msk 0x40000000UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTX_Pos 31UL
#define BTSS_FWONLY_TRPUCTRL_TRPUCTRLBLE_TRPUCTRL_TRPUCTRLBLE_TRPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.TSSIPUCTRL_TSSIPUCTRLBLE */
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTOBLE_Pos 0UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTDBLE_Pos 8UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTO_Pos 16UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTD_Pos 24UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPURX_Pos 30UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPURX_Msk 0x40000000UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTX_Pos 31UL
#define BTSS_FWONLY_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUCTRL_TSSIPUCTRLBLE_TSSIPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.VCOBGPUCTRL_VCOBGPUCTRLBLE */
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTOBLE_Pos 0UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTDBLE_Pos 8UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTO_Pos 16UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTO_Msk 0xFF0000UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTD_Pos 24UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTD_Msk 0x3F000000UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPURX_Pos 30UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPURX_Msk 0x40000000UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTX_Pos 31UL
#define BTSS_FWONLY_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUCTRL_VCOBGPUCTRLBLE_VCOBGPUTX_Msk 0x80000000UL
/* BTSS_FWONLY.CLKCTRL */
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEON_Pos 0UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEON_Msk 0x1UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEONRSSICLK_Pos 1UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEONRSSICLK_Msk 0x2UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEONRXCLK_KVCOCAL_Pos 2UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCEONRXCLK_KVCOCAL_Msk 0x4UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_DEMCKPUTD_Pos 8UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_DEMCKPUTD_Msk 0x3F00UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_DEMOD_DATAPATH_GATE_Pos 25UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_DEMOD_DATAPATH_GATE_Msk 0x2000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_HADM_CLKGATE_Pos 26UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_HADM_CLKGATE_Msk 0x4000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_COEXANDWRSSI_CLKGATE_Pos 27UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_COEXANDWRSSI_CLKGATE_Msk 0x8000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_PWRRAMP_CLKGATE_Pos 28UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_PWRRAMP_CLKGATE_Msk 0x10000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_RFCTRL_DATAGATE_Pos 29UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_RFCTRL_DATAGATE_Msk 0x20000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_RFCTRL_CLKGATE_Pos 30UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_RFCTRL_CLKGATE_Msk 0x40000000UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_KVCAL_OPT_Pos 31UL
#define BTSS_FWONLY_CLKCTRL_CLKCTRL_FORCE_KVCAL_OPT_Msk 0x80000000UL
/* BTSS_FWONLY.MODCTRL1_0 */
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_FSKAMP_Pos 0UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_FSKAMP_Msk 0x3FUL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_SCRAMB_Pos 6UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_SCRAMB_Msk 0x40UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_INVFSKSYM_Pos 7UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_INVFSKSYM_Msk 0x80UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_IQMUXEN_Pos 8UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_IQMUXEN_Msk 0x100UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXIQSWAP_Pos 9UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXIQSWAP_Msk 0x200UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_FSK2PSKDELAY_Pos 10UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_FSK2PSKDELAY_Msk 0x1C00UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_BITSEL_Pos 16UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_BITSEL_Msk 0x70000UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXFILTROMSELOVR_Pos 20UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXFILTROMSELOVR_Msk 0x100000UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXFILTROMSELOVRVAL_Pos 21UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_TXFILTROMSELOVRVAL_Msk 0x200000UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_DITHEREN_Pos 31UL
#define BTSS_FWONLY_MODCTRL1_0_MODCTRL1_0_DITHEREN_Msk 0x80000000UL
/* BTSS_FWONLY.DEMODCTRL_BTMODEMSPARE0 */
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SELECTSYNCOVR_Pos 0UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SELECTSYNCOVR_Msk 0x1UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PSKRSSICAPTURE_Pos 2UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PSKRSSICAPTURE_Msk 0x4UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RX_MDR_LT_OVR_Pos 4UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RX_MDR_LT_OVR_Msk 0x10UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RX_MDR_LT_OVRVAL_Pos 5UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RX_MDR_LT_OVRVAL_Msk 0x20UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SYNCWINDOWOVR_Pos 6UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SYNCWINDOWOVR_Msk 0x40UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_DEMOD_MODE_Pos 16UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_DEMOD_MODE_Msk 0x30000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_FSKDOVR_Pos 18UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_FSKDOVR_Msk 0x40000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SLCTLOVR_Pos 19UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_SLCTLOVR_Msk 0x80000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_INV_BIT_OUT_Pos 20UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_INV_BIT_OUT_Msk 0x100000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PHASEWD_Pos 21UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PHASEWD_Msk 0xE00000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PSKSYNCWORDCONJ_Pos 28UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_PSKSYNCWORDCONJ_Msk 0x10000000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RXEQEN_Pos 29UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RXEQEN_Msk 0x20000000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_TEDEN_Pos 30UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_TEDEN_Msk 0x40000000UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RXEQENFORGFSK_Pos 31UL
#define BTSS_FWONLY_DEMODCTRL_BTMODEMSPARE0_DEMODCTRL_BTMODEMSPARE0_RXEQENFORGFSK_Msk 0x80000000UL
/* BTSS_FWONLY.MODREGTD_FSKAMPSEL */
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMPQPSK_Pos 0UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMPQPSK_Msk 0x3FUL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMP_SEL_Pos 6UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMP_SEL_Msk 0x40UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMP_SPARE_Pos 8UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_FSKAMP_SPARE_Msk 0xFF00UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_MODREGTD_BT_Pos 16UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_MODREGTD_BT_Msk 0x3F0000UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_MODREGTD_BLE_Pos 22UL
#define BTSS_FWONLY_MODREGTD_FSKAMPSEL_MODREGTD_FSKAMPSEL_MODREGTD_BLE_Msk 0xFC00000UL
/* BTSS_FWONLY.LE2CTRL0_SYNCTHRESHTWOLE2 */
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_SYNCTHRESHTWOLE2_Pos 0UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_SYNCTHRESHTWOLE2_Msk 0x7FUL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CODEMATCHSTATUSTWO_Pos 7UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CODEMATCHSTATUSTWO_Msk 0x80UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CODELENTWOLE2_Pos 8UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CODELENTWOLE2_Msk 0x7F00UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_LE2_MODEOVR_Pos 16UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_LE2_MODEOVR_Msk 0x10000UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_LE2DEV_Pos 17UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_LE2DEV_Msk 0x60000UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_WIBDEVLE2_Pos 19UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_WIBDEVLE2_Msk 0x80000UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_FREQDEVLE2_Pos 20UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_FREQDEVLE2_Msk 0xF00000UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_SETINITGAINLE2_Pos 24UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_SETINITGAINLE2_Msk 0x1000000UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CSDFMODELE2_Pos 25UL
#define BTSS_FWONLY_LE2CTRL0_SYNCTHRESHTWOLE2_LE2CTRL0_SYNCTHRESHTWOLE2_CSDFMODELE2_Msk 0x1E000000UL
/* BTSS_FWONLY.RXBLOCKSELLE2_SYNCCTRLLE2 */
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_SYNCTHRESHLE2_Pos 0UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_SYNCTHRESHLE2_Msk 0x7FUL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_CODELENLE2_Pos 8UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_CODELENLE2_Msk 0x7F00UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_USESYNCTWOLE2_Pos 15UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_USESYNCTWOLE2_Msk 0x8000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_ADCCLKSEL_LE2_Pos 16UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_ADCCLKSEL_LE2_Msk 0x10000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_RXIFSEL_LE2_Pos 17UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_RXIFSEL_LE2_Msk 0x60000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_TXRFSEL_LE2_Pos 19UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_TXRFSEL_LE2_Msk 0x180000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPCSDFSEL_LE2_Pos 22UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPCSDFSEL_LE2_Msk 0x400000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPRXRASEL_LE2_Pos 24UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPRXRASEL_LE2_Msk 0x1000000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPC2PSEL_LE2_Pos 26UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_LPC2PSEL_LE2_Msk 0x4000000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_DIRMODBIQUADSEL_LE2_Pos 28UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_DIRMODBIQUADSEL_LE2_Msk 0x10000000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_BTAGCENLINTAB_LE2_Pos 29UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_BTAGCENLINTAB_LE2_Msk 0x20000000UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_BTAGCLUTRAMSEL_LE2_Pos 30UL
#define BTSS_FWONLY_RXBLOCKSELLE2_SYNCCTRLLE2_RXBLOCKSELLE2_SYNCCTRLLE2_BTAGCLUTRAMSEL_LE2_Msk 0xC0000000UL
/* BTSS_FWONLY.AGCCTRL1_0LE2 */
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_AGCLATENCYDECRLE2_Pos 0UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_AGCLATENCYDECRLE2_Msk 0xFUL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_AGCLATENCYINCRLE2_Pos 4UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_AGCLATENCYINCRLE2_Msk 0xF0UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_ALPHALE2_Pos 8UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_ALPHALE2_Msk 0x700UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_DIFFRSSITHENLE2_Pos 11UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_DIFFRSSITHENLE2_Msk 0x800UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_TARGETADCRSSIGLE2_Pos 16UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_TARGETADCRSSIGLE2_Msk 0x7F0000UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_CLIPDETENLE2_Pos 23UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_CLIPDETENLE2_Msk 0x800000UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_SATDETENLE2_Pos 24UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_SATDETENLE2_Msk 0x1000000UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_SPURCANCELSELLE2_Pos 25UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_SPURCANCELSELLE2_Msk 0x2000000UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_WRSSIENLE2_Pos 27UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_WRSSIENLE2_Msk 0x8000000UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_BLEGAINTABLEENABLELE2_Pos 28UL
#define BTSS_FWONLY_AGCCTRL1_0LE2_AGCCTRL1_0LE2_BLEGAINTABLEENABLELE2_Msk 0x10000000UL
/* BTSS_FWONLY.FASTAGCCTRL1_0 */
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLE_Pos 0UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLE_Msk 0x1UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLEBLE_Pos 1UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLEBLE_Msk 0x2UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLELE2_Pos 2UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCENABLELE2_Msk 0x4UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCMODE_Pos 3UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCMODE_Msk 0x8UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP0_Pos 4UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP0_Msk 0x3F0UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP1_Pos 10UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP1_Msk 0xFC00UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP2_Pos 16UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP2_Msk 0x3F0000UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP3_Pos 22UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCSTEP3_Msk 0xFC00000UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCMEASTIME_Pos 28UL
#define BTSS_FWONLY_FASTAGCCTRL1_0_FASTAGCCTRL1_0_FASTAGCMEASTIME_Msk 0xF0000000UL
/* BTSS_FWONLY.FASTAGCCTRL3_2 */
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP4_Pos 0UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP4_Msk 0x3FUL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCLEVMIN_Pos 6UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCLEVMIN_Msk 0x3C0UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNB_Pos 10UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNB_Msk 0x1C00UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNBBLE_Pos 13UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNBBLE_Msk 0xE000UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNBLE2_Pos 16UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEPNBLE2_Msk 0x70000UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP5_Pos 19UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP5_Msk 0x1F80000UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP6_Pos 25UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCSTEP6_Msk 0x7E000000UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCFILTSEL_Pos 31UL
#define BTSS_FWONLY_FASTAGCCTRL3_2_FASTAGCCTRL3_2_FASTAGCFILTSEL_Msk 0x80000000UL
/* BTSS_FWONLY.ANALOGGAINLMTTBL2_1 */
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITU_TBL1_A_Pos 0UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITU_TBL1_A_Msk 0x7FUL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITL_TBL1_A_Pos 8UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITL_TBL1_A_Msk 0x7F00UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITU_TBL2_A_Pos 16UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITU_TBL2_A_Msk 0x7F0000UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITL_TBL2_A_Pos 24UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL2_1_ANALOGGAINLMTTBL2_1_LIMITL_TBL2_A_Msk 0x7F000000UL
/* BTSS_FWONLY.ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK */
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_WEAKSYMBTHRESGFSK_9_0_Pos 0UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_WEAKSYMBTHRESGFSK_9_0_Msk 0x3FFUL
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_LIMITU_TBL3_A_Pos 16UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_LIMITU_TBL3_A_Msk 0x7F0000UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_LIMITL_TBL3_A_Pos 24UL
#define BTSS_FWONLY_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_ANALOGGAINLMTTBL3_WEAKSYMBTHRESGFSK_LIMITL_TBL3_A_Msk 0x7F000000UL
/* BTSS_FWONLY.ANALOGSATDETCTRL_SATDETTIMER */
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDET1TIMER_Pos 0UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDET1TIMER_Msk 0x7UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDET2TIMER_Pos 4UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDET2TIMER_Msk 0x70UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDETSETTLETIMER_Pos 12UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SATDETSETTLETIMER_Msk 0x7000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SETINITGAIN_Pos 15UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_SETINITGAIN_Msk 0x8000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_LNA_SAT_DET_EN_Pos 16UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_LNA_SAT_DET_EN_Msk 0x10000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_BPF1_SAT_DET_EN_Pos 17UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_BPF1_SAT_DET_EN_Msk 0x20000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_BPF2_SAT_DET_EN_Pos 18UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_BPF2_SAT_DET_EN_Msk 0x40000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_USEANADETFORSATDET_Pos 19UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_USEANADETFORSATDET_Msk 0x80000UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_USEANADETFORCLIPDET_Pos 20UL
#define BTSS_FWONLY_ANALOGSATDETCTRL_SATDETTIMER_ANALOGSATDETCTRL_SATDETTIMER_USEANADETFORCLIPDET_Msk 0x100000UL
/* BTSS_FWONLY.LEMLSE2_1 */
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_INTDEL_Pos 1UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_INTDEL_Msk 0xEUL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_INITPLLFRQ_Pos 4UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_INITPLLFRQ_Msk 0x10UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDE_K1_SHFT_MIN_Pos 5UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDE_K1_SHFT_MIN_Msk 0x1E0UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDE_K2_SHFT_MIN_Pos 9UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDE_K2_SHFT_MIN_Msk 0x1E00UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_NEWLEMLSEEN_Pos 13UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_NEWLEMLSEEN_Msk 0x2000UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDEINITBITS_Pos 16UL
#define BTSS_FWONLY_LEMLSE2_1_LEMLSE2_1_LE_PARAMS_IN_PLLWIDEINITBITS_Msk 0x3F0000UL
/* BTSS_FWONLY.LEMLSE4_3 */
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_0_Pos 0UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_0_Msk 0x3FUL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_1_Pos 6UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_1_Msk 0xFC0UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_2_Pos 16UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_2_Msk 0x3F0000UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_3_Pos 22UL
#define BTSS_FWONLY_LEMLSE4_3_LEMLSE4_3_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_3_Msk 0xFC00000UL
/* BTSS_FWONLY.LEMLSE6_5 */
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_4_Pos 0UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_4_Msk 0x3FUL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_5_Pos 6UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_5_Msk 0xFC0UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_6_Pos 16UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_6_Msk 0x3F0000UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_7_Pos 22UL
#define BTSS_FWONLY_LEMLSE6_5_LEMLSE6_5_LE_PARAMS_IN_PLLWIDE_K1_INCR_TIMES_7_Msk 0xFC00000UL
/* BTSS_FWONLY.LEMLSE8_7 */
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_0_Pos 0UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_0_Msk 0x3FUL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_1_Pos 6UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_1_Msk 0xFC0UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_2_Pos 16UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_2_Msk 0x3F0000UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_3_Pos 22UL
#define BTSS_FWONLY_LEMLSE8_7_LEMLSE8_7_LE_PARAMS_IN_PLLWIDE_K2_INCR_TIMES_3_Msk 0xFC00000UL
/* BTSS_FWONLY.LEMLSE10_9 */
#define BTSS_FWONLY_LEMLSE10_9_LEMLSE10_9_Pos   0UL
#define BTSS_FWONLY_LEMLSE10_9_LEMLSE10_9_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.LNARSSIRAMAD */
#define BTSS_FWONLY_LNARSSIRAMAD_LNARSSIRAMAD_Pos 0UL
#define BTSS_FWONLY_LNARSSIRAMAD_LNARSSIRAMAD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LNARSSIRAMD */
#define BTSS_FWONLY_LNARSSIRAMD_LNARSSIRAMD_Pos 0UL
#define BTSS_FWONLY_LNARSSIRAMD_LNARSSIRAMD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LNARSSIENABLE */
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSIRAMCLKON_Pos 0UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSIRAMCLKON_Msk 0x1UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSICOEXEN_Pos 1UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSICOEXEN_Msk 0x2UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_DEDICATEDLNA_Pos 2UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_DEDICATEDLNA_Msk 0x4UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSILATENCY_Pos 3UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_LNARSSILATENCY_Msk 0x78UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_COEXCHANGEDETECTED_Pos 7UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_COEXCHANGEDETECTED_Msk 0x80UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_ADCRSSISATLEVEL_Pos 8UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_ADCRSSISATLEVEL_Msk 0x7F00UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_ADCRSSISATURATION_Pos 15UL
#define BTSS_FWONLY_LNARSSIENABLE_LNARSSIENABLE_ADCRSSISATURATION_Msk 0x8000UL
/* BTSS_FWONLY.LNARSSIAVERAGE_LNARSSICOMP0 */
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSINFLEVEL_Pos 0UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSINFLEVEL_Msk 0x7FUL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSINOISEFLOOR_Pos 7UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSINOISEFLOOR_Msk 0x80UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_SENSORTEMPERATURE_Pos 8UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_SENSORTEMPERATURE_Msk 0xFF00UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSIAVERAGEAFH_Pos 16UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSIAVERAGEAFH_Msk 0xF0000UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSIAVERAGE_Pos 20UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSIAVERAGE_Msk 0x700000UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_SELECTAFHRSSIAVG_Pos 23UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_SELECTAFHRSSIAVG_Msk 0x800000UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSIAVGEN_Pos 24UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_ADCRSSIAVGEN_Msk 0x1000000UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSICORRECTIONDONE_Pos 25UL
#define BTSS_FWONLY_LNARSSIAVERAGE_LNARSSICOMP0_LNARSSIAVERAGE_LNARSSICOMP0_RSSICORRECTIONDONE_Msk 0x2000000UL
/* BTSS_FWONLY.LNARSSICOMP2_1RO */
#define BTSS_FWONLY_LNARSSICOMP2_1RO_LNARSSICOMP2_1RO_LNARSSIGAINCOMP_Pos 0UL
#define BTSS_FWONLY_LNARSSICOMP2_1RO_LNARSSICOMP2_1RO_LNARSSIGAINCOMP_Msk 0xFFFFUL
#define BTSS_FWONLY_LNARSSICOMP2_1RO_LNARSSICOMP2_1RO_LNARSSIGAININTERP_Pos 16UL
#define BTSS_FWONLY_LNARSSICOMP2_1RO_LNARSSICOMP2_1RO_LNARSSIGAININTERP_Msk 0xFFFF0000UL
/* BTSS_FWONLY.LNARSSICOMP4_3RO */
#define BTSS_FWONLY_LNARSSICOMP4_3RO_LNARSSICOMP4_3RO_ADCRSSIDBOUT_Pos 0UL
#define BTSS_FWONLY_LNARSSICOMP4_3RO_LNARSSICOMP4_3RO_ADCRSSIDBOUT_Msk 0xFFFFUL
#define BTSS_FWONLY_LNARSSICOMP4_3RO_LNARSSICOMP4_3RO_LNARSSICOMPDBOUT_Pos 16UL
#define BTSS_FWONLY_LNARSSICOMP4_3RO_LNARSSICOMP4_3RO_LNARSSICOMPDBOUT_Msk 0xFFFF0000UL
/* BTSS_FWONLY.RXPYLDWEAKSYMBOLRDIDX */
#define BTSS_FWONLY_RXPYLDWEAKSYMBOLRDIDX_RXPYLDWEAKSYMBOLRDIDX_Pos 0UL
#define BTSS_FWONLY_RXPYLDWEAKSYMBOLRDIDX_RXPYLDWEAKSYMBOLRDIDX_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RXPYLDWEAKSYMBOLPOSRO */
#define BTSS_FWONLY_RXPYLDWEAKSYMBOLPOSRO_RXPYLDWEAKSYMBOLPOSRO_Pos 0UL
#define BTSS_FWONLY_RXPYLDWEAKSYMBOLPOSRO_RXPYLDWEAKSYMBOLPOSRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RXBLOCKSELOVR */
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF1SELOVRVAL_Pos 0UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF1SELOVRVAL_Msk 0x1UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF1SELOVR_Pos 1UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF1SELOVR_Msk 0x2UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF4SELOVRVAL_Pos 2UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF4SELOVRVAL_Msk 0xCUL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF4SELOVR_Pos 4UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_AADF4SELOVR_Msk 0x10UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_DDFS4SELOVRVAL_Pos 5UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_DDFS4SELOVRVAL_Msk 0x20UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_DDFS4SELOVR_Pos 6UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_DDFS4SELOVR_Msk 0x40UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCTXRAFRAC_Pos 7UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCTXRAFRAC_Msk 0x80UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCRXRAFRAC_Pos 8UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCRXRAFRAC_Msk 0x100UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCRXDEROT_Pos 9UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCRXDEROT_Msk 0x200UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCTXRAFRAC_EDR_Pos 10UL
#define BTSS_FWONLY_RXBLOCKSELOVR_RXBLOCKSELOVR_USELEGACYCALCTXRAFRAC_EDR_Msk 0x400UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK12 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK12_TXDIRECTMODHGFSK12_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK12_TXDIRECTMODHGFSK12_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TXDIRECTMODHGFSK11_10 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK11_10_TXDIRECTMODHGFSK11_10_TXDIRMOD_HGFSK10_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK11_10_TXDIRECTMODHGFSK11_10_TXDIRMOD_HGFSK10_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK11_10_TXDIRECTMODHGFSK11_10_TXDIRMOD_HGFSK11_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK11_10_TXDIRECTMODHGFSK11_10_TXDIRMOD_HGFSK11_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK9_8 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK9_8_TXDIRECTMODHGFSK9_8_TXDIRMOD_HGFSK8_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK9_8_TXDIRECTMODHGFSK9_8_TXDIRMOD_HGFSK8_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK9_8_TXDIRECTMODHGFSK9_8_TXDIRMOD_HGFSK9_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK9_8_TXDIRECTMODHGFSK9_8_TXDIRMOD_HGFSK9_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK7_6 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK7_6_TXDIRECTMODHGFSK7_6_TXDIRMOD_HGFSK6_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK7_6_TXDIRECTMODHGFSK7_6_TXDIRMOD_HGFSK6_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK7_6_TXDIRECTMODHGFSK7_6_TXDIRMOD_HGFSK7_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK7_6_TXDIRECTMODHGFSK7_6_TXDIRMOD_HGFSK7_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK5_4 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK5_4_TXDIRECTMODHGFSK5_4_TXDIRMOD_HGFSK4_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK5_4_TXDIRECTMODHGFSK5_4_TXDIRMOD_HGFSK4_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK5_4_TXDIRECTMODHGFSK5_4_TXDIRMOD_HGFSK5_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK5_4_TXDIRECTMODHGFSK5_4_TXDIRMOD_HGFSK5_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK3_2 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK3_2_TXDIRECTMODHGFSK3_2_TXDIRMOD_HGFSK2_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK3_2_TXDIRECTMODHGFSK3_2_TXDIRMOD_HGFSK2_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK3_2_TXDIRECTMODHGFSK3_2_TXDIRMOD_HGFSK3_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK3_2_TXDIRECTMODHGFSK3_2_TXDIRMOD_HGFSK3_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODHGFSK1_0 */
#define BTSS_FWONLY_TXDIRECTMODHGFSK1_0_TXDIRECTMODHGFSK1_0_TXDIRMOD_HGFSK0_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK1_0_TXDIRECTMODHGFSK1_0_TXDIRMOD_HGFSK0_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODHGFSK1_0_TXDIRECTMODHGFSK1_0_TXDIRMOD_HGFSK1_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODHGFSK1_0_TXDIRECTMODHGFSK1_0_TXDIRMOD_HGFSK1_Msk 0x3FFF0000UL
/* BTSS_FWONLY.RXINITANGLERO */
#define BTSS_FWONLY_RXINITANGLERO_RXINITANGLERO_Pos 0UL
#define BTSS_FWONLY_RXINITANGLERO_RXINITANGLERO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.OVRSYNC1_0 */
#define BTSS_FWONLY_OVRSYNC1_0_OVRSYNC1_0_Pos   0UL
#define BTSS_FWONLY_OVRSYNC1_0_OVRSYNC1_0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.OVRSYNC3_2 */
#define BTSS_FWONLY_OVRSYNC3_2_OVRSYNC3_2_Pos   0UL
#define BTSS_FWONLY_OVRSYNC3_2_OVRSYNC3_2_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.LELRDEMODCTRL */
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_TIMECORRLIM_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_TIMECORRLIM_Msk 0xFUL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_TIMETRACKEN_Pos 9UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_TIMETRACKEN_Msk 0x200UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_FREQTRKCOREN_Pos 10UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_FREQTRKCOREN_Msk 0x400UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_FREQTRACKEN_Pos 11UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_FREQTRACKEN_Msk 0x800UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DIFF500KOPT_Pos 12UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DIFF500KOPT_Msk 0x1000UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DPLLDYN_Pos 13UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DPLLDYN_Msk 0x2000UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DPLLENB_Pos 14UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_DPLLENB_Msk 0x4000UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_COHERENT_Pos 15UL
#define BTSS_FWONLY_LELRDEMODCTRL_LELRDEMODCTRL_COHERENT_Msk 0x8000UL
/* BTSS_FWONLY.LELRSYNCGAINCTRL2_1 */
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC1_Pos 0UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC1_Msk 0x7UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC2_Pos 4UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC2_Msk 0x70UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC3_Pos 8UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_GAINSTATIC3_Msk 0x700UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_CLIPLEVELTHR1_Pos 16UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_CLIPLEVELTHR1_Msk 0x7F0000UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_CLIPLEVELTHR2_Pos 24UL
#define BTSS_FWONLY_LELRSYNCGAINCTRL2_1_LELRSYNCGAINCTRL2_1_CLIPLEVELTHR2_Msk 0x7F000000UL
/* BTSS_FWONLY.LELRDEMODCOEF1_0 */
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_1_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_1_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_0_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_0_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_3_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_3_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_2_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF1_0_LELRDEMODCOEF1_0_K1_2_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF3_2 */
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_5_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_5_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_4_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_4_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_7_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_7_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_6_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF3_2_LELRDEMODCOEF3_2_K1_6_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF5_4 */
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K1_9_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K1_9_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K1_8_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K1_8_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K2_1_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K2_1_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K2_0_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF5_4_LELRDEMODCOEF5_4_K2_0_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF7_6 */
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_3_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_3_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_2_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_2_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_5_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_5_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_4_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF7_6_LELRDEMODCOEF7_6_K2_4_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF9_8 */
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_7_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_7_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_6_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_6_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_9_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_9_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_8_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF9_8_LELRDEMODCOEF9_8_K2_8_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF11_10 */
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_1_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_1_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_0_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_0_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_3_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_3_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_2_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF11_10_LELRDEMODCOEF11_10_K_ITER_2_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF13_12 */
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_5_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_5_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_4_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_4_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_7_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_7_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_6_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF13_12_LELRDEMODCOEF13_12_K_ITER_6_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF15_14 */
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K_ITER_9_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K_ITER_9_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K_ITER_8_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K_ITER_8_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K1_F_500K_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K1_F_500K_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K1_F_125K_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF15_14_LELRDEMODCOEF15_14_K1_F_125K_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRDEMODCOEF17_16 */
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K2_F_500K_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K2_F_500K_Msk 0xFFUL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K2_F_125K_Pos 8UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K2_F_125K_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K_ITER_F_Pos 16UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_K_ITER_F_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_LLRGAINCOH_Pos 24UL
#define BTSS_FWONLY_LELRDEMODCOEF17_16_LELRDEMODCOEF17_16_LLRGAINCOH_Msk 0x3F000000UL
/* BTSS_FWONLY.LELRSYNCGAIN_LELRDEMODREFPH0 */
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_FTRKREFPH_0_Pos 0UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_FTRKREFPH_0_Msk 0x3FFUL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_GAINTHR_Pos 16UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_GAINTHR_Msk 0x1F0000UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_TIMEOFFSET_Pos 21UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_TIMEOFFSET_Msk 0x7E00000UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_GAINSTATIC_Pos 27UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_GAINSTATIC_Msk 0x38000000UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_ENBCORDICCFO_Pos 30UL
#define BTSS_FWONLY_LELRSYNCGAIN_LELRDEMODREFPH0_LELRSYNCGAIN_LELRDEMODREFPH0_ENBCORDICCFO_Msk 0x40000000UL
/* BTSS_FWONLY.LELRDEMODREFPH2_1 */
#define BTSS_FWONLY_LELRDEMODREFPH2_1_LELRDEMODREFPH2_1_FTRKREFPH_1_Pos 0UL
#define BTSS_FWONLY_LELRDEMODREFPH2_1_LELRDEMODREFPH2_1_FTRKREFPH_1_Msk 0x3FFUL
#define BTSS_FWONLY_LELRDEMODREFPH2_1_LELRDEMODREFPH2_1_FTRKREFPH_2_Pos 16UL
#define BTSS_FWONLY_LELRDEMODREFPH2_1_LELRDEMODREFPH2_1_FTRKREFPH_2_Msk 0x3FF0000UL
/* BTSS_FWONLY.LELRDEMODREG1_0 */
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_FTRKAVGLEN_Pos 0UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_FTRKAVGLEN_Msk 0x3UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_LLRGAINDIFF_Pos 2UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_LLRGAINDIFF_Msk 0xFCUL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_SYNCTHR_Pos 8UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_SYNCTHR_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_TIMECORRTHR_Pos 16UL
#define BTSS_FWONLY_LELRDEMODREG1_0_LELRDEMODREG1_0_TIMECORRTHR_Msk 0x3FF0000UL
/* BTSS_FWONLY.LELRDEMODREG3_2 */
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_TIMECORRRSTVAL_Pos 0UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_TIMECORRRSTVAL_Msk 0x3FFUL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_MINADDRCORRLEN_Pos 16UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_MINADDRCORRLEN_Msk 0x7F0000UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_UNILEDEMEN_Pos 24UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_UNILEDEMEN_Msk 0x1000000UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_LEDEMDLY_Pos 25UL
#define BTSS_FWONLY_LELRDEMODREG3_2_LELRDEMODREG3_2_LEDEMDLY_Msk 0x7E000000UL
/* BTSS_FWONLY.LELRDEMODREG5_4 */
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHTHRL_Pos 0UL
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHTHRL_Msk 0x7FFFUL
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHSELEN_Pos 15UL
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHSELEN_Msk 0x8000UL
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHTHRH_Pos 16UL
#define BTSS_FWONLY_LELRDEMODREG5_4_LELRDEMODREG5_4_AUTOCOHTHRH_Msk 0x7FFF0000UL
/* BTSS_FWONLY.LELRDECODREG1_0 */
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_WHITENING_Pos 0UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_WHITENING_Msk 0xFFUL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_PLDLEN_Pos 8UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_PLDLEN_Msk 0xFF00UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_VALBIAS_Pos 16UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_VALBIAS_Msk 0x7FF0000UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_IDXBIAS_Pos 27UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_IDXBIAS_Msk 0x38000000UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_TERMINATED_Pos 30UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_TERMINATED_Msk 0x40000000UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_DATACHLEN_Pos 31UL
#define BTSS_FWONLY_LELRDECODREG1_0_LELRDECODREG1_0_DATACHLEN_Msk 0x80000000UL
/* BTSS_FWONLY.LELRDECODREG3_2 */
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_DEFBIAS_Pos 0UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_DEFBIAS_Msk 0x7FFUL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEWHITENING_Pos 13UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEWHITENING_Msk 0x2000UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEMACLEN_Pos 14UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEMACLEN_Msk 0x4000UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEPLDLEN_Pos 15UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_USEPLDLEN_Msk 0x8000UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_RIRELTHR_Pos 16UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_RIRELTHR_Msk 0x7FF0000UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_RIRELEN_Pos 27UL
#define BTSS_FWONLY_LELRDECODREG3_2_LELRDECODREG3_2_RIRELEN_Msk 0x8000000UL
/* BTSS_FWONLY.LELRDECODSPARE_LELRCTRLSPARE */
#define BTSS_FWONLY_LELRDECODSPARE_LELRCTRLSPARE_LELRDECODSPARE_LELRCTRLSPARE_CTRLSPARE_Pos 0UL
#define BTSS_FWONLY_LELRDECODSPARE_LELRCTRLSPARE_LELRDECODSPARE_LELRCTRLSPARE_CTRLSPARE_Msk 0xFFFFUL
#define BTSS_FWONLY_LELRDECODSPARE_LELRCTRLSPARE_LELRDECODSPARE_LELRCTRLSPARE_DECODSPARE_Pos 16UL
#define BTSS_FWONLY_LELRDECODSPARE_LELRCTRLSPARE_LELRDECODSPARE_LELRCTRLSPARE_DECODSPARE_Msk 0xFFFF0000UL
/* BTSS_FWONLY.LELRCTRLREG1_LELRCTRLREG */
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ADDRVLD_Pos 0UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ADDRVLD_Msk 0x3UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_INITDLY_Pos 2UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_INITDLY_Msk 0x3FCUL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_LELR_EN_OVRVAL_Pos 10UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_LELR_EN_OVRVAL_Msk 0xC00UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_LELR_EN_OVR_Pos 12UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_LELR_EN_OVR_Msk 0x1000UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ENABLE_Pos 15UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ENABLE_Msk 0x8000UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ADDRTHR_Pos 16UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_ADDRTHR_Msk 0x3F0000UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_USERINREL_Pos 22UL
#define BTSS_FWONLY_LELRCTRLREG1_LELRCTRLREG_LELRCTRLREG1_LELRCTRLREG_USERINREL_Msk 0x400000UL
/* BTSS_FWONLY.LELRNUMDIFFCORCTRL_LELRDEMODSPARE */
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_DEMODSPARE_Pos 0UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_DEMODSPARE_Msk 0xFFFFUL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_NUMDIFFCOR_Pos 16UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_NUMDIFFCOR_Msk 0xF0000UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_FTSSEL_Pos 20UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_FTSSEL_Msk 0x300000UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_FTSNUMADJ_Pos 24UL
#define BTSS_FWONLY_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_LELRNUMDIFFCORCTRL_LELRDEMODSPARE_FTSNUMADJ_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRSYNCCTRL_LELRSYNCSPARE */
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_SYNCSPARE_Pos 0UL
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_SYNCSPARE_Msk 0xFFFFUL
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_CAADLYTHR_Pos 16UL
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_CAADLYTHR_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_POWSTEP_Pos 24UL
#define BTSS_FWONLY_LELRSYNCCTRL_LELRSYNCSPARE_LELRSYNCCTRL_LELRSYNCSPARE_POWSTEP_Msk 0xFF000000UL
/* BTSS_FWONLY.LELRCTRLADDR */
#define BTSS_FWONLY_LELRCTRLADDR_LELRCTRLADDR_Pos 0UL
#define BTSS_FWONLY_LELRCTRLADDR_LELRCTRLADDR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LELRDEMODCADDR0_1 */
#define BTSS_FWONLY_LELRDEMODCADDR0_1_LELRDEMODCADDR0_1_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCADDR0_1_LELRDEMODCADDR0_1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LELRDEMODCADDR2_3 */
#define BTSS_FWONLY_LELRDEMODCADDR2_3_LELRDEMODCADDR2_3_Pos 0UL
#define BTSS_FWONLY_LELRDEMODCADDR2_3_LELRDEMODCADDR2_3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.LELRADDRRO */
#define BTSS_FWONLY_LELRADDRRO_LELRADDRRO_Pos   0UL
#define BTSS_FWONLY_LELRADDRRO_LELRADDRRO_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.LELRAGCCTRL_LELRDEBUGREG2 */
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRDBGSEL_Pos 0UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRDBGSEL_Msk 0xFUL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRSTASEL_Pos 4UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRSTASEL_Msk 0xF0UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_AGCHYSTERESIS_LE_Pos 8UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_AGCHYSTERESIS_LE_Msk 0x7F00UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRSTAFRZ_Pos 15UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_LELRSTAFRZ_Msk 0x8000UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_AGCHYSTERESIS_LR_Pos 16UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_AGCHYSTERESIS_LR_Msk 0x7F0000UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_BACKOFF6DB_LR_Pos 23UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_BACKOFF6DB_LR_Msk 0x800000UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_ALPHA_LR_Pos 24UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_ALPHA_LR_Msk 0x7000000UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_FASTAGCLEVMIN_LR_Pos 28UL
#define BTSS_FWONLY_LELRAGCCTRL_LELRDEBUGREG2_LELRAGCCTRL_LELRDEBUGREG2_FASTAGCLEVMIN_LR_Msk 0xF0000000UL
/* BTSS_FWONLY.LELRSYNCTRESH2_LELRSYNCREG */
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_SETPOINT_Pos 0UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_SETPOINT_Msk 0xFFFFUL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_EPOCHTHR_Pos 16UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_EPOCHTHR_Msk 0xF0000UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_SYNCDLYTHR_Pos 20UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_SYNCDLYTHR_Msk 0x3F00000UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_PEAKTHR_Pos 26UL
#define BTSS_FWONLY_LELRSYNCTRESH2_LELRSYNCREG_LELRSYNCTRESH2_LELRSYNCREG_PEAKTHR_Msk 0xFC000000UL
/* BTSS_FWONLY.LELRSYNCTRESH1_0 */
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_ENERGYTHR_Pos 0UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_ENERGYTHR_Msk 0xFFUL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_CORRTHR_Pos 8UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_CORRTHR_Msk 0xFF00UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_FREQTHR_Pos 16UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_FREQTHR_Msk 0xFF0000UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_THERMALTHR_Pos 24UL
#define BTSS_FWONLY_LELRSYNCTRESH1_0_LELRSYNCTRESH1_0_THERMALTHR_Msk 0x7F000000UL
/* BTSS_FWONLY.LELRSTATUSRO */
#define BTSS_FWONLY_LELRSTATUSRO_LELRSTATUSRO_LELRRSVD_Pos 0UL
#define BTSS_FWONLY_LELRSTATUSRO_LELRSTATUSRO_LELRRSVD_Msk 0x1UL
#define BTSS_FWONLY_LELRSTATUSRO_LELRSTATUSRO_LELRRATE_Pos 1UL
#define BTSS_FWONLY_LELRSTATUSRO_LELRSTATUSRO_LELRRATE_Msk 0x2UL
/* BTSS_FWONLY.LELRDEBUGREG1_0RO */
#define BTSS_FWONLY_LELRDEBUGREG1_0RO_LELRDEBUGREG1_0RO_LELRDEMSTA_Pos 0UL
#define BTSS_FWONLY_LELRDEBUGREG1_0RO_LELRDEBUGREG1_0RO_LELRDEMSTA_Msk 0xFFFFUL
#define BTSS_FWONLY_LELRDEBUGREG1_0RO_LELRDEBUGREG1_0RO_LELRFREQRDB_Pos 16UL
#define BTSS_FWONLY_LELRDEBUGREG1_0RO_LELRDEBUGREG1_0RO_LELRFREQRDB_Msk 0x7FFF0000UL
/* BTSS_FWONLY.LELRAGCCTRL3_2 */
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_TARGETADCRSSIGBLR_Pos 0UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_TARGETADCRSSIGBLR_Msk 0x7FUL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_GAINOVR_D_LR_Pos 8UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_GAINOVR_D_LR_Msk 0x3F00UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_FASTAGCSTEPNBBLR_Pos 16UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_FASTAGCSTEPNBBLR_Msk 0x70000UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_FASTAGCENABLEBLR_Pos 19UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_FASTAGCENABLEBLR_Msk 0x80000UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_LARGEGAINCHANGETHROVRVAL_Pos 24UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_LARGEGAINCHANGETHROVRVAL_Msk 0xF000000UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_LARGEGAINCHANGETHROVR_Pos 31UL
#define BTSS_FWONLY_LELRAGCCTRL3_2_LELRAGCCTRL3_2_LARGEGAINCHANGETHROVR_Msk 0x80000000UL
/* BTSS_FWONLY.AGCCTRL5_4 */
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTO_Pos 0UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTO_Msk 0xFFUL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTD_Pos 8UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTD_Msk 0x3F00UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPURX_Pos 14UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPURX_Msk 0x4000UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTX_Pos 15UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCPUTX_Msk 0x8000UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCCTRLRSSI_Pos 16UL
#define BTSS_FWONLY_AGCCTRL5_4_AGCCTRL5_4_AGCCTRLRSSI_Msk 0xFFFF0000UL
/* BTSS_FWONLY.AGCCTRL2 */
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_TARGETADCRSSIP_Pos 0UL
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_TARGETADCRSSIP_Msk 0x7FUL
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_SYNCFOUNDCNTMAX_Pos 7UL
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_SYNCFOUNDCNTMAX_Msk 0x780UL
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_AGC_RAM_IF_Pos 11UL
#define BTSS_FWONLY_AGCCTRL2_AGCCTRL2_AGC_RAM_IF_Msk 0xF800UL
/* BTSS_FWONLY.TXRAFRACBASE1_0 */
#define BTSS_FWONLY_TXRAFRACBASE1_0_TXRAFRACBASE1_0_TXRAFRACBASE_17_0_Pos 0UL
#define BTSS_FWONLY_TXRAFRACBASE1_0_TXRAFRACBASE1_0_TXRAFRACBASE_17_0_Msk 0x3FFFFUL
#define BTSS_FWONLY_TXRAFRACBASE1_0_TXRAFRACBASE1_0_TXRAFRACDELTA_Pos 24UL
#define BTSS_FWONLY_TXRAFRACBASE1_0_TXRAFRACBASE1_0_TXRAFRACDELTA_Msk 0x7F000000UL
/* BTSS_FWONLY.TXRFRASIG_TXRAFRACSHIFT0 */
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_TXRATIMESHIFT_15_0_Pos 0UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_TXRATIMESHIFT_15_0_Msk 0xFFFFUL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_STAT_CLR_Pos 16UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_STAT_CLR_Msk 0x10000UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_ADJ_MINUS_Pos 17UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_ADJ_MINUS_Msk 0x3E0000UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_ADJ_PLUS_Pos 22UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_ADJ_PLUS_Msk 0x7C00000UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_CTRL_Pos 27UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_CTRL_Msk 0x38000000UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_DLY_SEL_Pos 30UL
#define BTSS_FWONLY_TXRFRASIG_TXRAFRACSHIFT0_TXRFRASIG_TXRAFRACSHIFT0_RF_TX_RA_DLY_SEL_Msk 0xC0000000UL
/* BTSS_FWONLY.RXTXCTRLBLE_TXCTRL0 */
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_TXRATIMESHIFT_17_16_Pos 0UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_TXRATIMESHIFT_17_16_Msk 0x3UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_VCOBGPURSTDIS_Pos 3UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_VCOBGPURSTDIS_Msk 0x8UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_CLK400RSTDIS_Pos 4UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_CLK400RSTDIS_Msk 0x10UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_RFCHANNUM_Pos 8UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_RFCHANNUM_Msk 0x7F00UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_DEMRAMPDIS_Pos 15UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_DEMRAMPDIS_Msk 0x8000UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_FREQDEVBLE_Pos 16UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_FREQDEVBLE_Msk 0xF0000UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_WIBDEVBLE_Pos 20UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_WIBDEVBLE_Msk 0x100000UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_CSDFMODEBLE_Pos 21UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_CSDFMODEBLE_Msk 0x1E00000UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_SETINITGAINBLE_Pos 25UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_SETINITGAINBLE_Msk 0x2000000UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_SPARECTRL_Pos 26UL
#define BTSS_FWONLY_RXTXCTRLBLE_TXCTRL0_RXTXCTRLBLE_TXCTRL0_SPARECTRL_Msk 0xFC000000UL
/* BTSS_FWONLY.TXEQUCTRL1_0 */
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXEQUNUM0_Pos 0UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXEQUNUM0_Msk 0x3FFUL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXDIGGAIN0_Pos 10UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXDIGGAIN0_Msk 0x7C00UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXEQUNUM1_Pos 16UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXEQUNUM1_Msk 0x3FF0000UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXDIGGAIN1_Pos 26UL
#define BTSS_FWONLY_TXEQUCTRL1_0_TXEQUCTRL1_0_TXDIGGAIN1_Msk 0x7C000000UL
/* BTSS_FWONLY.TXEQUCTRL3_2 */
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXEQUNUM2_Pos 0UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXEQUNUM2_Msk 0x3FFUL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXDIGGAIN2_Pos 10UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXDIGGAIN2_Msk 0x7C00UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXEQUDENOM1_Pos 16UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXEQUDENOM1_Msk 0x3FF0000UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXDIGGAIN3_Pos 26UL
#define BTSS_FWONLY_TXEQUCTRL3_2_TXEQUCTRL3_2_TXDIGGAIN3_Msk 0x7C000000UL
/* BTSS_FWONLY.TXEQUCTRL4 */
#define BTSS_FWONLY_TXEQUCTRL4_TXEQUCTRL4_TXEQUDENOM2_Pos 0UL
#define BTSS_FWONLY_TXEQUCTRL4_TXEQUCTRL4_TXEQUDENOM2_Msk 0x3FFUL
#define BTSS_FWONLY_TXEQUCTRL4_TXEQUCTRL4_TXDIGGAIN4_Pos 10UL
#define BTSS_FWONLY_TXEQUCTRL4_TXEQUCTRL4_TXDIGGAIN4_Msk 0x7C00UL
/* BTSS_FWONLY.RXSTATUS0_RXRAFRACRO */
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_RXRAFRAC_Pos 0UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_RXRAFRAC_Msk 0x3FFFFUL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_BLKPRESENT_Pos 21UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_BLKPRESENT_Msk 0x200000UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_DIGGAINPTRSYNC_Pos 24UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_DIGGAINPTRSYNC_Msk 0xF000000UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_WRSSIGAINPTRFINAL_Pos 28UL
#define BTSS_FWONLY_RXSTATUS0_RXRAFRACRO_RXSTATUS0_RXRAFRACRO_WRSSIGAINPTRFINAL_Msk 0xF0000000UL
/* BTSS_FWONLY.RXRAFRACBASE1_0 */
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_RXRAFRACBASE_17_0_Pos 0UL
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_RXRAFRACBASE_17_0_Msk 0x3FFFFUL
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_GAINOVR_D_Pos 18UL
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_GAINOVR_D_Msk 0xFC0000UL
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_RXRAFRACDELTA_Pos 24UL
#define BTSS_FWONLY_RXRAFRACBASE1_0_RXRAFRACBASE1_0_RXRAFRACDELTA_Msk 0x3F000000UL
/* BTSS_FWONLY.RXRAFRACSHIFT1_0 */
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_RXRATIMESHIFT_17_0_Pos 0UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_RXRATIMESHIFT_17_0_Msk 0x3FFFFUL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_USELEGACYWRSSI_Pos 18UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_USELEGACYWRSSI_Msk 0x40000UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_WRSSIDCOFFSETOVR_Pos 19UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_WRSSIDCOFFSETOVR_Msk 0x80000UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_WRSSIDCOFFSETOVRVAL_Pos 20UL
#define BTSS_FWONLY_RXRAFRACSHIFT1_0_RXRAFRACSHIFT1_0_WRSSIDCOFFSETOVRVAL_Msk 0xFFF00000UL
/* BTSS_FWONLY.SPURCANCEL_RXCTRL0 */
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_CORDICANGDELTA_Pos 0UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_CORDICANGDELTA_Msk 0x3UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_HIGHLOWINJFLIP_Pos 2UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_HIGHLOWINJFLIP_Msk 0x4UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_VARDEROTSEL_Pos 3UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_VARDEROTSEL_Msk 0x8UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SPURCANCELSEL_Pos 5UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SPURCANCELSEL_Msk 0x60UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_LEGACYINTERPFILT_Pos 7UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_LEGACYINTERPFILT_Msk 0x80UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_CSDFMODE_Pos 8UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_CSDFMODE_Msk 0xF00UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_HIGHLOWINJ_Pos 12UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_HIGHLOWINJ_Msk 0x1000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SWITCHHPFEN_Pos 13UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SWITCHHPFEN_Msk 0x2000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_LEGACYDIGGAIN_Pos 14UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_LEGACYDIGGAIN_Msk 0x4000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SWITCHEQEN_Pos 15UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SWITCHEQEN_Msk 0x8000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_RSSICAPMUX_Pos 24UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_RSSICAPMUX_Msk 0x1000000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SCAN_COMP_SPEC_Pos 26UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SCAN_COMP_SPEC_Msk 0x4000000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SCAN_COMP_STATUS_Pos 27UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_SCAN_COMP_STATUS_Msk 0x8000000UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_GFSKTRKENHEC_Pos 31UL
#define BTSS_FWONLY_SPURCANCEL_RXCTRL0_SPURCANCEL_RXCTRL0_GFSKTRKENHEC_Msk 0x80000000UL
/* BTSS_FWONLY.RXCORDICBASEHI_LO */
#define BTSS_FWONLY_RXCORDICBASEHI_LO_RXCORDICBASEHI_LO_CORDICANGBASELO_Pos 0UL
#define BTSS_FWONLY_RXCORDICBASEHI_LO_RXCORDICBASEHI_LO_CORDICANGBASELO_Msk 0x3FFFUL
#define BTSS_FWONLY_RXCORDICBASEHI_LO_RXCORDICBASEHI_LO_CORDICANGBASEHI_Pos 16UL
#define BTSS_FWONLY_RXCORDICBASEHI_LO_RXCORDICBASEHI_LO_CORDICANGBASEHI_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BISTCTRL1_0 */
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTPKTLEN_Pos 0UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTPKTLEN_Msk 0xFFFUL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTDELAY_Pos 12UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTDELAY_Msk 0xF000UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTDC_Pos 16UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTDC_Msk 0x1FF0000UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTPNTIMER_Pos 25UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTPNTIMER_Msk 0xE000000UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTST_Pos 28UL
#define BTSS_FWONLY_BISTCTRL1_0_BISTCTRL1_0_BISTST_Msk 0x10000000UL
/* BTSS_FWONLY.BISTSTATUSRO */
#define BTSS_FWONLY_BISTSTATUSRO_BISTSTATUSRO_Pos 0UL
#define BTSS_FWONLY_BISTSTATUSRO_BISTSTATUSRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.REVISIONRO */
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_COREREVID_Pos 0UL
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_COREREVID_Msk 0xFFUL
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_CORETYPE_Pos 8UL
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_CORETYPE_Msk 0x7F00UL
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_FPGAEN_Pos 15UL
#define BTSS_FWONLY_REVISIONRO_REVISIONRO_FPGAEN_Msk 0x8000UL
/* BTSS_FWONLY.WRSSICTRL1_0 */
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_LATENCYWRSSI_Pos 0UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_LATENCYWRSSI_Msk 0x7UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_AGCRAMCLKON_Pos 3UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_AGCRAMCLKON_Msk 0x8UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAININDEX_Pos 4UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAININDEX_Msk 0xF0UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_BISTSAMPLINGPT_Pos 8UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_BISTSAMPLINGPT_Msk 0xF00UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_BISTMODE_Pos 12UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_BISTMODE_Msk 0x3000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAINEN_Pos 14UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAINEN_Msk 0x4000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIEN_Pos 15UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIEN_Msk 0x8000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSITHRESH_Pos 16UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSITHRESH_Msk 0x7F0000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIFORCEON_Pos 23UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIFORCEON_Msk 0x800000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAINTHRESH_Pos 24UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_WRSSIGAINTHRESH_Msk 0x3F000000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_RFRXCORDICBYPASS_Pos 30UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_RFRXCORDICBYPASS_Msk 0x40000000UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_LBSMODE_Pos 31UL
#define BTSS_FWONLY_WRSSICTRL1_0_WRSSICTRL1_0_LBSMODE_Msk 0x80000000UL
/* BTSS_FWONLY.WRSSICTRL3_2 */
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP03_Pos 0UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP03_Msk 0xFUL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP02_Pos 4UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP02_Msk 0xF0UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP01_Pos 8UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP01_Msk 0xF00UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP00_Pos 12UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP00_Msk 0xF000UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP07_Pos 16UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP07_Msk 0xF0000UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP06_Pos 20UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP06_Msk 0xF00000UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP05_Pos 24UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP05_Msk 0xF000000UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP04_Pos 28UL
#define BTSS_FWONLY_WRSSICTRL3_2_WRSSICTRL3_2_RECTMAP04_Msk 0xF0000000UL
/* BTSS_FWONLY.WRSSICTRL5_4 */
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP11_Pos 0UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP11_Msk 0xFUL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP10_Pos 4UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP10_Msk 0xF0UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP09_Pos 8UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP09_Msk 0xF00UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP08_Pos 12UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP08_Msk 0xF000UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP15_Pos 16UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP15_Msk 0xF0000UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP14_Pos 20UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP14_Msk 0xF00000UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP13_Pos 24UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP13_Msk 0xF000000UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP12_Pos 28UL
#define BTSS_FWONLY_WRSSICTRL5_4_WRSSICTRL5_4_RECTMAP12_Msk 0xF0000000UL
/* BTSS_FWONLY.WRSSISTATUSRO */
#define BTSS_FWONLY_WRSSISTATUSRO_WRSSISTATUSRO_Pos 0UL
#define BTSS_FWONLY_WRSSISTATUSRO_WRSSISTATUSRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.HPFCTRL1_0 */
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE0EXP1_Pos 0UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE0EXP1_Msk 0xFUL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE0EXP0_Pos 4UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE0EXP0_Msk 0xF0UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE0EXP1_Pos 8UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE0EXP1_Msk 0xF00UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE0EXP0_Pos 12UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE0EXP0_Msk 0xF000UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE1EXP1_Pos 16UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE1EXP1_Msk 0xF0000UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE1EXP0_Pos 20UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_A1MODE1EXP0_Msk 0xF00000UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE1EXP1_Pos 24UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE1EXP1_Msk 0xF000000UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE1EXP0_Pos 28UL
#define BTSS_FWONLY_HPFCTRL1_0_HPFCTRL1_0_B1MODE1EXP0_Msk 0xF0000000UL
/* BTSS_FWONLY.AGCCTRL8_6 */
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCLATENCYDECR_D_Pos 0UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCLATENCYDECR_D_Msk 0xFUL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCLATENCYINCR_D_Pos 4UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCLATENCYINCR_D_Msk 0xF0UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_ALPHA_D_Pos 8UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_ALPHA_D_Msk 0x700UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_DIFFRSSITHRESH_Pos 11UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_DIFFRSSITHRESH_Msk 0xF800UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_TARGETADCRSSIP_D_Pos 16UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_TARGETADCRSSIP_D_Msk 0x7F0000UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCINITTIME_Pos 24UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_AGCINITTIME_Msk 0xF000000UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_LTE_TXACTIVEOVRVAL_Pos 28UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_LTE_TXACTIVEOVRVAL_Msk 0x10000000UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_LTE_TXACTIVEOVR_Pos 29UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_LTE_TXACTIVEOVR_Msk 0x20000000UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_BTPRIORITYOVRVAL_Pos 30UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_BTPRIORITYOVRVAL_Msk 0x40000000UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_BTPRIORITYOVR_Pos 31UL
#define BTSS_FWONLY_AGCCTRL8_6_AGCCTRL8_6_BTPRIORITYOVR_Msk 0x80000000UL
/* BTSS_FWONLY.AGCCTRL9_7 */
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_TARGETADCRSSIG_D_Pos 0UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_TARGETADCRSSIG_D_Msk 0x7FUL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DIGITALAGCDIS_Pos 7UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DIGITALAGCDIS_Msk 0x80UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_AGCHYSTERESIS_D_Pos 8UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_AGCHYSTERESIS_D_Msk 0x7F00UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DIFFRSSITHEN_Pos 15UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DIFFRSSITHEN_Msk 0x8000UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_FIXEDGAIN_A_Pos 16UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_FIXEDGAIN_A_Msk 0x3F0000UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DVGAMINGAINPTRA_Pos 22UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_DVGAMINGAINPTRA_Msk 0x7C00000UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_SHIFTRECTMAPTBL_Pos 27UL
#define BTSS_FWONLY_AGCCTRL9_7_AGCCTRL9_7_SHIFTRECTMAPTBL_Msk 0xF8000000UL
/* BTSS_FWONLY.MAGEQULOW1_0 */
#define BTSS_FWONLY_MAGEQULOW1_0_MAGEQULOW1_0_MAGEQULOW0_Pos 0UL
#define BTSS_FWONLY_MAGEQULOW1_0_MAGEQULOW1_0_MAGEQULOW0_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQULOW1_0_MAGEQULOW1_0_MAGEQULOW1_Pos 16UL
#define BTSS_FWONLY_MAGEQULOW1_0_MAGEQULOW1_0_MAGEQULOW1_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQULOW3_2 */
#define BTSS_FWONLY_MAGEQULOW3_2_MAGEQULOW3_2_MAGEQULOW2_Pos 0UL
#define BTSS_FWONLY_MAGEQULOW3_2_MAGEQULOW3_2_MAGEQULOW2_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQULOW3_2_MAGEQULOW3_2_MAGEQULOW3_Pos 16UL
#define BTSS_FWONLY_MAGEQULOW3_2_MAGEQULOW3_2_MAGEQULOW3_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQULOW5_4 */
#define BTSS_FWONLY_MAGEQULOW5_4_MAGEQULOW5_4_MAGEQULOW4_Pos 0UL
#define BTSS_FWONLY_MAGEQULOW5_4_MAGEQULOW5_4_MAGEQULOW4_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQULOW5_4_MAGEQULOW5_4_MAGEQULOW5_Pos 16UL
#define BTSS_FWONLY_MAGEQULOW5_4_MAGEQULOW5_4_MAGEQULOW5_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQULOW7_6 */
#define BTSS_FWONLY_MAGEQULOW7_6_MAGEQULOW7_6_MAGEQULOW6_Pos 0UL
#define BTSS_FWONLY_MAGEQULOW7_6_MAGEQULOW7_6_MAGEQULOW6_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQULOW7_6_MAGEQULOW7_6_MAGEQULOW7_Pos 16UL
#define BTSS_FWONLY_MAGEQULOW7_6_MAGEQULOW7_6_MAGEQULOW7_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQUHI1_0 */
#define BTSS_FWONLY_MAGEQUHI1_0_MAGEQUHI1_0_MAGEQUHI0_Pos 0UL
#define BTSS_FWONLY_MAGEQUHI1_0_MAGEQUHI1_0_MAGEQUHI0_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQUHI1_0_MAGEQUHI1_0_MAGEQUHI1_Pos 16UL
#define BTSS_FWONLY_MAGEQUHI1_0_MAGEQUHI1_0_MAGEQUHI1_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQUHI3_2 */
#define BTSS_FWONLY_MAGEQUHI3_2_MAGEQUHI3_2_MAGEQUHI2_Pos 0UL
#define BTSS_FWONLY_MAGEQUHI3_2_MAGEQUHI3_2_MAGEQUHI2_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQUHI3_2_MAGEQUHI3_2_MAGEQUHI3_Pos 16UL
#define BTSS_FWONLY_MAGEQUHI3_2_MAGEQUHI3_2_MAGEQUHI3_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQUHI5_4 */
#define BTSS_FWONLY_MAGEQUHI5_4_MAGEQUHI5_4_MAGEQUHI4_Pos 0UL
#define BTSS_FWONLY_MAGEQUHI5_4_MAGEQUHI5_4_MAGEQUHI4_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQUHI5_4_MAGEQUHI5_4_MAGEQUHI5_Pos 16UL
#define BTSS_FWONLY_MAGEQUHI5_4_MAGEQUHI5_4_MAGEQUHI5_Msk 0x3FFF0000UL
/* BTSS_FWONLY.MAGEQUHI7_6 */
#define BTSS_FWONLY_MAGEQUHI7_6_MAGEQUHI7_6_MAGEQUHI6_Pos 0UL
#define BTSS_FWONLY_MAGEQUHI7_6_MAGEQUHI7_6_MAGEQUHI6_Msk 0x3FFFUL
#define BTSS_FWONLY_MAGEQUHI7_6_MAGEQUHI7_6_MAGEQUHI7_Pos 16UL
#define BTSS_FWONLY_MAGEQUHI7_6_MAGEQUHI7_6_MAGEQUHI7_Msk 0x3FFF0000UL
/* BTSS_FWONLY.GDEQUA2_1 */
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUA1_Pos 0UL
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUA1_Msk 0x3FFFUL
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUDISABLE_Pos 15UL
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUDISABLE_Msk 0x8000UL
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUA2_Pos 16UL
#define BTSS_FWONLY_GDEQUA2_1_GDEQUA2_1_GDEQUA2_Msk 0x3FFF0000UL
/* BTSS_FWONLY.SPURCHSEL1_0 */
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH1_8_2_Pos 0UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH1_8_2_Msk 0x7FUL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCANCELALLCH_Pos 7UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCANCELALLCH_Msk 0x80UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH0_8_2_Pos 8UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH0_8_2_Msk 0x7F00UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCANCELALLRATES_Pos 15UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCANCELALLRATES_Msk 0x8000UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH3_8_2_Pos 16UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH3_8_2_Msk 0x7F0000UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH2_8_2_Pos 24UL
#define BTSS_FWONLY_SPURCHSEL1_0_SPURCHSEL1_0_SPURCH2_8_2_Msk 0x7F000000UL
/* BTSS_FWONLY.SPURCHSEL3_2 */
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH5_8_2_Pos 0UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH5_8_2_Msk 0x7FUL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH4_8_2_Pos 8UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH4_8_2_Msk 0x7F00UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH7_8_2_Pos 16UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH7_8_2_Msk 0x7F0000UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH6_8_2_Pos 24UL
#define BTSS_FWONLY_SPURCHSEL3_2_SPURCHSEL3_2_SPURCH6_8_2_Msk 0x7F000000UL
/* BTSS_FWONLY.SPURESTCTRL1_0 */
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_RXLATENCY_Pos 0UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_RXLATENCY_Msk 0x7FUL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTSETTLETIMER_Pos 7UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTSETTLETIMER_Msk 0x780UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTTIMER_Pos 11UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTTIMER_Msk 0xF800UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY1_Pos 16UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY1_Msk 0x70000UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY2_Pos 19UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY2_Msk 0x380000UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY3_Pos 22UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY3_Msk 0x1C00000UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY4_Pos 25UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_DELTALATENCY4_Msk 0xE000000UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTGROUNDEN_Pos 28UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTGROUNDEN_Msk 0x10000000UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTGAINRANGECTRL_Pos 29UL
#define BTSS_FWONLY_SPURESTCTRL1_0_SPURESTCTRL1_0_SPURESTGAINRANGECTRL_Msk 0x60000000UL
/* BTSS_FWONLY.SPURFREQ0_SPURFREQERR0 */
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURFREQERR0_Pos 0UL
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURFREQERR0_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURCH0_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURCH0_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURFREQ0_Pos 16UL
#define BTSS_FWONLY_SPURFREQ0_SPURFREQERR0_SPURFREQ0_SPURFREQERR0_SPURFREQ0_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ1_SPURFREQERR1 */
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURFREQERR1_Pos 0UL
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURFREQERR1_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURCH1_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURCH1_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURFREQ1_Pos 16UL
#define BTSS_FWONLY_SPURFREQ1_SPURFREQERR1_SPURFREQ1_SPURFREQERR1_SPURFREQ1_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ2_SPURFREQERR2 */
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURFREQERR2_Pos 0UL
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURFREQERR2_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURCH2_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURCH2_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURFREQ2_Pos 16UL
#define BTSS_FWONLY_SPURFREQ2_SPURFREQERR2_SPURFREQ2_SPURFREQERR2_SPURFREQ2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ3_SPURFREQERR3 */
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURFREQERR3_Pos 0UL
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURFREQERR3_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURCH3_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURCH3_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURFREQ3_Pos 16UL
#define BTSS_FWONLY_SPURFREQ3_SPURFREQERR3_SPURFREQ3_SPURFREQERR3_SPURFREQ3_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ4_SPURFREQERR4 */
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURFREQERR4_Pos 0UL
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURFREQERR4_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURCH4_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURCH4_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURFREQ4_Pos 16UL
#define BTSS_FWONLY_SPURFREQ4_SPURFREQERR4_SPURFREQ4_SPURFREQERR4_SPURFREQ4_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ5_SPURFREQERR5 */
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURFREQERR5_Pos 0UL
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURFREQERR5_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURCH5_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURCH5_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURFREQ5_Pos 16UL
#define BTSS_FWONLY_SPURFREQ5_SPURFREQERR5_SPURFREQ5_SPURFREQERR5_SPURFREQ5_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ6_SPURFREQERR6 */
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURFREQERR6_Pos 0UL
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURFREQERR6_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURCH6_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURCH6_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURFREQ6_Pos 16UL
#define BTSS_FWONLY_SPURFREQ6_SPURFREQERR6_SPURFREQ6_SPURFREQERR6_SPURFREQ6_Msk 0x7FFF0000UL
/* BTSS_FWONLY.SPURFREQ7_SPURFREQERR7 */
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURFREQERR7_Pos 0UL
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURFREQERR7_Msk 0x3FFFUL
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURCH7_1_0_Pos 14UL
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURCH7_1_0_Msk 0xC000UL
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURFREQ7_Pos 16UL
#define BTSS_FWONLY_SPURFREQ7_SPURFREQERR7_SPURFREQ7_SPURFREQERR7_SPURFREQ7_Msk 0x7FFF0000UL
/* BTSS_FWONLY.MODEMCFG */
#define BTSS_FWONLY_MODEMCFG_MODEMCFG_Pos       0UL
#define BTSS_FWONLY_MODEMCFG_MODEMCFG_Msk       0xFFFFFFFFUL
/* BTSS_FWONLY.ADCCTRL */
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHEREN_Pos 0UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHEREN_Msk 0x1UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERRATE_Pos 1UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERRATE_Msk 0x2UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERMODEOVRVAL_Pos 2UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERMODEOVRVAL_Msk 0x3CUL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERMODEOVR_Pos 6UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCDITHERMODEOVR_Msk 0x40UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCPOLARITYFLIPQ_Pos 7UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCPOLARITYFLIPQ_Msk 0x80UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCPOLARITYFLIPI_Pos 8UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCPOLARITYFLIPI_Msk 0x100UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCSWAPIQ_Pos 9UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_ADCSWAPIQ_Msk 0x200UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_DSREN_Pos   10UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_DSREN_Msk   0x400UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_DSRSEL_Pos  11UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_DSRSEL_Msk  0x1800UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_RF_DSADCPU_OVR_Pos 13UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_RF_DSADCPU_OVR_Msk 0x2000UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_RF_DSADCPU_OVRVAL_Pos 14UL
#define BTSS_FWONLY_ADCCTRL_ADCCTRL_RF_DSADCPU_OVRVAL_Msk 0x4000UL
/* BTSS_FWONLY.LNA1_GAINSET1_0 */
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL0_Pos 0UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL0_Msk 0xFFUL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL1_Pos 8UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL1_Msk 0xFF00UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL2_Pos 16UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL2_Msk 0xFF0000UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL3_Pos 24UL
#define BTSS_FWONLY_LNA1_GAINSET1_0_LNA1_GAINSET1_0_LNA1GAINCTRL3_Msk 0xFF000000UL
/* BTSS_FWONLY.CK400PUCTRLRX_CK400PUCTRLRXBLE */
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURXTOBLE_Pos 0UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURXTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURXTDBLE_Pos 8UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURXTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TO_Pos 16UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TO_Msk 0xFF0000UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TD_Pos 24UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TD_Msk 0x3F000000UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_RX_Pos 30UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_RX_Msk 0x40000000UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TX_Pos 31UL
#define BTSS_FWONLY_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PUCTRLRX_CK400PUCTRLRXBLE_CK400PURX_TX_Msk 0x80000000UL
/* BTSS_FWONLY.CK400PUCTRLTX_CK400PUCTRLTXBLE */
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTXTOBLE_Pos 0UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTXTOBLE_Msk 0xFFUL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTXTDBLE_Pos 8UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTXTDBLE_Msk 0x3F00UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TO_Pos 16UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TO_Msk 0xFF0000UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TD_Pos 24UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TD_Msk 0x3F000000UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_RX_Pos 30UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_RX_Msk 0x40000000UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TX_Pos 31UL
#define BTSS_FWONLY_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUCTRLTX_CK400PUCTRLTXBLE_CK400PUTX_TX_Msk 0x80000000UL
/* BTSS_FWONLY.RXBLOCKSELBLE_SYNCCTRLBLE */
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_SYNCTHRESHBLE_Pos 0UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_SYNCTHRESHBLE_Msk 0x7FUL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_CODEMATCHSTATUS_Pos 7UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_CODEMATCHSTATUS_Msk 0x80UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_CODELENBLE_Pos 8UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_CODELENBLE_Msk 0x7F00UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_ADCCLKSEL_BLE_Pos 16UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_ADCCLKSEL_BLE_Msk 0x10000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_RXIFSEL_BLE_Pos 17UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_RXIFSEL_BLE_Msk 0x60000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_TXRFSEL_BLE_Pos 19UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_TXRFSEL_BLE_Msk 0x180000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPCSDFSEL_BLE_Pos 22UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPCSDFSEL_BLE_Msk 0x400000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPRXRASEL_BLE_Pos 24UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPRXRASEL_BLE_Msk 0x1000000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPC2PSEL_BLE_Pos 26UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_LPC2PSEL_BLE_Msk 0x4000000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_DIRMODBIQUADSEL_BLE_Pos 28UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_DIRMODBIQUADSEL_BLE_Msk 0x10000000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_BTAGCENLINTAB_BLE_Pos 29UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_BTAGCENLINTAB_BLE_Msk 0x20000000UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_BTAGCLUTRAMSEL_BLE_Pos 30UL
#define BTSS_FWONLY_RXBLOCKSELBLE_SYNCCTRLBLE_RXBLOCKSELBLE_SYNCCTRLBLE_BTAGCLUTRAMSEL_BLE_Msk 0xC0000000UL
/* BTSS_FWONLY.PLLVALZSYNCRO */
#define BTSS_FWONLY_PLLVALZSYNCRO_PLLVALZSYNCRO_PLL_VALZSYNC_Pos 0UL
#define BTSS_FWONLY_PLLVALZSYNCRO_PLLVALZSYNCRO_PLL_VALZSYNC_Msk 0x7FUL
#define BTSS_FWONLY_PLLVALZSYNCRO_PLLVALZSYNCRO_HI_LO_INJZSYNC_Pos 7UL
#define BTSS_FWONLY_PLLVALZSYNCRO_PLLVALZSYNCRO_HI_LO_INJZSYNC_Msk 0x80UL
/* BTSS_FWONLY.MABECCTRL */
#define BTSS_FWONLY_MABECCTRL_MABECCTRL_Pos     0UL
#define BTSS_FWONLY_MABECCTRL_MABECCTRL_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.MABECPHMAGAVGRO */
#define BTSS_FWONLY_MABECPHMAGAVGRO_MABECPHMAGAVGRO_Pos 0UL
#define BTSS_FWONLY_MABECPHMAGAVGRO_MABECPHMAGAVGRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECPHAVGRO */
#define BTSS_FWONLY_MABECPHAVGRO_MABECPHAVGRO_Pos 0UL
#define BTSS_FWONLY_MABECPHAVGRO_MABECPHAVGRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECMAGAVGACCUM1_0RO */
#define BTSS_FWONLY_MABECMAGAVGACCUM1_0RO_MABECMAGAVGACCUM1_0RO_Pos 0UL
#define BTSS_FWONLY_MABECMAGAVGACCUM1_0RO_MABECMAGAVGACCUM1_0RO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECMAG2AVGACCUM1_0RO */
#define BTSS_FWONLY_MABECMAG2AVGACCUM1_0RO_MABECMAG2AVGACCUM1_0RO_Pos 0UL
#define BTSS_FWONLY_MABECMAG2AVGACCUM1_0RO_MABECMAG2AVGACCUM1_0RO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECSYMBOLCNTRO */
#define BTSS_FWONLY_MABECSYMBOLCNTRO_MABECSYMBOLCNTRO_Pos 0UL
#define BTSS_FWONLY_MABECSYMBOLCNTRO_MABECSYMBOLCNTRO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECRWSPARE_MABEC0 */
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MA_BEC_VAREST_Pos 0UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MA_BEC_VAREST_Msk 0x3FFFUL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABECEN_Pos 14UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABECEN_Msk 0x4000UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABECSP_Pos 15UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABECSP_Msk 0x8000UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABEC_RW_SPARE_15_0_Pos 16UL
#define BTSS_FWONLY_MABECRWSPARE_MABEC0_MABECRWSPARE_MABEC0_MABEC_RW_SPARE_15_0_Msk 0xFFFF0000UL
/* BTSS_FWONLY.MABECRSPARERO */
#define BTSS_FWONLY_MABECRSPARERO_MABECRSPARERO_Pos 0UL
#define BTSS_FWONLY_MABECRSPARERO_MABECRSPARERO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.MABECMAGFILT_FILTMAGRO */
#define BTSS_FWONLY_MABECMAGFILT_FILTMAGRO_MABECMAGFILT_FILTMAGRO_MA_BEC_FILTMAG_Pos 0UL
#define BTSS_FWONLY_MABECMAGFILT_FILTMAGRO_MABECMAGFILT_FILTMAGRO_MA_BEC_FILTMAG_Msk 0xFFFFUL
#define BTSS_FWONLY_MABECMAGFILT_FILTMAGRO_MABECMAGFILT_FILTMAGRO_MA_BEC_MAGFILT_Pos 16UL
#define BTSS_FWONLY_MABECMAGFILT_FILTMAGRO_MABECMAGFILT_FILTMAGRO_MA_BEC_MAGFILT_Msk 0xFFFF0000UL
/* BTSS_FWONLY.BTAGCRAMAD */
#define BTSS_FWONLY_BTAGCRAMAD_BTAGCRAMAD_Pos   0UL
#define BTSS_FWONLY_BTAGCRAMAD_BTAGCRAMAD_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.BTAGCRAMBO */
#define BTSS_FWONLY_BTAGCRAMBO_BTAGCRAMBO_Pos   0UL
#define BTSS_FWONLY_BTAGCRAMBO_BTAGCRAMBO_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.BTAGCRAMD */
#define BTSS_FWONLY_BTAGCRAMD_BTAGCRAMD_Pos     0UL
#define BTSS_FWONLY_BTAGCRAMD_BTAGCRAMD_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.BT_WRSSIRAMAD */
#define BTSS_FWONLY_BT_WRSSIRAMAD_BT_WRSSIRAMAD_Pos 0UL
#define BTSS_FWONLY_BT_WRSSIRAMAD_BT_WRSSIRAMAD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BT_WRSSIRAMBO */
#define BTSS_FWONLY_BT_WRSSIRAMBO_BT_WRSSIRAMBO_Pos 0UL
#define BTSS_FWONLY_BT_WRSSIRAMBO_BT_WRSSIRAMBO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BT_WRSSIRAMD */
#define BTSS_FWONLY_BT_WRSSIRAMD_BT_WRSSIRAMD_Pos 0UL
#define BTSS_FWONLY_BT_WRSSIRAMD_BT_WRSSIRAMD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.GAINOVR0_1 */
#define BTSS_FWONLY_GAINOVR0_1_GAINOVR0_1_GAINOVRVAL_26_0_Pos 0UL
#define BTSS_FWONLY_GAINOVR0_1_GAINOVR0_1_GAINOVRVAL_26_0_Msk 0x7FFFFFFUL
#define BTSS_FWONLY_GAINOVR0_1_GAINOVR0_1_GAINOVR_Pos 31UL
#define BTSS_FWONLY_GAINOVR0_1_GAINOVR0_1_GAINOVR_Msk 0x80000000UL
/* BTSS_FWONLY.TXDEBUG */
#define BTSS_FWONLY_TXDEBUG_TXDEBUG_TXGAINEQUBYPASS_Pos 0UL
#define BTSS_FWONLY_TXDEBUG_TXDEBUG_TXGAINEQUBYPASS_Msk 0x1UL
#define BTSS_FWONLY_TXDEBUG_TXDEBUG_TXRABYPASS_Pos 1UL
#define BTSS_FWONLY_TXDEBUG_TXDEBUG_TXRABYPASS_Msk 0x2UL
/* BTSS_FWONLY.TXRXRABUFTRK_TXRXRASIG */
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_EN_Pos 0UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_EN_Msk 0x1UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_EN_Pos 1UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_EN_Msk 0x2UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_DEBUG_SEL_Pos 2UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_DEBUG_SEL_Msk 0x1CUL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_DEBUG_SEL_Pos 5UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_DEBUG_SEL_Msk 0x1E0UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_START_Pos 9UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_START_Msk 0xE00UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_UB_Pos 12UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_UB_Msk 0x7000UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_LB_Pos 16UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_TX_RA_LB_Msk 0x70000UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_LB_Pos 19UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_LB_Msk 0x380000UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_START_Pos 22UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_START_Msk 0x1C00000UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_UB_Pos 25UL
#define BTSS_FWONLY_TXRXRABUFTRK_TXRXRASIG_TXRXRABUFTRK_TXRXRASIG_RF_RX_RA_UB_Msk 0xE000000UL
/* BTSS_FWONLY.RXBLKRSSITARGET_DIGGAINLMT */
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_LIMITU_D_Pos 0UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_LIMITU_D_Msk 0x3FUL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_LIMITL_D_Pos 6UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_LIMITL_D_Msk 0xFC0UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_FIXEDGAIN_D_Pos 12UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_FIXEDGAIN_D_Msk 0xF000UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_TARGETADCRSSIG_BLK_Pos 16UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_TARGETADCRSSIG_BLK_Msk 0x7F0000UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_TARGETADCRSSIP_BLK_Pos 24UL
#define BTSS_FWONLY_RXBLKRSSITARGET_DIGGAINLMT_RXBLKRSSITARGET_DIGGAINLMT_TARGETADCRSSIP_BLK_Msk 0x7F000000UL
/* BTSS_FWONLY.BT_AGCRAM1AD */
#define BTSS_FWONLY_BT_AGCRAM1AD_BT_AGCRAM1AD_Pos 0UL
#define BTSS_FWONLY_BT_AGCRAM1AD_BT_AGCRAM1AD_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BT_AGCRAM1BO */
#define BTSS_FWONLY_BT_AGCRAM1BO_BT_AGCRAM1BO_Pos 0UL
#define BTSS_FWONLY_BT_AGCRAM1BO_BT_AGCRAM1BO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BT_AGCRAM1D */
#define BTSS_FWONLY_BT_AGCRAM1D_BT_AGCRAM1D_Pos 0UL
#define BTSS_FWONLY_BT_AGCRAM1D_BT_AGCRAM1D_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.RXRFRASIG */
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_STAT_CLR_Pos 0UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_STAT_CLR_Msk 0x1UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_ADJ_MINUS_Pos 1UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_ADJ_MINUS_Msk 0x3EUL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_ADJ_PLUS_Pos 6UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_ADJ_PLUS_Msk 0x7C0UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_CTRL_Pos 11UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_CTRL_Msk 0x3800UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_DLY_SEL_Pos 14UL
#define BTSS_FWONLY_RXRFRASIG_RXRFRASIG_RF_RX_RA_DLY_SEL_Msk 0xC000UL
/* BTSS_FWONLY.MODEMSPARE1_0 */
#define BTSS_FWONLY_MODEMSPARE1_0_MODEMSPARE1_0_MODEMSPARELOW_Pos 0UL
#define BTSS_FWONLY_MODEMSPARE1_0_MODEMSPARE1_0_MODEMSPARELOW_Msk 0xFFFFUL
#define BTSS_FWONLY_MODEMSPARE1_0_MODEMSPARE1_0_MODEMSPAREHIGH_Pos 16UL
#define BTSS_FWONLY_MODEMSPARE1_0_MODEMSPARE1_0_MODEMSPAREHIGH_Msk 0xFFFF0000UL
/* BTSS_FWONLY.SATDETTHRESH_SATDETTHRESH1 */
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1THRESH_Pos 0UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1THRESH_Msk 0x3FUL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1BYPASS_Pos 6UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1BYPASS_Msk 0x40UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1FORCEON_Pos 7UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET1FORCEON_Msk 0x80UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_CLIPRSSI_Pos 8UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_CLIPRSSI_Msk 0x7F00UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_BACKOFF6DB_Pos 15UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_BACKOFF6DB_Msk 0x8000UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET2THRESH_Pos 16UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET2THRESH_Msk 0x3F0000UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET2FORCEON_Pos 23UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDET2FORCEON_Msk 0x800000UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDETSEL_Pos 29UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDETSEL_Msk 0x60000000UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDETEN_Pos 31UL
#define BTSS_FWONLY_SATDETTHRESH_SATDETTHRESH1_SATDETTHRESH_SATDETTHRESH1_SATDETEN_Msk 0x80000000UL
/* BTSS_FWONLY.TXDIRECTMODFREQADJ0 */
#define BTSS_FWONLY_TXDIRECTMODFREQADJ0_TXDIRECTMODFREQADJ0_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODFREQADJ0_TXDIRECTMODFREQADJ0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.TXDIRECTMODFREQADJ2_1 */
#define BTSS_FWONLY_TXDIRECTMODFREQADJ2_1_TXDIRECTMODFREQADJ2_1_TXDIRMOD_FREQDEVADJ_LE2_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODFREQADJ2_1_TXDIRECTMODFREQADJ2_1_TXDIRMOD_FREQDEVADJ_LE2_Msk 0x3FFFUL
#define BTSS_FWONLY_TXDIRECTMODFREQADJ2_1_TXDIRECTMODFREQADJ2_1_TXDIRMOD_FREQDEVADJ_BLE_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODFREQADJ2_1_TXDIRECTMODFREQADJ2_1_TXDIRMOD_FREQDEVADJ_BLE_Msk 0x3FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODSET0BIQUAD2DEN2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_SET0BIQUAD2DEN1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_SET0BIQUAD2DEN1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_TXCLKSEL_Pos 15UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_TXCLKSEL_Msk 0x8000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_SET0BIQUAD2DEN2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_SET0BIQUAD2DEN2_Msk 0x7FFF0000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_PREMPH_EN_Pos 31UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRECTMODSET0BIQUAD2DEN2_1_TXDIRMOD_PREMPH_EN_Msk 0x80000000UL
/* BTSS_FWONLY.TXDIRECTMODSET0BIQUAD2NUM2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_SET0BIQUAD2NUM1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_SET0BIQUAD2NUM1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_ENDS_Pos 15UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_ENDS_Msk 0x8000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_SET0BIQUAD2NUM2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_SET0BIQUAD2NUM2_Msk 0x7FFF0000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_DATA_NEG_Pos 31UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRECTMODSET0BIQUAD2NUM2_1_TXDIRMOD_DATA_NEG_Msk 0x80000000UL
/* BTSS_FWONLY.TXDIRECTMODSET0BIQUAD1DEN2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_SET0BIQUAD1DEN1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_SET0BIQUAD1DEN1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_CLKGENSEL_Pos 15UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_CLKGENSEL_Msk 0x8000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_SET0BIQUAD1DEN2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_SET0BIQUAD1DEN2_Msk 0x7FFF0000UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_BYPINTERP3_Pos 31UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRECTMODSET0BIQUAD1DEN2_1_TXDIRMOD_BYPINTERP3_Msk 0x80000000UL
/* BTSS_FWONLY.TXDIRECTMODSET0BIQUAD1NUM2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRMOD_SET0BIQUAD1NUM1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRMOD_SET0BIQUAD1NUM1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRMOD_SET0BIQUAD1NUM2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRECTMODSET0BIQUAD1NUM2_1_TXDIRMOD_SET0BIQUAD1NUM2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODSET1BIQUAD2DEN2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRMOD_SET1BIQUAD2DEN1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRMOD_SET1BIQUAD2DEN1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRMOD_SET1BIQUAD2DEN2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRECTMODSET1BIQUAD2DEN2_1_TXDIRMOD_SET1BIQUAD2DEN2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODSET1BIQUAD2NUM2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRMOD_SET1BIQUAD2NUM1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRMOD_SET1BIQUAD2NUM1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRMOD_SET1BIQUAD2NUM2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRECTMODSET1BIQUAD2NUM2_1_TXDIRMOD_SET1BIQUAD2NUM2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODSET1BIQUAD1DEN2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRMOD_SET1BIQUAD1DEN1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRMOD_SET1BIQUAD1DEN1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRMOD_SET1BIQUAD1DEN2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRECTMODSET1BIQUAD1DEN2_1_TXDIRMOD_SET1BIQUAD1DEN2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.TXDIRECTMODSET1BIQUAD1NUM2_1 */
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRMOD_SET1BIQUAD1NUM1_Pos 0UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRMOD_SET1BIQUAD1NUM1_Msk 0x7FFFUL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRMOD_SET1BIQUAD1NUM2_Pos 16UL
#define BTSS_FWONLY_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRECTMODSET1BIQUAD1NUM2_1_TXDIRMOD_SET1BIQUAD1NUM2_Msk 0x7FFF0000UL
/* BTSS_FWONLY.AOAESTTXANTOFFSET_AOAESTEN */
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_INVINPUT_Pos 0UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_INVINPUT_Msk 0x1UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CRCSTARTOVRVAL_Pos 1UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CRCSTARTOVRVAL_Msk 0x2UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CRCSTARTOVR_Pos 2UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CRCSTARTOVR_Msk 0x4UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_BUFIQDUMPENOVRVAL_Pos 3UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_BUFIQDUMPENOVRVAL_Msk 0x8UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_BUFIQDUMPENOVR_Pos 4UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_BUFIQDUMPENOVR_Msk 0x10UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENOVRVAL_Pos 5UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENOVRVAL_Msk 0x20UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENOVR_Pos 6UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENOVR_Msk 0x40UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_RX_ST_OVRVAL_Pos 7UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_RX_ST_OVRVAL_Msk 0x80UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_RX_ST_OVR_Pos 8UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_RX_ST_OVR_Msk 0x100UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAENOVR_Pos 9UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAENOVR_Msk 0x200UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAENFLIP_Pos 10UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAENFLIP_Msk 0x400UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_USESYNCDONE_Pos 11UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_USESYNCDONE_Msk 0x800UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CIRCBUFEN_Pos 12UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_CIRCBUFEN_Msk 0x1000UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAEN_Pos 13UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAEN_Msk 0x2000UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENFLIP_Pos 14UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_AOAANTSWENFLIP_Msk 0x4000UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_TXAOAEN_Pos 15UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_TXAOAEN_Msk 0x8000UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_ANTSWITCHINGTIMEOFFSET_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTTXANTOFFSET_AOAESTEN_AOAESTTXANTOFFSET_AOAESTEN_PARAMS_IN_ANTSWITCHINGTIMEOFFSET_VALUE_Msk 0xFFFF0000UL
/* BTSS_FWONLY.AOAESTMEMWROFFSET_AOAESTSYNCDELAY */
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_SYNCDELAY_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_SYNCDELAY_VALUE_Msk 0x1FUL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_CNTBEFORESYNCH_VALUE_Pos 5UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_CNTBEFORESYNCH_VALUE_Msk 0xFFE0UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_MEMWRSTARTOFFSET_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_MEMWRSTARTOFFSET_VALUE_Msk 0xFF0000UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_MEMWRSTARTOFFSET1_VALUE_Pos 24UL
#define BTSS_FWONLY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_AOAESTMEMWROFFSET_AOAESTSYNCDELAY_PARAMS_IN_MEMWRSTARTOFFSET1_VALUE_Msk 0xFF000000UL
/* BTSS_FWONLY.AOAESTDELAYDSRATE_AOAESTRDADDR */
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_CIRCBUFRBINDEX_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_CIRCBUFRBINDEX_VALUE_Msk 0xFFFUL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_CIRCBUFRBEN_Pos 12UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_CIRCBUFRBEN_Msk 0x1000UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_DSRATE_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_DSRATE_VALUE_Msk 0x3F0000UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_GLOBALSTARTDELAY_VALUE_Pos 22UL
#define BTSS_FWONLY_AOAESTDELAYDSRATE_AOAESTRDADDR_AOAESTDELAYDSRATE_AOAESTRDADDR_PARAMS_IN_GLOBALSTARTDELAY_VALUE_Msk 0xFFC00000UL
/* BTSS_FWONLY.AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1 */
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_DSRATE1_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_DSRATE1_VALUE_Msk 0x3FUL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOASETHPMODEEN_Pos 6UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOASETHPMODEEN_Msk 0x40UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQEN_Pos 7UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQEN_Msk 0x80UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQRIGHTSHIFT_IORMAG_Pos 8UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQRIGHTSHIFT_IORMAG_Msk 0x700UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQRIGHTSHIFT_QORANG_Pos 11UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_AOA8BIQRIGHTSHIFT_QORANG_Msk 0x3800UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_RXSUPPOVRCRC_Pos 14UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_PARAMS_IN_RXSUPPOVRCRC_Msk 0x4000UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_DATA_OUT_IQSAMPLELENGTH_Pos 16UL
#define BTSS_FWONLY_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_AOAESTIQSAMPLELENGTH_AOAEST8BIQENDSRATE1_DATA_OUT_IQSAMPLELENGTH_Msk 0x7FF0000UL
/* BTSS_FWONLY.AOAESTRXSUPP_AOAESTTXSUPP */
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSUPPTIMEOVRVAL_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSUPPTIMEOVRVAL_VALUE_Msk 0x1FUL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXFRAMETYPEOVRVAL_VALUE_Pos 5UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXFRAMETYPEOVRVAL_VALUE_Msk 0x60UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSPOVRVAL_Pos 7UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSPOVRVAL_Msk 0x80UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSUPPOVR_Pos 8UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXSUPPOVR_Msk 0x100UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXANTSWITCHDUROVRVAL_VALUE_Pos 9UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXANTSWITCHDUROVRVAL_VALUE_Msk 0x3E00UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXANTSWITCHDUROVR_Pos 14UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXANTSWITCHDUROVR_Msk 0x4000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXLASTLUTPATOVR_Pos 15UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_TXLASTLUTPATOVR_Msk 0x8000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSUPPTIMEOVRVAL_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSUPPTIMEOVRVAL_VALUE_Msk 0x1F0000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXFRAMETYPEOVRVAL_VALUE_Pos 21UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXFRAMETYPEOVRVAL_VALUE_Msk 0x600000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSPOVRVAL_Pos 23UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSPOVRVAL_Msk 0x800000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSUPPOVR_Pos 24UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXSUPPOVR_Msk 0x1000000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXANTSWITCHDUROVRVAL_VALUE_Pos 25UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXANTSWITCHDUROVRVAL_VALUE_Msk 0x3E000000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXANTSWITCHDUROVR_Pos 30UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXANTSWITCHDUROVR_Msk 0x40000000UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXLASTLUTPATOVR_Pos 31UL
#define BTSS_FWONLY_AOAESTRXSUPP_AOAESTTXSUPP_AOAESTRXSUPP_AOAESTTXSUPP_PARAMS_IN_RXLASTLUTPATOVR_Msk 0x80000000UL
/* BTSS_FWONLY.AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL */
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_EN_Pos 0UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_EN_Msk 0x1UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_RADDR_OVR_Pos 1UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_RADDR_OVR_Msk 0x2UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_8B_MODE_Pos 2UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_8B_MODE_Msk 0x4UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_FLOW_DMA_EN_Pos 3UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_FLOW_DMA_EN_Msk 0x8UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_RADDR_OVR_VAL_Pos 4UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DMA_AOA_RADDR_OVR_VAL_Msk 0x7FF0UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_RESET_RADDR_Pos 15UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_RESET_RADDR_Msk 0x8000UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_RX_ST_DELAY_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_RX_ST_DELAY_VALUE_Msk 0x3F0000UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DSOFFSET6MHZ1_VALUE_Pos 22UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DSOFFSET6MHZ1_VALUE_Msk 0x7C00000UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DSOFFSET6MHZ_VALUE_Pos 27UL
#define BTSS_FWONLY_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_AOAESTRXSTDELAYDSOFFSET_AOAESTDMACTRL_PARAMS_IN_DSOFFSET6MHZ_VALUE_Msk 0xF8000000UL
/* BTSS_FWONLY.AOAESTSWRAMRBK_AOAESTANTRBKRO */
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_ANTSWITCHCTRL_VALUE_RBK_Pos 0UL
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_ANTSWITCHCTRL_VALUE_RBK_Msk 0xFFUL
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOASWRAMADTX_RBK_Pos 16UL
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOASWRAMADTX_RBK_Msk 0x7F0000UL
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOASWRAMADRX_RBK_Pos 24UL
#define BTSS_FWONLY_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOAESTSWRAMRBK_AOAESTANTRBKRO_AOASWRAMADRX_RBK_Msk 0x7F000000UL
/* BTSS_FWONLY.AOAESTANTLASTLUT_AOAESTCLKFORCE */
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_RST_OVR_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_RST_OVR_VALUE_Msk 0x1UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_RST_OVR_Pos 1UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_RST_OVR_Msk 0x2UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_CLK_FORCE_Pos 2UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_CLK_FORCE_Msk 0x4UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_SWOFFSET12MHZ_VALUE_Pos 3UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_SWOFFSET12MHZ_VALUE_Msk 0x8UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_DSOFFSET12MHZ_VALUE_Pos 4UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_DSOFFSET12MHZ_VALUE_Msk 0x10UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_USECRCDONE_Pos 5UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_USECRCDONE_Msk 0x20UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRLVALIDOVR_Pos 6UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRLVALIDOVR_Msk 0x40UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRLVALIDOVRVAL_Pos 7UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRLVALIDOVRVAL_Msk 0x80UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEOVRVAL_Pos 8UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEOVRVAL_Msk 0xFF00UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_LASTLUTPAT_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_PARAMS_IN_LASTLUTPAT_VALUE_Msk 0x7F0000UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEOVR_Pos 23UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEOVR_Msk 0x800000UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEVALID0_Pos 24UL
#define BTSS_FWONLY_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOAESTANTLASTLUT_AOAESTCLKFORCE_AOA_ANTSWITCHCTRL_VALUEVALID0_Msk 0xFF000000UL
/* BTSS_FWONLY.AOAESTQOUT_AOAESTIOUTRO */
#define BTSS_FWONLY_AOAESTQOUT_AOAESTIOUTRO_AOAESTQOUT_AOAESTIOUTRO_DATA_OUT_IORMAGOUT_VALUE_Pos 0UL
#define BTSS_FWONLY_AOAESTQOUT_AOAESTIOUTRO_AOAESTQOUT_AOAESTIOUTRO_DATA_OUT_IORMAGOUT_VALUE_Msk 0x3FFFUL
#define BTSS_FWONLY_AOAESTQOUT_AOAESTIOUTRO_AOAESTQOUT_AOAESTIOUTRO_DATA_OUT_QORANGOUT_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTQOUT_AOAESTIOUTRO_AOAESTQOUT_AOAESTIOUTRO_DATA_OUT_QORANGOUT_VALUE_Msk 0x3FFF0000UL
/* BTSS_FWONLY.AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO */
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_ANTSWITCHCTRLVALID_Pos 4UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_ANTSWITCHCTRLVALID_Msk 0x10UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOA_DFE_LENGTH_Pos 5UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOA_DFE_LENGTH_Msk 0x1FE0UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_CIRBUFENDPTROUT_VALUE_Pos 16UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_CIRBUFENDPTROUT_VALUE_Msk 0xFFF0000UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_PART0DONE_Pos 28UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_PART0DONE_Msk 0x10000000UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_PART0DONEA_Pos 29UL
#define BTSS_FWONLY_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_AOAESTCIRBUFENDPTR_AOAESTANTCTRLVALIDRO_DATA_OUT_PART0DONEA_Msk 0x20000000UL
/* BTSS_FWONLY.AOAIQDATARAMOFFSET */
#define BTSS_FWONLY_AOAIQDATARAMOFFSET_AOAIQDATARAMOFFSET_Pos 0UL
#define BTSS_FWONLY_AOAIQDATARAMOFFSET_AOAIQDATARAMOFFSET_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.AOAESTDMADATARO */
#define BTSS_FWONLY_AOAESTDMADATARO_AOAESTDMADATARO_Pos 0UL
#define BTSS_FWONLY_AOAESTDMADATARO_AOAESTDMADATARO_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG0 */
#define BTSS_FWONLY_AOASWREG0_AOASWREG0_Pos     0UL
#define BTSS_FWONLY_AOASWREG0_AOASWREG0_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG1 */
#define BTSS_FWONLY_AOASWREG1_AOASWREG1_Pos     0UL
#define BTSS_FWONLY_AOASWREG1_AOASWREG1_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG2 */
#define BTSS_FWONLY_AOASWREG2_AOASWREG2_Pos     0UL
#define BTSS_FWONLY_AOASWREG2_AOASWREG2_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG3 */
#define BTSS_FWONLY_AOASWREG3_AOASWREG3_Pos     0UL
#define BTSS_FWONLY_AOASWREG3_AOASWREG3_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG4 */
#define BTSS_FWONLY_AOASWREG4_AOASWREG4_Pos     0UL
#define BTSS_FWONLY_AOASWREG4_AOASWREG4_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG5 */
#define BTSS_FWONLY_AOASWREG5_AOASWREG5_Pos     0UL
#define BTSS_FWONLY_AOASWREG5_AOASWREG5_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG6 */
#define BTSS_FWONLY_AOASWREG6_AOASWREG6_Pos     0UL
#define BTSS_FWONLY_AOASWREG6_AOASWREG6_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG7 */
#define BTSS_FWONLY_AOASWREG7_AOASWREG7_Pos     0UL
#define BTSS_FWONLY_AOASWREG7_AOASWREG7_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG8 */
#define BTSS_FWONLY_AOASWREG8_AOASWREG8_Pos     0UL
#define BTSS_FWONLY_AOASWREG8_AOASWREG8_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG9 */
#define BTSS_FWONLY_AOASWREG9_AOASWREG9_Pos     0UL
#define BTSS_FWONLY_AOASWREG9_AOASWREG9_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG10 */
#define BTSS_FWONLY_AOASWREG10_AOASWREG10_Pos   0UL
#define BTSS_FWONLY_AOASWREG10_AOASWREG10_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG11 */
#define BTSS_FWONLY_AOASWREG11_AOASWREG11_Pos   0UL
#define BTSS_FWONLY_AOASWREG11_AOASWREG11_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG12 */
#define BTSS_FWONLY_AOASWREG12_AOASWREG12_Pos   0UL
#define BTSS_FWONLY_AOASWREG12_AOASWREG12_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG13 */
#define BTSS_FWONLY_AOASWREG13_AOASWREG13_Pos   0UL
#define BTSS_FWONLY_AOASWREG13_AOASWREG13_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG14 */
#define BTSS_FWONLY_AOASWREG14_AOASWREG14_Pos   0UL
#define BTSS_FWONLY_AOASWREG14_AOASWREG14_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG15 */
#define BTSS_FWONLY_AOASWREG15_AOASWREG15_Pos   0UL
#define BTSS_FWONLY_AOASWREG15_AOASWREG15_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG16 */
#define BTSS_FWONLY_AOASWREG16_AOASWREG16_Pos   0UL
#define BTSS_FWONLY_AOASWREG16_AOASWREG16_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG17 */
#define BTSS_FWONLY_AOASWREG17_AOASWREG17_Pos   0UL
#define BTSS_FWONLY_AOASWREG17_AOASWREG17_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG18 */
#define BTSS_FWONLY_AOASWREG18_AOASWREG18_Pos   0UL
#define BTSS_FWONLY_AOASWREG18_AOASWREG18_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWREG19 */
#define BTSS_FWONLY_AOASWREG19_AOASWREG19_Pos   0UL
#define BTSS_FWONLY_AOASWREG19_AOASWREG19_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWRAMAD */
#define BTSS_FWONLY_AOASWRAMAD_AOASWRAMAD_Pos   0UL
#define BTSS_FWONLY_AOASWRAMAD_AOASWRAMAD_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.AOASWRAMD */
#define BTSS_FWONLY_AOASWRAMD_AOASWRAMD_Pos     0UL
#define BTSS_FWONLY_AOASWRAMD_AOASWRAMD_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.DATARAMTMPBUFCTRL */
#define BTSS_FWONLY_DATARAMTMPBUFCTRL_DATARAMTMPBUFCTRL_TMP_BUF_OVERFLOW_Pos 0UL
#define BTSS_FWONLY_DATARAMTMPBUFCTRL_DATARAMTMPBUFCTRL_TMP_BUF_OVERFLOW_Msk 0x1UL
#define BTSS_FWONLY_DATARAMTMPBUFCTRL_DATARAMTMPBUFCTRL_TMP_BUF_OVERFLOW_CLR_Pos 1UL
#define BTSS_FWONLY_DATARAMTMPBUFCTRL_DATARAMTMPBUFCTRL_TMP_BUF_OVERFLOW_CLR_Msk 0x2UL
/* BTSS_FWONLY.TX_ST_EXTTD */
#define BTSS_FWONLY_TX_ST_EXTTD_TX_ST_EXTTD_TX_ST_EXTTD_Pos 0UL
#define BTSS_FWONLY_TX_ST_EXTTD_TX_ST_EXTTD_TX_ST_EXTTD_Msk 0xFFUL
#define BTSS_FWONLY_TX_ST_EXTTD_TX_ST_EXTTD_TX_ST_EXTTD_EN_Pos 15UL
#define BTSS_FWONLY_TX_ST_EXTTD_TX_ST_EXTTD_TX_ST_EXTTD_EN_Msk 0x8000UL
/* BTSS_FWONLY.FREQDEVADJ1 */
#define BTSS_FWONLY_FREQDEVADJ1_FREQDEVADJ1_FREQDEVADJFACTOR_Pos 0UL
#define BTSS_FWONLY_FREQDEVADJ1_FREQDEVADJ1_FREQDEVADJFACTOR_Msk 0xFFFFUL
#define BTSS_FWONLY_FREQDEVADJ1_FREQDEVADJ1_FREQDEVADJ_BYP_Pos 16UL
#define BTSS_FWONLY_FREQDEVADJ1_FREQDEVADJ1_FREQDEVADJ_BYP_Msk 0x10000UL
/* BTSS_FWONLY.FREQDEVADJ2 */
#define BTSS_FWONLY_FREQDEVADJ2_FREQDEVADJ2_Pos 0UL
#define BTSS_FWONLY_FREQDEVADJ2_FREQDEVADJ2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.AOAIQDATARAMLIMIT */
#define BTSS_FWONLY_AOAIQDATARAMLIMIT_AOAIQDATARAMLIMIT_Pos 0UL
#define BTSS_FWONLY_AOAIQDATARAMLIMIT_AOAIQDATARAMLIMIT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PADRVGCGFSK_0 */
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN1_GFSK_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN1_GFSK_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN2_GFSK_5_0_Pos 8UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN2_GFSK_5_0_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN3_GFSK_5_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN3_GFSK_5_0_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN4_GFSK_5_0_Pos 24UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_0_BTRF_PADRVGCGFSK_0_PA_DRV_GC_BIN4_GFSK_5_0_Msk 0x3F000000UL
/* BTSS_FWONLY.BTRF_PADRVGCGFSK_1 */
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN5_GFSK_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN5_GFSK_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN6_GFSK_5_0_Pos 8UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN6_GFSK_5_0_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN7_GFSK_5_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN7_GFSK_5_0_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN8_GFSK_5_0_Pos 24UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_1_BTRF_PADRVGCGFSK_1_PA_DRV_GC_BIN8_GFSK_5_0_Msk 0x3F000000UL
/* BTSS_FWONLY.BTRF_PADRVGCGFSK_2 */
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_BIN9_GFSK_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_BIN9_GFSK_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_RX_EN_Pos 8UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_RX_EN_Msk 0x100UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_LATCH_EN_Pos 12UL
#define BTSS_FWONLY_BTRF_PADRVGCGFSK_2_BTRF_PADRVGCGFSK_2_PA_DRV_GC_LATCH_EN_Msk 0x1000UL
/* BTSS_FWONLY.BTRF_PADRVGCEDR_0 */
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN1_EDR_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN1_EDR_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN2_EDR_5_0_Pos 8UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN2_EDR_5_0_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN3_EDR_5_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN3_EDR_5_0_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN4_EDR_5_0_Pos 24UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_0_BTRF_PADRVGCEDR_0_PA_DRV_GC_BIN4_EDR_5_0_Msk 0x3F000000UL
/* BTSS_FWONLY.BTRF_PADRVGCEDR_1 */
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN5_EDR_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN5_EDR_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN6_EDR_5_0_Pos 8UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN6_EDR_5_0_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN7_EDR_5_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN7_EDR_5_0_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN8_EDR_5_0_Pos 24UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_1_BTRF_PADRVGCEDR_1_PA_DRV_GC_BIN8_EDR_5_0_Msk 0x3F000000UL
/* BTSS_FWONLY.BTRF_PADRVGCEDR_2 */
#define BTSS_FWONLY_BTRF_PADRVGCEDR_2_BTRF_PADRVGCEDR_2_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCEDR_2_BTRF_PADRVGCEDR_2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_REG1F */
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_CALVAR_3_0_Pos 0UL
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_CALVAR_3_0_Msk 0xFUL
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_RC_1_0_Pos 4UL
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_RC_1_0_Msk 0x30UL
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_CAL_FORCE_CAPS_Pos 6UL
#define BTSS_FWONLY_BTRF_REG1F_BTRF_REG1F_I_BT_J_VCO_CAL_FORCE_CAPS_Msk 0x40UL
/* BTSS_FWONLY.BTRF_REGD3 */
#define BTSS_FWONLY_BTRF_REGD3_BTRF_REGD3_RMA_BIN1_13_0_Pos 0UL
#define BTSS_FWONLY_BTRF_REGD3_BTRF_REGD3_RMA_BIN1_13_0_Msk 0x3FFFUL
#define BTSS_FWONLY_BTRF_REGD3_BTRF_REGD3_RMA_BIN2_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_REGD3_BTRF_REGD3_RMA_BIN2_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_REGD7 */
#define BTSS_FWONLY_BTRF_REGD7_BTRF_REGD7_RMA_BIN3_13_0_Pos 0UL
#define BTSS_FWONLY_BTRF_REGD7_BTRF_REGD7_RMA_BIN3_13_0_Msk 0x3FFFUL
#define BTSS_FWONLY_BTRF_REGD7_BTRF_REGD7_RMA_BIN4_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_REGD7_BTRF_REGD7_RMA_BIN4_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_REGDC */
#define BTSS_FWONLY_BTRF_REGDC_BTRF_REGDC_Pos   0UL
#define BTSS_FWONLY_BTRF_REGDC_BTRF_REGDC_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_XTALBBGATE */
#define BTSS_FWONLY_BTRF_XTALBBGATE_BTRF_XTALBBGATE_Pos 0UL
#define BTSS_FWONLY_BTRF_XTALBBGATE_BTRF_XTALBBGATE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PLLCRYSTALTRIM */
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_I_BT_J_PLL_CRYSTAL_TRIM_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_I_BT_J_PLL_CRYSTAL_TRIM_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_PLL_CRYSTAL_TRIM_OVR_Pos 15UL
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_PLL_CRYSTAL_TRIM_OVR_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_PLL_CRYSTAL_TRIM_OVRVAL_8_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PLLCRYSTALTRIM_BTRF_PLLCRYSTALTRIM_PLL_CRYSTAL_TRIM_OVRVAL_8_0_Msk 0x1FF0000UL
/* BTSS_FWONLY.BTRF_PADRVMXTUNE_GFSK_EDR */
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN1_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN1_Msk 0x7UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN2_Pos 3UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN2_Msk 0x38UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN3_Pos 6UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN3_Msk 0x1C0UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN4_Pos 9UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN4_Msk 0xE00UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN5_Pos 12UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_EDR_BIN5_Msk 0x7000UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN1_Pos 15UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN1_Msk 0x38000UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN2_Pos 18UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN2_Msk 0x1C0000UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN3_Pos 21UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN3_Msk 0xE00000UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN4_Pos 24UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN4_Msk 0x7000000UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN5_Pos 27UL
#define BTSS_FWONLY_BTRF_PADRVMXTUNE_GFSK_EDR_BTRF_PADRVMXTUNE_GFSK_EDR_I_BT_TX_MX_TUNE_GFSK_BIN5_Msk 0x38000000UL
/* BTSS_FWONLY.BTRF_DYN_PA2TRIM_GFSK */
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_TX_BACKUP_REG_GFSK_7_0_Pos 0UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_TX_BACKUP_REG_GFSK_7_0_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_ITRIM_PA2_GFSK_7_0_Pos 8UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_ITRIM_PA2_GFSK_7_0_Msk 0xFF00UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_I_BT_J_PA2_VBCTRIM_GFSK_Pos 16UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_I_BT_J_PA2_VBCTRIM_GFSK_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_I_BT_J_PA2_VBCTRIMP_GFSK_Pos 20UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_GFSK_BTRF_DYN_PA2TRIM_GFSK_I_BT_J_PA2_VBCTRIMP_GFSK_Msk 0xF00000UL
/* BTSS_FWONLY.BTRF_DYN_PA2TRIM_EDR */
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_TX_BACKUP_REG_EDR_7_0_Pos 0UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_TX_BACKUP_REG_EDR_7_0_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_ITRIM_PA2_EDR_7_0_Pos 8UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_ITRIM_PA2_EDR_7_0_Msk 0xFF00UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_I_BT_J_PA2_VBCTRIM_EDR_Pos 16UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_I_BT_J_PA2_VBCTRIM_EDR_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_I_BT_J_PA2_VBCTRIMP_EDR_Pos 20UL
#define BTSS_FWONLY_BTRF_DYN_PA2TRIM_EDR_BTRF_DYN_PA2TRIM_EDR_I_BT_J_PA2_VBCTRIMP_EDR_Msk 0xF00000UL
/* BTSS_FWONLY.BTRF_RXFILADCMODE */
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_PIF_ADCMODE_1_0_Pos 0UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_PIF_ADCMODE_1_0_Msk 0x3UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_AUX_ADCMODE_1_0_Pos 2UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_AUX_ADCMODE_1_0_Msk 0xCUL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_NIF_ADCMODE_1_0_Pos 4UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_NIF_ADCMODE_1_0_Msk 0x30UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_ADCDCMODEENOVRVAL_Pos 6UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_ADCDCMODEENOVRVAL_Msk 0x40UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_ADCDCMODEENOVR_Pos 7UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_ADCDCMODEENOVR_Msk 0x80UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_ADC_MODE_OVRVAL_1_0_Pos 8UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_ADC_MODE_OVRVAL_1_0_Msk 0x300UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_ADC_MODE_OVR_Pos 10UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_ADC_MODE_OVR_Msk 0x400UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RSHUNT_Pos 12UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RSHUNT_Msk 0x7000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_GM_MATCH_ENABLE_Pos 15UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_GM_MATCH_ENABLE_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_ADC_IF_OVRVAL_Pos 16UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_ADC_IF_OVRVAL_Msk 0x30000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_FILTER_IF_OVRVAL_Pos 18UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_FILTER_IF_OVRVAL_Msk 0xC0000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_ADC_IF_OVR_Pos 20UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_ADC_IF_OVR_Msk 0x100000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_FILTER_IF_OVR_Pos 21UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_RX_FILTER_IF_OVR_Msk 0x200000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_PIF_FIL_MODE_1_0_Pos 22UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_PIF_FIL_MODE_1_0_Msk 0xC00000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_SATDET_FIL_MODE_1_0_Pos 24UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_SATDET_FIL_MODE_1_0_Msk 0x3000000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_NIF_FIL_MODE_1_0_Pos 26UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_BT_NIF_FIL_MODE_1_0_Msk 0xC000000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_FIL_MODE_OVRVAL_Pos 28UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_FIL_MODE_OVRVAL_Msk 0x30000000UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_FIL_MODE_OVR_Pos 30UL
#define BTSS_FWONLY_BTRF_RXFILADCMODE_BTRF_RXFILADCMODE_I_BT_J_FIL_MODE_OVR_Msk 0x40000000UL
/* BTSS_FWONLY.BTRF_TXFILMODEOVR */
#define BTSS_FWONLY_BTRF_TXFILMODEOVR_BTRF_TXFILMODEOVR_I_BT_J_TX_LPF_MODE_OVRVAL_Pos 0UL
#define BTSS_FWONLY_BTRF_TXFILMODEOVR_BTRF_TXFILMODEOVR_I_BT_J_TX_LPF_MODE_OVRVAL_Msk 0x3UL
#define BTSS_FWONLY_BTRF_TXFILMODEOVR_BTRF_TXFILMODEOVR_I_BT_J_TX_LPF_MODE_OVR_Pos 2UL
#define BTSS_FWONLY_BTRF_TXFILMODEOVR_BTRF_TXFILMODEOVR_I_BT_J_TX_LPF_MODE_OVR_Msk 0x4UL
/* BTSS_FWONLY.BTRF_VCOCTRL */
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ENABLECAL_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ENABLECAL_Msk 0x1UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FASTSWITCH_Pos 1UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FASTSWITCH_Msk 0x6UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FOURTHMESEN_Pos 3UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FOURTHMESEN_Msk 0x8UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ROUNDLSB_Pos 4UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ROUNDLSB_Msk 0x30UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FIXMSB_Pos 6UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FIXMSB_Msk 0xC0UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FORCE_VCTRL_OVR_Pos 8UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FORCE_VCTRL_OVR_Msk 0x100UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FORCE_VCTRL_OVRVAL_Pos 9UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FORCE_VCTRL_OVRVAL_Msk 0x200UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FAST_SETTLE_OVR_Pos 10UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FAST_SETTLE_OVR_Msk 0x400UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FAST_SETTLE_OVRVAL_Pos 11UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_VCOCAL_FAST_SETTLE_OVRVAL_Msk 0x800UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ERRORTHRES_5_0_Pos 16UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_ERRORTHRES_5_0_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_UPDATESEL_1_0_Pos 22UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_UPDATESEL_1_0_Msk 0xC00000UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FREQRESOLUTION_1_0_Pos 24UL
#define BTSS_FWONLY_BTRF_VCOCTRL_BTRF_VCOCTRL_FREQRESOLUTION_1_0_Msk 0x3000000UL
/* BTSS_FWONLY.BTRF_DELAYSTARTWARM_COLD */
#define BTSS_FWONLY_BTRF_DELAYSTARTWARM_COLD_BTRF_DELAYSTARTWARM_COLD_DELAYSTARTCOLD_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_DELAYSTARTWARM_COLD_BTRF_DELAYSTARTWARM_COLD_DELAYSTARTCOLD_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_DELAYSTARTWARM_COLD_BTRF_DELAYSTARTWARM_COLD_DELAYSTARTWARM_10_0_Pos 16UL
#define BTSS_FWONLY_BTRF_DELAYSTARTWARM_COLD_BTRF_DELAYSTARTWARM_COLD_DELAYSTARTWARM_10_0_Msk 0x7FF0000UL
/* BTSS_FWONLY.BTRF_DELAYEND_PAUSECNT */
#define BTSS_FWONLY_BTRF_DELAYEND_PAUSECNT_BTRF_DELAYEND_PAUSECNT_PAUSECNT_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_DELAYEND_PAUSECNT_BTRF_DELAYEND_PAUSECNT_PAUSECNT_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_DELAYEND_PAUSECNT_BTRF_DELAYEND_PAUSECNT_DELAYEND_8_0_Pos 16UL
#define BTSS_FWONLY_BTRF_DELAYEND_PAUSECNT_BTRF_DELAYEND_PAUSECNT_DELAYEND_8_0_Msk 0x1FF0000UL
/* BTSS_FWONLY.BTRF_DELTAPLLVAL_XTALCOUNT */
#define BTSS_FWONLY_BTRF_DELTAPLLVAL_XTALCOUNT_BTRF_DELTAPLLVAL_XTALCOUNT_XTALCOUNT_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_DELTAPLLVAL_XTALCOUNT_BTRF_DELTAPLLVAL_XTALCOUNT_XTALCOUNT_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_DELTAPLLVAL_XTALCOUNT_BTRF_DELTAPLLVAL_XTALCOUNT_DELTAPLLVAL_9_0_Pos 16UL
#define BTSS_FWONLY_BTRF_DELTAPLLVAL_XTALCOUNT_BTRF_DELTAPLLVAL_XTALCOUNT_DELTAPLLVAL_9_0_Msk 0x3FF0000UL
/* BTSS_FWONLY.BTRF_TARGETCOUNTCENTER_BASE */
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_BTRF_TARGETCOUNTCENTER_BASE_TARGETCOUNTBASE_13_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_BTRF_TARGETCOUNTCENTER_BASE_TARGETCOUNTBASE_13_0_Msk 0x3FFFUL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_BTRF_TARGETCOUNTCENTER_BASE_TARGETCOUNTCENTER_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_BTRF_TARGETCOUNTCENTER_BASE_TARGETCOUNTCENTER_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_TARGETCOUNTCENTER_BASE_EDR */
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_EDR_BTRF_TARGETCOUNTCENTER_BASE_EDR_TARGETCOUNTBASE_EDR_7_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_EDR_BTRF_TARGETCOUNTCENTER_BASE_EDR_TARGETCOUNTBASE_EDR_7_0_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_EDR_BTRF_TARGETCOUNTCENTER_BASE_EDR_TARGETCOUNTCENTER_EDR_7_0_Pos 16UL
#define BTSS_FWONLY_BTRF_TARGETCOUNTCENTER_BASE_EDR_BTRF_TARGETCOUNTCENTER_BASE_EDR_TARGETCOUNTCENTER_EDR_7_0_Msk 0xFF0000UL
/* BTSS_FWONLY.BTRF_NORMCOUNTLEFT_RIGHT */
#define BTSS_FWONLY_BTRF_NORMCOUNTLEFT_RIGHT_BTRF_NORMCOUNTLEFT_RIGHT_NORMCOUNTRIGHT_9_0_Pos 0UL
#define BTSS_FWONLY_BTRF_NORMCOUNTLEFT_RIGHT_BTRF_NORMCOUNTLEFT_RIGHT_NORMCOUNTRIGHT_9_0_Msk 0x3FFUL
#define BTSS_FWONLY_BTRF_NORMCOUNTLEFT_RIGHT_BTRF_NORMCOUNTLEFT_RIGHT_NORMCOUNTLEFT_9_0_Pos 16UL
#define BTSS_FWONLY_BTRF_NORMCOUNTLEFT_RIGHT_BTRF_NORMCOUNTLEFT_RIGHT_NORMCOUNTLEFT_9_0_Msk 0x3FF0000UL
/* BTSS_FWONLY.BTRF_INITCAPTX */
#define BTSS_FWONLY_BTRF_INITCAPTX_BTRF_INITCAPTX_INITCAPATX_11_0_Pos 0UL
#define BTSS_FWONLY_BTRF_INITCAPTX_BTRF_INITCAPTX_INITCAPATX_11_0_Msk 0xFFFUL
#define BTSS_FWONLY_BTRF_INITCAPTX_BTRF_INITCAPTX_INITCAPBTX_11_0_Pos 16UL
#define BTSS_FWONLY_BTRF_INITCAPTX_BTRF_INITCAPTX_INITCAPBTX_11_0_Msk 0xFFF0000UL
/* BTSS_FWONLY.BTRF_INITCAPRX */
#define BTSS_FWONLY_BTRF_INITCAPRX_BTRF_INITCAPRX_INITCAPARX_11_0_Pos 0UL
#define BTSS_FWONLY_BTRF_INITCAPRX_BTRF_INITCAPRX_INITCAPARX_11_0_Msk 0xFFFUL
#define BTSS_FWONLY_BTRF_INITCAPRX_BTRF_INITCAPRX_INITCAPBRX_11_0_Pos 16UL
#define BTSS_FWONLY_BTRF_INITCAPRX_BTRF_INITCAPRX_INITCAPBRX_11_0_Msk 0xFFF0000UL
/* BTSS_FWONLY.BTRF_PMURCALPD */
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BTMISCDYN_J_BTPMU_EN_Pos 0UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BTMISCDYN_J_BTPMU_EN_Msk 0x1UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BTMISCDYN_J_XTAL_RCAL_PWRDN_Pos 1UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BTMISCDYN_J_XTAL_RCAL_PWRDN_Msk 0x2UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BT_MDR_LT_OVR_VAL_Pos 2UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BT_MDR_LT_OVR_VAL_Msk 0x4UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BT_MDR_LT_OVR_Pos 3UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_I_BT_MDR_LT_OVR_Msk 0x8UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_PWRDN_ADC_ATKVCOCALDONE_Pos 4UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_PWRDN_ADC_ATKVCOCALDONE_Msk 0x10UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_USEFREQBINFORRMA_Pos 5UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_USEFREQBINFORRMA_Msk 0x20UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_APPLYPWCTRLDIGIGAINTORMA_Pos 6UL
#define BTSS_FWONLY_BTRF_PMURCALPD_BTRF_PMURCALPD_APPLYPWCTRLDIGIGAINTORMA_Msk 0x40UL
/* BTSS_FWONLY.BTRF_KVCOMISCCTRL */
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_SAMPLEADCDATAOR_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_SAMPLEADCDATAOR_Msk 0x1UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DIVMULOR_Pos 1UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DIVMULOR_Msk 0x2UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DLPF_BWMODE_1_0_Pos 2UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DLPF_BWMODE_1_0_Msk 0xCUL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALDONE_Pos 4UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALDONE_Msk 0x10UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_WRSSITRIGOR_Pos 5UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_WRSSITRIGOR_Msk 0x20UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_WRSSIEN_Pos 6UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_WRSSIEN_Msk 0x40UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DLPF_FILTNEGATE_Pos 7UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_DLPF_FILTNEGATE_Msk 0x80UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALRBMODE_Pos 8UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALRBMODE_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCODELTAFREQ_Pos 12UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCODELTAFREQ_Msk 0x3000UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCODELTAFREQDIV_Pos 14UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCODELTAFREQDIV_Msk 0xC000UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_PLLVALOR_9_0_Pos 16UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_PLLVALOR_9_0_Msk 0x3FF0000UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_ADCINPUTMODEOR_3_0_Pos 26UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_ADCINPUTMODEOR_3_0_Msk 0x3C000000UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALENOVR_Pos 30UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALENOVR_Msk 0x40000000UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALENOVRVAL_Pos 31UL
#define BTSS_FWONLY_BTRF_KVCOMISCCTRL_BTRF_KVCOMISCCTRL_KVCOCALENOVRVAL_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART */
#define BTSS_FWONLY_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_DELAYKVCOSTART_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_DELAYKVCOSTART_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_DELAYKVCOCAL_10_0_Pos 11UL
#define BTSS_FWONLY_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_BTRF_KVCODELAYKVCOCAL_DELAYKVCOSTART_DELAYKVCOCAL_10_0_Msk 0x3FF800UL
/* BTSS_FWONLY.BTRF_KVCOICPCONVNOM_ICPCONVNOMOR */
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_ICPCONVNOMOR_12_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_ICPCONVNOMOR_12_0_Msk 0x1FFFUL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_ICPCONVNOM_13_0_Pos 13UL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_BTRF_KVCOICPCONVNOM_ICPCONVNOMOR_ICPCONVNOM_13_0_Msk 0x7FFE000UL
/* BTSS_FWONLY.BTRF_KVCOICPCONVNOMLE2_LE */
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMLE2_LE_BTRF_KVCOICPCONVNOMLE2_LE_ICPCONVNOM_LE_13_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMLE2_LE_BTRF_KVCOICPCONVNOMLE2_LE_ICPCONVNOM_LE_13_0_Msk 0x3FFFUL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMLE2_LE_BTRF_KVCOICPCONVNOMLE2_LE_ICPCONVNOM_LE2_13_0_Pos 14UL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMLE2_LE_BTRF_KVCOICPCONVNOMLE2_LE_ICPCONVNOM_LE2_13_0_Msk 0xFFFC000UL
/* BTSS_FWONLY.BTRF_KVCOICPCONVNOMZB */
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMZB_BTRF_KVCOICPCONVNOMZB_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOICPCONVNOMZB_BTRF_KVCOICPCONVNOMZB_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_KVCOICPADCCAL_ICPKVCOCAL */
#define BTSS_FWONLY_BTRF_KVCOICPADCCAL_ICPKVCOCAL_BTRF_KVCOICPADCCAL_ICPKVCOCAL_ICPKVCOCAL_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOICPADCCAL_ICPKVCOCAL_BTRF_KVCOICPADCCAL_ICPKVCOCAL_ICPKVCOCAL_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_KVCOICPADCCAL_ICPKVCOCAL_BTRF_KVCOICPADCCAL_ICPKVCOCAL_ICPADCCAL_10_0_Pos 11UL
#define BTSS_FWONLY_BTRF_KVCOICPADCCAL_ICPKVCOCAL_BTRF_KVCOICPADCCAL_ICPKVCOCAL_ICPADCCAL_10_0_Msk 0x3FF800UL
/* BTSS_FWONLY.BTRF_KVCOICPOR_ICPRXMODE */
#define BTSS_FWONLY_BTRF_KVCOICPOR_ICPRXMODE_BTRF_KVCOICPOR_ICPRXMODE_ICPRXMODE_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOICPOR_ICPRXMODE_BTRF_KVCOICPOR_ICPRXMODE_ICPRXMODE_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_KVCOICPOR_ICPRXMODE_BTRF_KVCOICPOR_ICPRXMODE_ICPOR_11_0_Pos 11UL
#define BTSS_FWONLY_BTRF_KVCOICPOR_ICPRXMODE_BTRF_KVCOICPOR_ICPRXMODE_ICPOR_11_0_Msk 0x7FF800UL
/* BTSS_FWONLY.BTRF_RUPA_RUPST */
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_RUPST_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_RUPST_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_I_BT_J_PA_GC_RAMP_EN_Pos 9UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_I_BT_J_PA_GC_RAMP_EN_Msk 0x200UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_I_BT_J_PA_GC_RAMP_DELTA_Pos 10UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_I_BT_J_PA_GC_RAMP_DELTA_Msk 0xC00UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_RUPA_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_RUPA_RUPST_BTRF_RUPA_RUPST_RUPA_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_RMA_RUPCTS_RDTS */
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RDTS_Pos 0UL
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RDTS_Msk 0x1FUL
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RUPCTS_Pos 8UL
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RUPCTS_Msk 0x1F00UL
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RMA_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_RMA_RUPCTS_RDTS_BTRF_RMA_RUPCTS_RDTS_RMA_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_RUTS_RUST */
#define BTSS_FWONLY_BTRF_RUTS_RUST_BTRF_RUTS_RUST_RUST_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_RUTS_RUST_BTRF_RUTS_RUST_RUST_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_RUTS_RUST_BTRF_RUTS_RUST_RUTS_Pos 16UL
#define BTSS_FWONLY_BTRF_RUTS_RUST_BTRF_RUTS_RUST_RUTS_Msk 0x1F0000UL
/* BTSS_FWONLY.BTRF_RDPA_RDPST */
#define BTSS_FWONLY_BTRF_RDPA_RDPST_BTRF_RDPA_RDPST_RDPST_11_0_Pos 0UL
#define BTSS_FWONLY_BTRF_RDPA_RDPST_BTRF_RDPA_RDPST_RDPST_11_0_Msk 0xFFFUL
#define BTSS_FWONLY_BTRF_RDPA_RDPST_BTRF_RDPA_RDPST_RDPA_13_0_Pos 16UL
#define BTSS_FWONLY_BTRF_RDPA_RDPST_BTRF_RDPA_RDPST_RDPA_13_0_Msk 0x3FFF0000UL
/* BTSS_FWONLY.BTRF_KVCOCALTSSIOR */
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_CALTSSIOR_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_CALTSSIOR_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_TSSIMESOR_1_0_Pos 15UL
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_TSSIMESOR_1_0_Msk 0x18000UL
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_DIVENOR_1_0_Pos 17UL
#define BTSS_FWONLY_BTRF_KVCOCALTSSIOR_BTRF_KVCOCALTSSIOR_DIVENOR_1_0_Msk 0x60000UL
/* BTSS_FWONLY.BTRF_TSSITXSLOPE_OFFSET */
#define BTSS_FWONLY_BTRF_TSSITXSLOPE_OFFSET_BTRF_TSSITXSLOPE_OFFSET_TSSITXOFFSET_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TSSITXSLOPE_OFFSET_BTRF_TSSITXSLOPE_OFFSET_TSSITXOFFSET_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_TSSITXSLOPE_OFFSET_BTRF_TSSITXSLOPE_OFFSET_TSSITXSLOPE_Pos 9UL
#define BTSS_FWONLY_BTRF_TSSITXSLOPE_OFFSET_BTRF_TSSITXSLOPE_OFFSET_TSSITXSLOPE_Msk 0x1FE00UL
/* BTSS_FWONLY.BTRF_TSSIRXSLOPE_OFFSET */
#define BTSS_FWONLY_BTRF_TSSIRXSLOPE_OFFSET_BTRF_TSSIRXSLOPE_OFFSET_TSSIRXOFFSET_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TSSIRXSLOPE_OFFSET_BTRF_TSSIRXSLOPE_OFFSET_TSSIRXOFFSET_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_TSSIRXSLOPE_OFFSET_BTRF_TSSIRXSLOPE_OFFSET_TSSIRXSLOPE_Pos 9UL
#define BTSS_FWONLY_BTRF_TSSIRXSLOPE_OFFSET_BTRF_TSSIRXSLOPE_OFFSET_TSSIRXSLOPE_Msk 0x1FE00UL
/* BTSS_FWONLY.BTRF_POWERCORRECTDBLINEAR */
#define BTSS_FWONLY_BTRF_POWERCORRECTDBLINEAR_BTRF_POWERCORRECTDBLINEAR_POWERCORRECTLINEAR_9_0_Pos 0UL
#define BTSS_FWONLY_BTRF_POWERCORRECTDBLINEAR_BTRF_POWERCORRECTDBLINEAR_POWERCORRECTLINEAR_9_0_Msk 0x3FFUL
#define BTSS_FWONLY_BTRF_POWERCORRECTDBLINEAR_BTRF_POWERCORRECTDBLINEAR_POWERCORRECTDB_8_0_Pos 10UL
#define BTSS_FWONLY_BTRF_POWERCORRECTDBLINEAR_BTRF_POWERCORRECTDBLINEAR_POWERCORRECTDB_8_0_Msk 0x7FC00UL
/* BTSS_FWONLY.BTRF_TSSISETTLETIME_TSSIREADOFFSET */
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_TSSIREADOFFSET_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_TSSIREADOFFSET_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_TSSISETTLETIME_Pos 16UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_TSSISETTLETIME_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_INBURSTPOWCTRLEN_Pos 22UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_INBURSTPOWCTRLEN_Msk 0x400000UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_KVCORAMPIQENABLE_Pos 23UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_KVCORAMPIQENABLE_Msk 0x800000UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BT_PWRUP_OVR_EDR_Pos 24UL
#define BTSS_FWONLY_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BTRF_TSSISETTLETIME_TSSIREADOFFSET_BT_PWRUP_OVR_EDR_Msk 0x1000000UL
/* BTSS_FWONLY.BTRF_POWERRAMPPOWTARGET */
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_POWTARGET_8_0_Pos 0UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_POWTARGET_8_0_Msk 0x1FFUL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_I_BT_PA_DAC_RAMP_OVRVAL_Pos 16UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_I_BT_PA_DAC_RAMP_OVRVAL_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_I_BT_PA_DAC_RAMP_OVR_Pos 22UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_I_BT_PA_DAC_RAMP_OVR_Msk 0x400000UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_TSSICALTRIGOR_Pos 23UL
#define BTSS_FWONLY_BTRF_POWERRAMPPOWTARGET_BTRF_POWERRAMPPOWTARGET_TSSICALTRIGOR_Msk 0x800000UL
/* BTSS_FWONLY.BTRF_KVCOVHIREGOR_VLOREGOR */
#define BTSS_FWONLY_BTRF_KVCOVHIREGOR_VLOREGOR_BTRF_KVCOVHIREGOR_VLOREGOR_VLO_REGOR_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOVHIREGOR_VLOREGOR_BTRF_KVCOVHIREGOR_VLOREGOR_VLO_REGOR_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_KVCOVHIREGOR_VLOREGOR_BTRF_KVCOVHIREGOR_VLOREGOR_VHI_REGOR_14_0_Pos 16UL
#define BTSS_FWONLY_BTRF_KVCOVHIREGOR_VLOREGOR_BTRF_KVCOVHIREGOR_VLOREGOR_VHI_REGOR_14_0_Msk 0x7FFF0000UL
/* BTSS_FWONLY.BTRF_KVCOADCGREGOR_ADCOREGOR */
#define BTSS_FWONLY_BTRF_KVCOADCGREGOR_ADCOREGOR_BTRF_KVCOADCGREGOR_ADCOREGOR_ADCO_REGOR_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOADCGREGOR_ADCOREGOR_BTRF_KVCOADCGREGOR_ADCOREGOR_ADCO_REGOR_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_KVCOADCGREGOR_ADCOREGOR_BTRF_KVCOADCGREGOR_ADCOREGOR_ADCG_REGOR_14_0_Pos 16UL
#define BTSS_FWONLY_BTRF_KVCOADCGREGOR_ADCOREGOR_BTRF_KVCOADCGREGOR_ADCOREGOR_ADCG_REGOR_14_0_Msk 0x7FFF0000UL
/* BTSS_FWONLY.BTRF_KVCOTSSIREGOR_TSSIOREGOR */
#define BTSS_FWONLY_BTRF_KVCOTSSIREGOR_TSSIOREGOR_BTRF_KVCOTSSIREGOR_TSSIOREGOR_TSSIO_REGOR_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOTSSIREGOR_TSSIOREGOR_BTRF_KVCOTSSIREGOR_TSSIOREGOR_TSSIO_REGOR_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_KVCOTSSIREGOR_TSSIOREGOR_BTRF_KVCOTSSIREGOR_TSSIOREGOR_TSSI_REGOR_14_0_Pos 16UL
#define BTSS_FWONLY_BTRF_KVCOTSSIREGOR_TSSIOREGOR_BTRF_KVCOTSSIREGOR_TSSIOREGOR_TSSI_REGOR_14_0_Msk 0x7FFF0000UL
/* BTSS_FWONLY.BTRF_KVCODELAYADCG_DELAYADCO */
#define BTSS_FWONLY_BTRF_KVCODELAYADCG_DELAYADCO_BTRF_KVCODELAYADCG_DELAYADCO_DELAYADCO_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCODELAYADCG_DELAYADCO_BTRF_KVCODELAYADCG_DELAYADCO_DELAYADCO_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_KVCODELAYADCG_DELAYADCO_BTRF_KVCODELAYADCG_DELAYADCO_DELAYADCG_10_0_Pos 11UL
#define BTSS_FWONLY_BTRF_KVCODELAYADCG_DELAYADCO_BTRF_KVCODELAYADCG_DELAYADCO_DELAYADCG_10_0_Msk 0x3FF800UL
/* BTSS_FWONLY.BTRF_KVCODELAYWRSSI_DELAYTSSIO */
#define BTSS_FWONLY_BTRF_KVCODELAYWRSSI_DELAYTSSIO_BTRF_KVCODELAYWRSSI_DELAYTSSIO_DELAYTSSIO_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCODELAYWRSSI_DELAYTSSIO_BTRF_KVCODELAYWRSSI_DELAYTSSIO_DELAYTSSIO_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_KVCODELAYWRSSI_DELAYTSSIO_BTRF_KVCODELAYWRSSI_DELAYTSSIO_DELAYWRSSI_10_0_Pos 11UL
#define BTSS_FWONLY_BTRF_KVCODELAYWRSSI_DELAYTSSIO_BTRF_KVCODELAYWRSSI_DELAYTSSIO_DELAYWRSSI_10_0_Msk 0x3FF800UL
/* BTSS_FWONLY.BTRF_KVCOCALRB */
#define BTSS_FWONLY_BTRF_KVCOCALRB_BTRF_KVCOCALRB_Pos 0UL
#define BTSS_FWONLY_BTRF_KVCOCALRB_BTRF_KVCOCALRB_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PLLTXBASE */
#define BTSS_FWONLY_BTRF_PLLTXBASE_BTRF_PLLTXBASE_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLTXBASE_BTRF_PLLTXBASE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PLLTXBASEEDR */
#define BTSS_FWONLY_BTRF_PLLTXBASEEDR_BTRF_PLLTXBASEEDR_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLTXBASEEDR_BTRF_PLLTXBASEEDR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PLLDELTARX_TX */
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_TX_DELTA_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_TX_DELTA_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_TX_DIV_2_Pos 15UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_TX_DIV_2_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_RX_DELTA_14_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_RX_DELTA_14_0_Msk 0x7FFF0000UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_RX_DIV_2_Pos 31UL
#define BTSS_FWONLY_BTRF_PLLDELTARX_TX_BTRF_PLLDELTARX_TX_RF_PLL_RX_DIV_2_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_PLL_VAL */
#define BTSS_FWONLY_BTRF_PLL_VAL_BTRF_PLL_VAL_PLL_VAL_INT_6_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PLL_VAL_BTRF_PLL_VAL_PLL_VAL_INT_6_0_Msk 0x7FUL
#define BTSS_FWONLY_BTRF_PLL_VAL_BTRF_PLL_VAL_TXL_RXH_Pos 7UL
#define BTSS_FWONLY_BTRF_PLL_VAL_BTRF_PLL_VAL_TXL_RXH_Msk 0x80UL
/* BTSS_FWONLY.BTRF_RSSI */
#define BTSS_FWONLY_BTRF_RSSI_BTRF_RSSI_Pos     0UL
#define BTSS_FWONLY_BTRF_RSSI_BTRF_RSSI_Msk     0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PWR_CNTL */
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_I_BT_J_PA_GC_Pos 0UL
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_I_BT_J_PA_GC_Msk 0x7FUL
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_TX_PA_DRV_ATTEN_Pos 8UL
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_TX_PA_DRV_ATTEN_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_BT_DIGITAL_PWR_CTRL_Pos 12UL
#define BTSS_FWONLY_BTRF_PWR_CNTL_BTRF_PWR_CNTL_BT_DIGITAL_PWR_CTRL_Msk 0xFFF000UL
/* BTSS_FWONLY.BTRF_PLLRXBASE */
#define BTSS_FWONLY_BTRF_PLLRXBASE_BTRF_PLLRXBASE_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLRXBASE_BTRF_PLLRXBASE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PLLRXSLIDBASEOFFSET_HI_LO */
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_RXSLIDLOBASEOFFSET_14_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_RXSLIDLOBASEOFFSET_14_0_Msk 0x7FFFUL
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_RXSLIDHIBASEOFFSET_14_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_RXSLIDHIBASEOFFSET_14_0_Msk 0x7FFF0000UL
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_LEGACYMODE_Pos 31UL
#define BTSS_FWONLY_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_BTRF_PLLRXSLIDBASEOFFSET_HI_LO_RF_PLL_LEGACYMODE_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET */
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_RF_PLL_RXSLIDLODELTAOFFSET_5_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_RF_PLL_RXSLIDLODELTAOFFSET_5_0_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_RF_PLL_RXSLIDHIDELTAOFFSET_5_0_Pos 6UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_RF_PLL_RXSLIDHIDELTAOFFSET_5_0_Msk 0xFC0UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_TX_OFFSET_3_0_Pos 12UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_TX_OFFSET_3_0_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_RX_OFFSET_LO_3_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_RX_OFFSET_LO_3_0_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_RX_OFFSET_HI_3_0_Pos 20UL
#define BTSS_FWONLY_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_BTRF_PLLRXTXOFFSET_RXSLIDDELTAOFFSET_PLL_RX_OFFSET_HI_3_0_Msk 0xF00000UL
/* BTSS_FWONLY.BTRF_TXCALFREQ1TO4 */
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1_6_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1_6_0_Msk 0x7FUL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ2_6_0_Pos 7UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ2_6_0_Msk 0x3F80UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ3_6_0_Pos 14UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ3_6_0_Msk 0x1FC000UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ4_6_0_Pos 21UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ4_6_0_Msk 0xFE00000UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_PADINTERPEN_Pos 31UL
#define BTSS_FWONLY_BTRF_TXCALFREQ1TO4_BTRF_TXCALFREQ1TO4_PADINTERPEN_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_TXCALFREQ5TO8 */
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5_6_0_Pos 0UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5_6_0_Msk 0x7FUL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ6_6_0_Pos 7UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ6_6_0_Msk 0x3F80UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ7_6_0_Pos 14UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ7_6_0_Msk 0x1FC000UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ8_6_0_Pos 21UL
#define BTSS_FWONLY_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ5TO8_BTRF_TXCALFREQ8_6_0_Msk 0xFE00000UL
/* BTSS_FWONLY.BTRF_TXCALFREQ9 */
#define BTSS_FWONLY_BTRF_TXCALFREQ9_BTRF_TXCALFREQ9_Pos 0UL
#define BTSS_FWONLY_BTRF_TXCALFREQ9_BTRF_TXCALFREQ9_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_TESTVCOCNT */
#define BTSS_FWONLY_BTRF_TESTVCOCNT_BTRF_TESTVCOCNT_Pos 0UL
#define BTSS_FWONLY_BTRF_TESTVCOCNT_BTRF_TESTVCOCNT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_CALCAPRBMODE */
#define BTSS_FWONLY_BTRF_CALCAPRBMODE_BTRF_CALCAPRBMODE_Pos 0UL
#define BTSS_FWONLY_BTRF_CALCAPRBMODE_BTRF_CALCAPRBMODE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_CALCAPRB */
#define BTSS_FWONLY_BTRF_CALCAPRB_BTRF_CALCAPRB_Pos 0UL
#define BTSS_FWONLY_BTRF_CALCAPRB_BTRF_CALCAPRB_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_CALCAP */
#define BTSS_FWONLY_BTRF_CALCAP_BTRF_CALCAP_Pos 0UL
#define BTSS_FWONLY_BTRF_CALCAP_BTRF_CALCAP_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_OFFSETTXMON */
#define BTSS_FWONLY_BTRF_OFFSETTXMON_BTRF_OFFSETTXMON_Pos 0UL
#define BTSS_FWONLY_BTRF_OFFSETTXMON_BTRF_OFFSETTXMON_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_OFFSETRXMON */
#define BTSS_FWONLY_BTRF_OFFSETRXMON_BTRF_OFFSETRXMON_Pos 0UL
#define BTSS_FWONLY_BTRF_OFFSETRXMON_BTRF_OFFSETRXMON_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_SLOPETXMON */
#define BTSS_FWONLY_BTRF_SLOPETXMON_BTRF_SLOPETXMON_Pos 0UL
#define BTSS_FWONLY_BTRF_SLOPETXMON_BTRF_SLOPETXMON_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_SLOPERXMON */
#define BTSS_FWONLY_BTRF_SLOPERXMON_BTRF_SLOPERXMON_Pos 0UL
#define BTSS_FWONLY_BTRF_SLOPERXMON_BTRF_SLOPERXMON_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_VCOOFFSETINOVR_SLOPEINOVR */
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_SLOPEINOVRVAL_10_0_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_SLOPEINOVRVAL_10_0_Msk 0x7FFUL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_SLOPEINOVR_Pos 15UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_SLOPEINOVR_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_OFFSETINOVRVAL_12_0_Pos 16UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_OFFSETINOVRVAL_12_0_Msk 0x1FFF0000UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_OFFSETINOVR_Pos 31UL
#define BTSS_FWONLY_BTRF_VCOOFFSETINOVR_SLOPEINOVR_BTRF_VCOOFFSETINOVR_SLOPEINOVR_OFFSETINOVR_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_VCOCALFORCECAPS */
#define BTSS_FWONLY_BTRF_VCOCALFORCECAPS_BTRF_VCOCALFORCECAPS_VCOCAL_FORCE_CAPS_OVRVAL_11_0_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOCALFORCECAPS_BTRF_VCOCALFORCECAPS_VCOCAL_FORCE_CAPS_OVRVAL_11_0_Msk 0xFFFUL
#define BTSS_FWONLY_BTRF_VCOCALFORCECAPS_BTRF_VCOCALFORCECAPS_VCOCAL_FORCE_CAPS_OVR_Pos 15UL
#define BTSS_FWONLY_BTRF_VCOCALFORCECAPS_BTRF_VCOCALFORCECAPS_VCOCAL_FORCE_CAPS_OVR_Msk 0x8000UL
/* BTSS_FWONLY.BTRF_VCOCALSPAREIN */
#define BTSS_FWONLY_BTRF_VCOCALSPAREIN_BTRF_VCOCALSPAREIN_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOCALSPAREIN_BTRF_VCOCALSPAREIN_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PADRVGCOUT */
#define BTSS_FWONLY_BTRF_PADRVGCOUT_BTRF_PADRVGCOUT_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRVGCOUT_BTRF_PADRVGCOUT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_PWRUPSPAREOVR */
#define BTSS_FWONLY_BTRF_PWRUPSPAREOVR_BTRF_PWRUPSPAREOVR_BT_PWRUPSPARE_OVR_7_0_Pos 0UL
#define BTSS_FWONLY_BTRF_PWRUPSPAREOVR_BTRF_PWRUPSPAREOVR_BT_PWRUPSPARE_OVR_7_0_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_PWRUPSPAREOVR_BTRF_PWRUPSPAREOVR_BT_PWRUPSPARE_OVRVAL_7_0_Pos 16UL
#define BTSS_FWONLY_BTRF_PWRUPSPAREOVR_BTRF_PWRUPSPAREOVR_BT_PWRUPSPARE_OVRVAL_7_0_Msk 0xFF0000UL
/* BTSS_FWONLY.BTRF_PUOVR1_0 */
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TXLO_IQ_PU_OVR_Pos 0UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TXLO_IQ_PU_OVR_Msk 0x1UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_DAC_PU_OVR_Pos 1UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_DAC_PU_OVR_Msk 0x2UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_ACTIVE_MIXER_PU_OVR_Pos 2UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_ACTIVE_MIXER_PU_OVR_Msk 0x4UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_LPF_PU_OVR_Pos 3UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_LPF_PU_OVR_Msk 0x8UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_MIXER_PU_OVR_Pos 4UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_MIXER_PU_OVR_Msk 0x10UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_GM_PU_OVR_Pos 5UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_GM_PU_OVR_Msk 0x20UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_ADC_DITHER_PU_OVR_Pos 6UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_ADC_DITHER_PU_OVR_Msk 0x40UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_FIL_PU_OVR_Pos 7UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_FIL_PU_OVR_Msk 0x80UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TXLO_IQ_PU_OVRVAL_Pos 8UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TXLO_IQ_PU_OVRVAL_Msk 0x100UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_DAC_PU_OVRVAL_Pos 9UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_DAC_PU_OVRVAL_Msk 0x200UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_ACTIVE_MIXER_PU_OVRVAL_Pos 10UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_ACTIVE_MIXER_PU_OVRVAL_Msk 0x400UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_LPF_PU_OVRVAL_Pos 11UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_LPF_PU_OVRVAL_Msk 0x800UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_MIXER_PU_OVRVAL_Pos 12UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_MIXER_PU_OVRVAL_Msk 0x1000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_GM_PU_OVRVAL_Pos 13UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_GM_PU_OVRVAL_Msk 0x2000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_ADC_DITHER_PU_OVRVAL_Pos 14UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_ADC_DITHER_PU_OVRVAL_Msk 0x4000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_FIL_PU_OVRVAL_Pos 15UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_FIL_PU_OVRVAL_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_IFPLL_PU_OVR_Pos 16UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_IFPLL_PU_OVR_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PA_DRV_PU_OVR_Pos 17UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PA_DRV_PU_OVR_Msk 0x20000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_ADC_PU_OVR_Pos 18UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_ADC_PU_OVR_Msk 0x40000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BTDYN_VCO_DIV_PU_OVR_Pos 19UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BTDYN_VCO_DIV_PU_OVR_Msk 0x80000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_PA_PU_OVR_Pos 20UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_PA_PU_OVR_Msk 0x100000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_SYNTH_PU_OVR_Pos 21UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_SYNTH_PU_OVR_Msk 0x200000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_PU_OVR_Pos 22UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_PU_OVR_Msk 0x400000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PU_OVR_Pos 23UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PU_OVR_Msk 0x800000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_IFPLL_PU_OVRVAL_Pos 24UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_IFPLL_PU_OVRVAL_Msk 0x1000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PA_DRV_PU_OVRVAL_Pos 25UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PA_DRV_PU_OVRVAL_Msk 0x2000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_ADC_PU_OVRVAL_Pos 26UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_ADC_PU_OVRVAL_Msk 0x4000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BTDYN_VCO_DIV_PU_OVRVAL_Pos 27UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BTDYN_VCO_DIV_PU_OVRVAL_Msk 0x8000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_PA_PU_OVRVAL_Pos 28UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_PA_PU_OVRVAL_Msk 0x10000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_SYNTH_PU_OVRVAL_Pos 29UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_SYNTH_PU_OVRVAL_Msk 0x20000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_PU_OVRVAL_Pos 30UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_RX_PU_OVRVAL_Msk 0x40000000UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PU_OVRVAL_Pos 31UL
#define BTSS_FWONLY_BTRF_PUOVR1_0_BTRF_PUOVR1_0_I_BT_J_TX_PU_OVRVAL_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_MISCOVR */
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_ENABLE_OVR_Pos 0UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_ENABLE_OVR_Msk 0x1UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_PU_OVR_Pos 1UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_PU_OVR_Msk 0x2UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_CAL_OVR_Pos 2UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_CAL_OVR_Msk 0x4UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_LOOP_BACK_ENABLE_OVR_Pos 3UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_LOOP_BACK_ENABLE_OVR_Msk 0x8UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_ENABLE_OVR_Pos 4UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_ENABLE_OVR_Msk 0x10UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_PU_OVR_Pos 5UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_PU_OVR_Msk 0x20UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF2_OVR_Pos 6UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF2_OVR_Msk 0x40UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF_OVR_Pos 7UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF_OVR_Msk 0x80UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_ENABLE_OVRVAL_Pos 8UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_ENABLE_OVRVAL_Msk 0x100UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_PU_OVRVAL_Pos 9UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_PU_OVRVAL_Msk 0x200UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_CAL_OVRVAL_Pos 10UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_WRSSI_CAL_OVRVAL_Msk 0x400UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_LOOP_BACK_ENABLE_OVRVAL_Pos 11UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_LOOP_BACK_ENABLE_OVRVAL_Msk 0x800UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_ENABLE_OVRVAL_Pos 12UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_ENABLE_OVRVAL_Msk 0x1000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_PU_OVRVAL_Pos 13UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TSSI_PU_OVRVAL_Msk 0x2000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF2_OVRVAL_Pos 14UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF2_OVRVAL_Msk 0x4000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF_OVRVAL_Pos 15UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_BYPASS_BPF_OVRVAL_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TX_DIV2_OVR_Pos 16UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TX_DIV2_OVR_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_ADC_CLK400_PD_OVR_Pos 17UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_ADC_CLK400_PD_OVR_Msk 0x20000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PA2_PU_OVR_Pos 18UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PA2_PU_OVR_Msk 0x40000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_VCOBG_PU_OVR_Pos 19UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_VCOBG_PU_OVR_Msk 0x80000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PADR2_PU_OVR_Pos 20UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PADR2_PU_OVR_Msk 0x100000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_RX_LO_PU_OVR_Pos 21UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_RX_LO_PU_OVR_Msk 0x200000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_TX_LO_PU_OVR_Pos 22UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_TX_LO_PU_OVR_Msk 0x400000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_REGCLOCK_FORCE_ON_Pos 23UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_REGCLOCK_FORCE_ON_Msk 0x800000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TX_DIV2_OVRVAL_Pos 24UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_TX_DIV2_OVRVAL_Msk 0x1000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_ADC_CLK400_PD_OVRVAL_Pos 25UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_ADC_CLK400_PD_OVRVAL_Msk 0x2000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PA2_PU_OVRVAL_Pos 26UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PA2_PU_OVRVAL_Msk 0x4000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_VCOBG_PU_OVRVAL_Pos 27UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_VCOBG_PU_OVRVAL_Msk 0x8000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PADR2_PU_OVRVAL_Pos 28UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BT_J_PADR2_PU_OVRVAL_Msk 0x10000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_RX_LO_PU_OVRVAL_Pos 29UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_RX_LO_PU_OVRVAL_Msk 0x20000000UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_TX_LO_PU_OVRVAL_Pos 30UL
#define BTSS_FWONLY_BTRF_MISCOVR_BTRF_MISCOVR_I_BTPLLDYN_TX_LO_PU_OVRVAL_Msk 0x40000000UL
/* BTSS_FWONLY.BTRF_HILOINV */
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_HI_LO_INV_Pos 0UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_HI_LO_INV_Msk 0x1UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_ADC_CLK_MODE_INV_Pos 1UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_ADC_CLK_MODE_INV_Msk 0x2UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_BDRL_EDRH_INV_Pos 2UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_BDRL_EDRH_INV_Msk 0x4UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_TXL_RXH_INV_Pos 3UL
#define BTSS_FWONLY_BTRF_HILOINV_BTRF_HILOINV_TXL_RXH_INV_Msk 0x8UL
/* BTSS_FWONLY.BTRF_REG39 */
#define BTSS_FWONLY_BTRF_REG39_BTRF_REG39_Pos   0UL
#define BTSS_FWONLY_BTRF_REG39_BTRF_REG39_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_REG6A */
#define BTSS_FWONLY_BTRF_REG6A_BTRF_REG6A_CONDSCAN_Pos 0UL
#define BTSS_FWONLY_BTRF_REG6A_BTRF_REG6A_CONDSCAN_Msk 0x1UL
#define BTSS_FWONLY_BTRF_REG6A_BTRF_REG6A_ENCONDSCANINTESTMODE_Pos 7UL
#define BTSS_FWONLY_BTRF_REG6A_BTRF_REG6A_ENCONDSCANINTESTMODE_Msk 0x80UL
/* BTSS_FWONLY.BTRF_BTRAMSTBY */
#define BTSS_FWONLY_BTRF_BTRAMSTBY_BTRF_BTRAMSTBY_BTPLLRAMSTBY_Pos 0UL
#define BTSS_FWONLY_BTRF_BTRAMSTBY_BTRF_BTRAMSTBY_BTPLLRAMSTBY_Msk 0x1UL
#define BTSS_FWONLY_BTRF_BTRAMSTBY_BTRF_BTRAMSTBY_BTPWRRAMSTBY_Pos 1UL
#define BTSS_FWONLY_BTRF_BTRAMSTBY_BTRF_BTRAMSTBY_BTPWRRAMSTBY_Msk 0x2UL
/* BTSS_FWONLY.BTRF_PADRV_MX_LOBIAS */
#define BTSS_FWONLY_BTRF_PADRV_MX_LOBIAS_BTRF_PADRV_MX_LOBIAS_I_BTDYN_TX_MX_LOBIAS_EDR_Pos 0UL
#define BTSS_FWONLY_BTRF_PADRV_MX_LOBIAS_BTRF_PADRV_MX_LOBIAS_I_BTDYN_TX_MX_LOBIAS_EDR_Msk 0x3UL
#define BTSS_FWONLY_BTRF_PADRV_MX_LOBIAS_BTRF_PADRV_MX_LOBIAS_I_BTDYN_TX_MX_LOBIAS_GFSK_Pos 2UL
#define BTSS_FWONLY_BTRF_PADRV_MX_LOBIAS_BTRF_PADRV_MX_LOBIAS_I_BTDYN_TX_MX_LOBIAS_GFSK_Msk 0xCUL
/* BTSS_FWONLY.BTRF_DYNSPARE0_GFSK */
#define BTSS_FWONLY_BTRF_DYNSPARE0_GFSK_BTRF_DYNSPARE0_GFSK_Pos 0UL
#define BTSS_FWONLY_BTRF_DYNSPARE0_GFSK_BTRF_DYNSPARE0_GFSK_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_DYNSPARE0_EDR */
#define BTSS_FWONLY_BTRF_DYNSPARE0_EDR_BTRF_DYNSPARE0_EDR_Pos 0UL
#define BTSS_FWONLY_BTRF_DYNSPARE0_EDR_BTRF_DYNSPARE0_EDR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_MISCOVR1 */
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BT_J_TRSW_PU_OVR_Pos 0UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BT_J_TRSW_PU_OVR_Msk 0x1UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_ADC_CLKBIST_PD_OVR_Pos 1UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_ADC_CLKBIST_PD_OVR_Msk 0x2UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_DAC_CLKBIST_PD_OVR_Pos 2UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_DAC_CLKBIST_PD_OVR_Msk 0x4UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BT_J_TRSW_PU_OVRVAL_Pos 8UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BT_J_TRSW_PU_OVRVAL_Msk 0x100UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_ADC_CLKBIST_PD_OVRVAL_Pos 9UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_ADC_CLKBIST_PD_OVRVAL_Msk 0x200UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_DAC_CLKBIST_PD_OVRVAL_Pos 10UL
#define BTSS_FWONLY_BTRF_MISCOVR1_BTRF_MISCOVR1_I_BTDYN_DAC_CLKBIST_PD_OVRVAL_Msk 0x400UL
/* BTSS_FWONLY.BTRF_LPOCTRL */
#define BTSS_FWONLY_BTRF_LPOCTRL_BTRF_LPOCTRL_I_BTDYN_LPO_PWRDN_Pos 0UL
#define BTSS_FWONLY_BTRF_LPOCTRL_BTRF_LPOCTRL_I_BTDYN_LPO_PWRDN_Msk 0x1UL
#define BTSS_FWONLY_BTRF_LPOCTRL_BTRF_LPOCTRL_I_BTDYN_LPO_ISO_Pos 1UL
#define BTSS_FWONLY_BTRF_LPOCTRL_BTRF_LPOCTRL_I_BTDYN_LPO_ISO_Msk 0x2UL
/* BTSS_FWONLY.BTRF_RX_TIA_REG00 */
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_TIA_HP_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_TIA_HP_Msk 0x1UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_1P4MHZ_Pos 1UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_1P4MHZ_Msk 0x2UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_TIA_LP_EN_Pos 2UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_TIA_LP_EN_Msk 0x4UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_RCCODE1_Pos 4UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_RCCODE1_Msk 0x1F0UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_TIA1_Pos 9UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_TIA1_Msk 0xE00UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_RCCODE2_Pos 12UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_BB_RCCODE2_Msk 0x1F000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_TIA2_Pos 17UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_TIA2_Msk 0xE0000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_DCOFFSET_PMOS_Pos 20UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_DCOFFSET_PMOS_Msk 0x700000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_DCOFFSET_NMOS_Pos 23UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_CTRL_BIAS_DCOFFSET_NMOS_Msk 0x3800000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_GAIN_GM_Pos 26UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG00_BTRF_RX_TIA_REG00_I_BTREG_RX_GAIN_GM_Msk 0x7C000000UL
/* BTSS_FWONLY.BTRF_RX_TIA_REG01 */
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_IDCOFFSET_GM15_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_IDCOFFSET_GM15_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_QDCOFFSET_GM15_Pos 8UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_QDCOFFSET_GM15_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_IDCOFFSET_GM16_Pos 16UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_IDCOFFSET_GM16_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_QDCOFFSET_GM16_Pos 24UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_QDCOFFSET_GM16_Msk 0x3F000000UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_DCOC_ENABLE_Pos 30UL
#define BTSS_FWONLY_BTRF_RX_TIA_REG01_BTRF_RX_TIA_REG01_I_BTREG_RX_DCOC_ENABLE_Msk 0x40000000UL
/* BTSS_FWONLY.BTRF_RX_ADC_REG00 */
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DITHERDAC_AUXMODE_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DITHERDAC_AUXMODE_Msk 0xFUL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DITHERDAC_Pos 4UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DITHERDAC_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADCOPAMP_Pos 8UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADCOPAMP_Msk 0x700UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_SYNCDITH_EDGE_Pos 11UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_SYNCDITH_EDGE_Msk 0x800UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DAC_AUXMODE_Pos 12UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DAC_AUXMODE_Msk 0x7000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DAC_Pos 15UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_CTRL_BIAS_ADC_DAC_Msk 0x38000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_DITHER_EN_Pos 18UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_DITHER_EN_Msk 0x40000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_RCCODE_Pos 20UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_RCCODE_Msk 0x1F00000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_DCGAIN_Pos 25UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_DCGAIN_Msk 0x6000000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_CLKOUT2BB_EDGECTRL_Pos 27UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_CLKOUT2BB_EDGECTRL_Msk 0x8000000UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_CLKDITH_EDGE_Pos 28UL
#define BTSS_FWONLY_BTRF_RX_ADC_REG00_BTRF_RX_ADC_REG00_I_BTREG_RX_ADC_CLKDITH_EDGE_Msk 0x10000000UL
/* BTSS_FWONLY.BTRF_RTX_BG_REG00 */
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_ADC_2_Pos 0UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_ADC_2_Msk 0xFUL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_ADC_Pos 4UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_ADC_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_RX1_Pos 8UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_RX1_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_RX2_Pos 12UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_RX2_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_MUXBUFFER_1_Pos 16UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_MUXBUFFER_1_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_MUXBUFFER_2_Pos 20UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_MUXBUFFER_2_Msk 0xF00000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_LNA_Pos 24UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG00_BTRF_RTX_BG_REG00_I_BTREG_RX_IDAC_LNA_Msk 0xF000000UL
/* BTSS_FWONLY.BTRF_RTX_BG_REG01 */
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_PA_CMFB_26UA_Pos 0UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_PA_CMFB_26UA_Msk 0xFUL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_PA_CAS_Pos 4UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_PA_CAS_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_DAC_CAS_Pos 8UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_DAC_CAS_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_DAC_Pos 12UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_DAC_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_TSSI_Pos 16UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_TSSI_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_LPF_CAS_Pos 20UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_LPF_CAS_Msk 0xF00000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_LPF_Pos 24UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_IDAC_LPF_Msk 0xF000000UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_ITRIM_LP_PADR_26U_Pos 28UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG01_BTRF_RTX_BG_REG01_I_BTREG_TX_ITRIM_LP_PADR_26U_Msk 0xF0000000UL
/* BTSS_FWONLY.BTRF_RTX_BG_REG02 */
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_BG_RCAL_TRIM_Pos 0UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_BG_RCAL_TRIM_Msk 0xFUL
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_BG_TXRX_RC_Pos 4UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_BG_TXRX_RC_Msk 0x30UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_TX_ITRIM_HP_PADR_6P5U_Pos 28UL
#define BTSS_FWONLY_BTRF_RTX_BG_REG02_BTRF_RTX_BG_REG02_I_BTREG_TX_ITRIM_HP_PADR_6P5U_Msk 0xF0000000UL
/* BTSS_FWONLY.BTRF_RX_LNAMX_REG00 */
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_CTRL_BIAS_LNA_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_CTRL_BIAS_LNA_Msk 0xFUL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_LNA_HP_Pos 4UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_LNA_HP_Msk 0x10UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_MIXER_GATEBIAS_Pos 8UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_MIXER_GATEBIAS_Msk 0x700UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_CTRL_BIAS_MIXER_Pos 12UL
#define BTSS_FWONLY_BTRF_RX_LNAMX_REG00_BTRF_RX_LNAMX_REG00_I_BTREG_RX_CTRL_BIAS_MIXER_Msk 0x7000UL
/* BTSS_FWONLY.BTRF_RX_SAT_DET_REG00 */
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_IPATHSELECT_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_IPATHSELECT_Msk 0x3UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_QPATHSELECT_Pos 2UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_QPATHSELECT_Msk 0xCUL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_VREFSEL_Pos 4UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_VREFSEL_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_CTRL_BIAS_Pos 8UL
#define BTSS_FWONLY_BTRF_RX_SAT_DET_REG00_BTRF_RX_SAT_DET_REG00_I_BTREG_RX_SATDETECT_CTRL_BIAS_Msk 0x700UL
/* BTSS_FWONLY.BTRF_LO_REG00 */
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_TXEDR_VCOBUF_LNMOD_Pos 0UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_TXEDR_VCOBUF_LNMOD_Msk 0x3UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_LOGEN_RXVCOBUFLNMOD_Pos 2UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_LOGEN_RXVCOBUFLNMOD_Msk 0xCUL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXVCOBUF_Pos 4UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXVCOBUF_Msk 0x10UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXDIV2_Pos 5UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXDIV2_Msk 0x20UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_CK1P2G_Pos 6UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_CK1P2G_Msk 0x40UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_CK2P4G_Pos 7UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_CK2P4G_Msk 0x80UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXCKBUF_Pos 8UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_RXCKBUF_Msk 0x100UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_BDR_TXCKBUF_Pos 9UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_LOGEN_BDR_TXCKBUF_Msk 0x200UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_TXEDR_VCODIV_Pos 10UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_TXEDR_VCODIV_Msk 0x400UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_TXEDR_VCOBUF_Pos 11UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_TXEDR_VCOBUF_Msk 0x800UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_PLL_BUF_Pos 12UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_PLL_BUF_Msk 0x1000UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_BUF1P2G_Pos 13UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PD_CKGEN_BUF1P2G_Msk 0x2000UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PADR_PA_DISABLE_Pos 14UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_PADR_PA_DISABLE_Msk 0x4000UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_CKGEN_SEL_ADC_100M_Pos 15UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_CKGEN_SEL_ADC_100M_Msk 0x8000UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_RX10GMODE_BUF_PD_Pos 16UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_RX10GMODE_BUF_PD_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_HADM_EN_Pos 17UL
#define BTSS_FWONLY_BTRF_LO_REG00_BTRF_LO_REG00_I_BTREG_PLL_HADM_EN_Msk 0x20000UL
/* BTSS_FWONLY.BTRF_LPO_REG00 */
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_CTRL_Pos 0UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_CTRL_Msk 0x3UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_RCCODE_Pos 2UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_RCCODE_Msk 0x7CUL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_MODE_Pos 8UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_MODE_Msk 0x100UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_COUNTER_PD_Pos 9UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_COUNTER_PD_Msk 0x200UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_RESET_Pos 10UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_RESET_Msk 0x400UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_MCAP_Pos 11UL
#define BTSS_FWONLY_BTRF_LPO_REG00_BTRF_LPO_REG00_I_BTREG_LPO_MCAP_Msk 0x800UL
/* BTSS_FWONLY.BTRF_PA_REG00 */
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_HP_Pos 0UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_HP_Msk 0x1UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_CAS_ONBIAS_Pos 1UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_CAS_ONBIAS_Msk 0x2UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_CAS_OFFBIAS_Pos 2UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PA_EN_CAS_OFFBIAS_Msk 0x4UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR_DISABLE_Pos 3UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR_DISABLE_Msk 0x8UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR2_IB_CTRL_Pos 4UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR2_IB_CTRL_Msk 0x30UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR_EN_SEL_Pos 6UL
#define BTSS_FWONLY_BTRF_PA_REG00_BTRF_PA_REG00_I_BTREG_TX_PADR_EN_SEL_Msk 0x40UL
/* BTSS_FWONLY.BTRF_PGA_REG00 */
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_GAIN_INDEX_Pos 0UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_GAIN_INDEX_Msk 0xFUL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_EN_HIGH_GAIN_Pos 4UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_EN_HIGH_GAIN_Msk 0x10UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_DAC_VOFFSET_SIGN_P_NBAR_Pos 5UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_DAC_VOFFSET_SIGN_P_NBAR_Msk 0x20UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_TEST_SEL_Pos 6UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_TEST_SEL_Msk 0x40UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_VREF_PROG_Pos 8UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_VREF_PROG_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_DAC_VOFFSET_PROG_Pos 16UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_DAC_VOFFSET_PROG_Msk 0x3F0000UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_ITRIM_34UA_Pos 22UL
#define BTSS_FWONLY_BTRF_PGA_REG00_BTRF_PGA_REG00_I_BTREG_PGA_ITRIM_34UA_Msk 0xFC00000UL
/* BTSS_FWONLY.BTRF_PLL_REG00 */
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PROG_PLLHIBW_Pos 0UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PROG_PLLHIBW_Msk 0x1UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_PFD_DEL_Pos 1UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_PFD_DEL_Msk 0x2UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PFD_EN_DUALEDGE_Pos 2UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PFD_EN_DUALEDGE_Msk 0x4UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_DSCK_EDGE_Pos 3UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_DSCK_EDGE_Msk 0x8UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_CALCLK_ON_Pos 4UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_CALCLK_ON_Msk 0x10UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_CALCLK_MODE_Pos 5UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_MMD_CALCLK_MODE_Msk 0x20UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_SHORT_R_Pos 6UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_SHORT_R_Msk 0x40UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_HALF_R_Pos 7UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_HALF_R_Msk 0x80UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_RCCAL_Pos 8UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_LF_RCCAL_Msk 0x1F00UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_DBLR_MC_Pos 13UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_DBLR_MC_Msk 0xE000UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_DBLR_BYPASS_Pos 16UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_DBLR_BYPASS_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_CP_ICP_OFF_Pos 17UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_CP_ICP_OFF_Msk 0x3E0000UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_CP_MODE_Pos 22UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_CP_MODE_Msk 0x400000UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_ICPCAL_CTRL_Pos 24UL
#define BTSS_FWONLY_BTRF_PLL_REG00_BTRF_PLL_REG00_I_BTREG_PLL_PLL_ICPCAL_CTRL_Msk 0x3000000UL
/* BTSS_FWONLY.BTRF_RX_REG00 */
#define BTSS_FWONLY_BTRF_RX_REG00_BTRF_RX_REG00_I_BTREG_RX_CTRL_BIAS_TIA_LP_Pos 0UL
#define BTSS_FWONLY_BTRF_RX_REG00_BTRF_RX_REG00_I_BTREG_RX_CTRL_BIAS_TIA_LP_Msk 0x7UL
#define BTSS_FWONLY_BTRF_RX_REG00_BTRF_RX_REG00_I_BTREG_TRSW_SEL_Pos 3UL
#define BTSS_FWONLY_BTRF_RX_REG00_BTRF_RX_REG00_I_BTREG_TRSW_SEL_Msk 0x8UL
/* BTSS_FWONLY.BTRF_TEMSENS_REG00 */
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_COUNT_DEL_Pos 0UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_COUNT_DEL_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_COUNT_AVE_Pos 8UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_COUNT_AVE_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_MT_OFFSET_Pos 12UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_MT_OFFSET_Msk 0x3000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_DIG_MOD_Pos 16UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_DIG_MOD_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_CLK_GATE_OVER_Pos 17UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_CLK_GATE_OVER_Msk 0x20000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_RSTN_Pos 18UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_RSTN_Msk 0x40000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_PD_Pos 19UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_PD_Msk 0x80000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_MT_START_Pos 20UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_MT_START_Msk 0x100000UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_ISOLATE_Pos 31UL
#define BTSS_FWONLY_BTRF_TEMSENS_REG00_BTRF_TEMSENS_REG00_I_BTREG_TEMP_SENS_ISOLATE_Msk 0x80000000UL
/* BTSS_FWONLY.BTRF_TSSI_REG00 */
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_GC_Pos 0UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_GC_Msk 0x3UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_SEL_Pos 2UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_SEL_Msk 0x4UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_VCM_600MV_EN_Pos 3UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_VCM_600MV_EN_Msk 0x8UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_IBOP_Pos 4UL
#define BTSS_FWONLY_BTRF_TSSI_REG00_BTRF_TSSI_REG00_I_BTREG_TX_TSSI_IBOP_Msk 0xF0UL
/* BTSS_FWONLY.BTRF_TX_REG00 */
#define BTSS_FWONLY_BTRF_TX_REG00_BTRF_TX_REG00_I_BTREG_TX_IQ_DISABLE_Pos 0UL
#define BTSS_FWONLY_BTRF_TX_REG00_BTRF_TX_REG00_I_BTREG_TX_IQ_DISABLE_Msk 0x1UL
#define BTSS_FWONLY_BTRF_TX_REG00_BTRF_TX_REG00_I_BTREG_TX_CT_CAP_EN_Pos 1UL
#define BTSS_FWONLY_BTRF_TX_REG00_BTRF_TX_REG00_I_BTREG_TX_CT_CAP_EN_Msk 0x2UL
/* BTSS_FWONLY.BTRF_TXBB_REG00 */
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_BIAS_R0_Pos 0UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_BIAS_R0_Msk 0x1UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_IQ_INVERT_Pos 1UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_IQ_INVERT_Msk 0x2UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_CLK_EDGE_Pos 2UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_CLK_EDGE_Msk 0x4UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_SELF_TEST_Pos 3UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_SELF_TEST_Msk 0x8UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_I_SELF_TEST_Pos 4UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_I_SELF_TEST_Msk 0x30UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_Q_SELF_TEST_Pos 6UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_DAC_Q_SELF_TEST_Msk 0xC0UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_LPF_BW_CTRL_Pos 8UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_LPF_BW_CTRL_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_LPF_RC_CAL_Pos 12UL
#define BTSS_FWONLY_BTRF_TXBB_REG00_BTRF_TXBB_REG00_I_BTREG_TX_LPF_RC_CAL_Msk 0x1F000UL
/* BTSS_FWONLY.BTRF_VCO_REG00 */
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS1_CTRL_Pos 0UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS1_CTRL_Msk 0x7UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS1_PD_Pos 3UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS1_PD_Msk 0x8UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS2_CTRL_Pos 4UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS2_CTRL_Msk 0x70UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS2_PD_Pos 7UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_IOS2_PD_Msk 0x80UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_TX_CALVAR_Pos 8UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_TX_CALVAR_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_RX_CALVAR_Pos 12UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_RX_CALVAR_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_HYS2_Pos 16UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_HYS2_Msk 0x70000UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_HYS1_Pos 20UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_HYS1_Msk 0x700000UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_VAR_BIAS_Pos 24UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_VAR_BIAS_Msk 0x7000000UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_VAR_BIAS_2_Pos 28UL
#define BTSS_FWONLY_BTRF_VCO_REG00_BTRF_VCO_REG00_I_BTREG_PLL_VAR_BIAS_2_Msk 0x70000000UL
/* BTSS_FWONLY.BTRF_VCO_REG01 */
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_VAR_BIAS_COMP_Pos 0UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_VAR_BIAS_COMP_Msk 0x7UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_VAR_BIAS_COMP_MODE_Pos 4UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_VAR_BIAS_COMP_MODE_Msk 0x30UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_SLOPE_Pos 6UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_SLOPE_Msk 0xC0UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_RC_Pos 8UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_VCO_RC_Msk 0x300UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_STB_EN_Pos 10UL
#define BTSS_FWONLY_BTRF_VCO_REG01_BTRF_VCO_REG01_I_BTREG_PLL_STB_EN_Msk 0x400UL
/* BTSS_FWONLY.BTRF_VCOBG_REG00 */
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_1_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_1_Msk 0xFUL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_2_Pos 4UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_2_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_3_Pos 8UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_3_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_4_Pos 12UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_4_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_5_Pos 16UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_5_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_6_Pos 20UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_6_Msk 0xF00000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_UNCAL_1_Pos 24UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_UNCAL_1_Msk 0xF000000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_UNCAL_2_Pos 28UL
#define BTSS_FWONLY_BTRF_VCOBG_REG00_BTRF_VCOBG_REG00_I_BTREG_PLL_ITRIM_VCO_IB6P5U_UNCAL_2_Msk 0xF0000000UL
/* BTSS_FWONLY.BTRF_VCOBG_REG01 */
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXLO_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXLO_Msk 0xFUL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXEDR_VCOBUF_Pos 4UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXEDR_VCOBUF_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXEDR_VCOBUF0_Pos 8UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_TXEDR_VCOBUF0_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_MMDBUF0_Pos 12UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_MMDBUF0_Msk 0xF000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_RXVCOBUF_Pos 16UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_LOGEN_RXVCOBUF_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_VCO_RX_IB_CORE_26U_Pos 20UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_VCO_RX_IB_CORE_26U_Msk 0xF00000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_VCO_TX_IB_CORE_26U_Pos 24UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_ITRIM_VCO_TX_IB_CORE_26U_Msk 0xF000000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_BG_RCAL_TRIM_Pos 28UL
#define BTSS_FWONLY_BTRF_VCOBG_REG01_BTRF_VCOBG_REG01_I_BTREG_PLL_BG_RCAL_TRIM_Msk 0xF0000000UL
/* BTSS_FWONLY.BTRF_VCOBG_REG02 */
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS1_26U_Pos 0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS1_26U_Msk 0xFUL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS2_26U_Pos 4UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS2_26U_Msk 0xF0UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS3_26U_Pos 8UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_ITRIM_VCO_VAR_BIAS3_26U_Msk 0xF00UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_BG_TXRX_RC_Pos 12UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_BG_TXRX_RC_Msk 0x3000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_VCO_BG_PD_Pos 16UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_VCO_BG_PD_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_IREF_COREVCO_SW_Pos 20UL
#define BTSS_FWONLY_BTRF_VCOBG_REG02_BTRF_VCOBG_REG02_I_BTREG_PLL_IREF_COREVCO_SW_Msk 0x100000UL
/* BTSS_FWONLY.BTRF_XTAL_REG00 */
#define BTSS_FWONLY_BTRF_XTAL_REG00_BTRF_XTAL_REG00_I_BTREG_XTAL_CTRL0_Pos 0UL
#define BTSS_FWONLY_BTRF_XTAL_REG00_BTRF_XTAL_REG00_I_BTREG_XTAL_CTRL0_Msk 0xFFFFUL
#define BTSS_FWONLY_BTRF_XTAL_REG00_BTRF_XTAL_REG00_I_BTREG_XTAL_CTRL1_Pos 16UL
#define BTSS_FWONLY_BTRF_XTAL_REG00_BTRF_XTAL_REG00_I_BTREG_XTAL_CTRL1_Msk 0xFFFF0000UL
/* BTSS_FWONLY.BTRF_XTAL_REG01 */
#define BTSS_FWONLY_BTRF_XTAL_REG01_BTRF_XTAL_REG01_I_BTREG_XTAL_CTRL2_Pos 0UL
#define BTSS_FWONLY_BTRF_XTAL_REG01_BTRF_XTAL_REG01_I_BTREG_XTAL_CTRL2_Msk 0xFFFFUL
#define BTSS_FWONLY_BTRF_XTAL_REG01_BTRF_XTAL_REG01_I_BTREG_XTAL_CTRL3_Pos 16UL
#define BTSS_FWONLY_BTRF_XTAL_REG01_BTRF_XTAL_REG01_I_BTREG_XTAL_CTRL3_Msk 0xFFFF0000UL
/* BTSS_FWONLY.BTRF_XTAL_REG02 */
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_CTRL4_Pos 0UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_CTRL4_Msk 0xFFFFUL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_PLL_XO_CTRL_EXTRA2_Pos 16UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_PLL_XO_CTRL_EXTRA2_Msk 0xF0000UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_RFPLL_GC_Pos 20UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_RFPLL_GC_Msk 0x700000UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_BB_GC_Pos 24UL
#define BTSS_FWONLY_BTRF_XTAL_REG02_BTRF_XTAL_REG02_I_BTREG_XTAL_BB_GC_Msk 0x7000000UL
/* BTSS_FWONLY.BTRF_SPARE_REG00 */
#define BTSS_FWONLY_BTRF_SPARE_REG00_BTRF_SPARE_REG00_Pos 0UL
#define BTSS_FWONLY_BTRF_SPARE_REG00_BTRF_SPARE_REG00_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_SPARE_REG01 */
#define BTSS_FWONLY_BTRF_SPARE_REG01_BTRF_SPARE_REG01_Pos 0UL
#define BTSS_FWONLY_BTRF_SPARE_REG01_BTRF_SPARE_REG01_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_SPARE_REG02 */
#define BTSS_FWONLY_BTRF_SPARE_REG02_BTRF_SPARE_REG02_Pos 0UL
#define BTSS_FWONLY_BTRF_SPARE_REG02_BTRF_SPARE_REG02_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_SPARE_REG03 */
#define BTSS_FWONLY_BTRF_SPARE_REG03_BTRF_SPARE_REG03_Pos 0UL
#define BTSS_FWONLY_BTRF_SPARE_REG03_BTRF_SPARE_REG03_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_RDBK_REG00 */
#define BTSS_FWONLY_BTRF_RDBK_REG00_BTRF_RDBK_REG00_Pos 0UL
#define BTSS_FWONLY_BTRF_RDBK_REG00_BTRF_RDBK_REG00_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_RDBK_REG01 */
#define BTSS_FWONLY_BTRF_RDBK_REG01_BTRF_RDBK_REG01_Pos 0UL
#define BTSS_FWONLY_BTRF_RDBK_REG01_BTRF_RDBK_REG01_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.BTRF_RDBK_REG02 */
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_BIN_READOUT_Pos 0UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_BIN_READOUT_Msk 0x3FUL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_BITS_READOUT_Pos 8UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_BITS_READOUT_Msk 0x3F00UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_MT_DONE_Pos 16UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_MT_DONE_Msk 0x10000UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_OUT_Pos 17UL
#define BTSS_FWONLY_BTRF_RDBK_REG02_BTRF_RDBK_REG02_O_BTREG_TEMP_SENS_OUT_Msk 0x20000UL
/* BTSS_FWONLY.BTRF_RDBK_REG03 */
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_00_Pos 0UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_00_Msk 0xFFUL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_01_Pos 8UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_01_Msk 0xFF00UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_02_Pos 16UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_02_Msk 0xFF0000UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_03_Pos 24UL
#define BTSS_FWONLY_BTRF_RDBK_REG03_BTRF_RDBK_REG03_O_BT_SPARE_03_Msk 0xFF000000UL
/* BTSS_FWONLY.SR_PTU_STATUS0 */
#define BTSS_FWONLY_SR_PTU_STATUS0_SR_PTU_STATUS0_Pos 0UL
#define BTSS_FWONLY_SR_PTU_STATUS0_SR_PTU_STATUS0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_STATUS4 */
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_TFF_Pos 0UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_TFF_Msk 0x1UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_AEF_Pos 1UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_AEF_Msk 0x2UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_AFF_Pos 2UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_AFF_Msk 0x4UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_REF_Pos 3UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_REF_Msk 0x8UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_RES_Pos 4UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_RES_Msk 0x10UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_PE_Pos 5UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_PE_Msk 0x20UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_BRK_Pos 6UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_BRK_Msk 0x40UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_CTS_Pos 7UL
#define BTSS_FWONLY_SR_PTU_STATUS4_SR_PTU_STATUS4_UART_CTS_Msk 0x80UL
/* BTSS_FWONLY.SR_PTU_EN0 */
#define BTSS_FWONLY_SR_PTU_EN0_SR_PTU_EN0_Pos   0UL
#define BTSS_FWONLY_SR_PTU_EN0_SR_PTU_EN0_Msk   0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_EN4 */
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_TFF_EN_Pos 0UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_TFF_EN_Msk 0x1UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_AEF_EN_Pos 1UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_AEF_EN_Msk 0x2UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_AFF_EN_Pos 2UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_AFF_EN_Msk 0x4UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_REF_EN_Pos 3UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_REF_EN_Msk 0x8UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_RES_EN_Pos 4UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_RES_EN_Msk 0x10UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_PE_EN_Pos 5UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_PE_EN_Msk 0x20UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_BRK_EN_Pos 6UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_BRK_EN_Msk 0x40UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_CTS_EN_Pos 7UL
#define BTSS_FWONLY_SR_PTU_EN4_SR_PTU_EN4_UART_CTS_EN_Msk 0x80UL
/* BTSS_FWONLY.SR_PTU_DIS4 */
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_TFF_DIS_Pos 0UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_TFF_DIS_Msk 0x1UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_AEF_DIS_Pos 1UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_AEF_DIS_Msk 0x2UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_AFF_DIS_Pos 2UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_AFF_DIS_Msk 0x4UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_REF_DIS_Pos 3UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_REF_DIS_Msk 0x8UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_RES_DIS_Pos 4UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_RES_DIS_Msk 0x10UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_PE_DIS_Pos 5UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_PE_DIS_Msk 0x20UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_BRK_DIS_Pos 6UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_BRK_DIS_Msk 0x40UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_CTS_DIS_Pos 7UL
#define BTSS_FWONLY_SR_PTU_DIS4_SR_PTU_DIS4_UART_CTS_DIS_Msk 0x80UL
/* BTSS_FWONLY.SR_PTU_TEST0 */
#define BTSS_FWONLY_SR_PTU_TEST0_SR_PTU_TEST0_Pos 0UL
#define BTSS_FWONLY_SR_PTU_TEST0_SR_PTU_TEST0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_TEST1 */
#define BTSS_FWONLY_SR_PTU_TEST1_SR_PTU_TEST1_Pos 0UL
#define BTSS_FWONLY_SR_PTU_TEST1_SR_PTU_TEST1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_TEST2 */
#define BTSS_FWONLY_SR_PTU_TEST2_SR_PTU_TEST2_Pos 0UL
#define BTSS_FWONLY_SR_PTU_TEST2_SR_PTU_TEST2_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_TEST3 */
#define BTSS_FWONLY_SR_PTU_TEST3_SR_PTU_TEST3_Pos 0UL
#define BTSS_FWONLY_SR_PTU_TEST3_SR_PTU_TEST3_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.SR_PTU_TEST4 */
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_TFF_TEST_Pos 0UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_TFF_TEST_Msk 0x1UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_AEF_TEST_Pos 1UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_AEF_TEST_Msk 0x2UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_AFF_TEST_Pos 2UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_AFF_TEST_Msk 0x4UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_REF_TEST_Pos 3UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_REF_TEST_Msk 0x8UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_RES_TEST_Pos 4UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_RES_TEST_Msk 0x10UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_PE_TEST_Pos 5UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_PE_TEST_Msk 0x20UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_BRK_TEST_Pos 6UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_BRK_TEST_Msk 0x40UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_CTS_TEST_Pos 7UL
#define BTSS_FWONLY_SR_PTU_TEST4_SR_PTU_TEST4_UART_CTS_TEST_Msk 0x80UL
/* BTSS_FWONLY.DC_PTU_HC_SEL */
#define BTSS_FWONLY_DC_PTU_HC_SEL_DC_PTU_HC_SEL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_HC_SEL_DC_PTU_HC_SEL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_DBG_SEL */
#define BTSS_FWONLY_DC_PTU_DBG_SEL_DC_PTU_DBG_SEL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_DBG_SEL_DC_PTU_DBG_SEL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.UART_UMB_CTL */
#define BTSS_FWONLY_UART_UMB_CTL_UART_UMB_CTL_Pos 0UL
#define BTSS_FWONLY_UART_UMB_CTL_UART_UMB_CTL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.UART_UMB_1BYTE */
#define BTSS_FWONLY_UART_UMB_1BYTE_UART_UMB_1BYTE_Pos 0UL
#define BTSS_FWONLY_UART_UMB_1BYTE_UART_UMB_1BYTE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.UART_UMB_2BYTE */
#define BTSS_FWONLY_UART_UMB_2BYTE_UART_UMB_2BYTE_Pos 0UL
#define BTSS_FWONLY_UART_UMB_2BYTE_UART_UMB_2BYTE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.UART_UMB_3BYTE */
#define BTSS_FWONLY_UART_UMB_3BYTE_UART_UMB_3BYTE_Pos 0UL
#define BTSS_FWONLY_UART_UMB_3BYTE_UART_UMB_3BYTE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.UART_UMB_4BYTE */
#define BTSS_FWONLY_UART_UMB_4BYTE_UART_UMB_4BYTE_Pos 0UL
#define BTSS_FWONLY_UART_UMB_4BYTE_UART_UMB_4BYTE_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PTU_EXTRA_CFG */
#define BTSS_FWONLY_PTU_EXTRA_CFG_PTU_EXTRA_CFG_Pos 0UL
#define BTSS_FWONLY_PTU_EXTRA_CFG_PTU_EXTRA_CFG_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.PTU_TXFIFO_DOUT */
#define BTSS_FWONLY_PTU_TXFIFO_DOUT_PTU_TXFIFO_DOUT_Pos 0UL
#define BTSS_FWONLY_PTU_TXFIFO_DOUT_PTU_TXFIFO_DOUT_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_DHBR */
#define BTSS_FWONLY_DC_PTU_UART_DHBR_DC_PTU_UART_DHBR_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_DHBR_DC_PTU_UART_DHBR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_DLBR */
#define BTSS_FWONLY_DC_PTU_UART_DLBR_DC_PTU_UART_DLBR_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_DLBR_DC_PTU_UART_DLBR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_AB0 */
#define BTSS_FWONLY_DC_PTU_UART_AB0_DC_PTU_UART_AB0_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_AB0_DC_PTU_UART_AB0_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_FCR */
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_SLIP_RESYNC_Pos 2UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_SLIP_RESYNC_Msk 0x4UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_TX_PACKET_Pos 3UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_TX_PACKET_Msk 0x8UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTOBAUD_Pos 4UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTOBAUD_Msk 0x10UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTO_TX_OE_Pos 5UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTO_TX_OE_Msk 0x20UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTO_RTS_OE_Pos 6UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTO_RTS_OE_Msk 0x40UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AB_MODE_Pos 7UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AB_MODE_Msk 0x80UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTOLOAD_MODE_Pos 8UL
#define BTSS_FWONLY_DC_PTU_UART_FCR_DC_PTU_UART_FCR_AUTOLOAD_MODE_Msk 0x100UL
/* BTSS_FWONLY.DC_PTU_UART_AB1 */
#define BTSS_FWONLY_DC_PTU_UART_AB1_DC_PTU_UART_AB1_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_AB1_DC_PTU_UART_AB1_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_LCR */
#define BTSS_FWONLY_DC_PTU_UART_LCR_DC_PTU_UART_LCR_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_LCR_DC_PTU_UART_LCR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_MCR */
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_TX_ENABLE_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_TX_ENABLE_Msk 0x1UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_PROG_RTS_Pos 1UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_PROG_RTS_Msk 0x2UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_XON_XOFF_ENABLE_Pos 2UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_XON_XOFF_ENABLE_Msk 0x4UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_HIGH_RATE_Pos 3UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_HIGH_RATE_Msk 0x8UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_LOOPBACK_Pos 4UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_LOOPBACK_Msk 0x10UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_AUTO_RTS_Pos 5UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_AUTO_RTS_Msk 0x20UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_AUTO_TX_Pos 6UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_AUTO_TX_Msk 0x40UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_BAUD_ADJ_EN_Pos 7UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_BAUD_ADJ_EN_Msk 0x80UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_PACKET_FLOW_Pos 8UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_PACKET_FLOW_Msk 0x100UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_REPEAT_XON_XOFF_Pos 9UL
#define BTSS_FWONLY_DC_PTU_UART_MCR_DC_PTU_UART_MCR_REPEAT_XON_XOFF_Msk 0x200UL
/* BTSS_FWONLY.DC_PTU_UART_LSR */
#define BTSS_FWONLY_DC_PTU_UART_LSR_DC_PTU_UART_LSR_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_LSR_DC_PTU_UART_LSR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_MSR */
#define BTSS_FWONLY_DC_PTU_UART_MSR_DC_PTU_UART_MSR_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_MSR_DC_PTU_UART_MSR_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_RFL */
#define BTSS_FWONLY_DC_PTU_UART_RFL_DC_PTU_UART_RFL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_RFL_DC_PTU_UART_RFL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_TFL */
#define BTSS_FWONLY_DC_PTU_UART_TFL_DC_PTU_UART_TFL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_TFL_DC_PTU_UART_TFL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_RFC */
#define BTSS_FWONLY_DC_PTU_UART_RFC_DC_PTU_UART_RFC_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_RFC_DC_PTU_UART_RFC_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_ESC */
#define BTSS_FWONLY_DC_PTU_UART_ESC_DC_PTU_UART_ESC_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_ESC_DC_PTU_UART_ESC_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_EXTRA_CTRL */
#define BTSS_FWONLY_DC_PTU_UART_EXTRA_CTRL_DC_PTU_UART_EXTRA_CTRL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_EXTRA_CTRL_DC_PTU_UART_EXTRA_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_TX_FIFO_LEVEL */
#define BTSS_FWONLY_DC_PTU_UART_TX_FIFO_LEVEL_DC_PTU_UART_TX_FIFO_LEVEL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_TX_FIFO_LEVEL_DC_PTU_UART_TX_FIFO_LEVEL_Msk 0xFFFFFFFFUL
/* BTSS_FWONLY.DC_PTU_UART_RX_FIFO_LEVEL */
#define BTSS_FWONLY_DC_PTU_UART_RX_FIFO_LEVEL_DC_PTU_UART_RX_FIFO_LEVEL_Pos 0UL
#define BTSS_FWONLY_DC_PTU_UART_RX_FIFO_LEVEL_DC_PTU_UART_RX_FIFO_LEVEL_Msk 0xFFFFFFFFUL


/* BTSS_SECURE.WDOGLOAD */
#define BTSS_SECURE_WDOGLOAD_WDOGLOAD_Pos       0UL
#define BTSS_SECURE_WDOGLOAD_WDOGLOAD_Msk       0xFFFFFFFFUL
/* BTSS_SECURE.WDOGVALUE */
#define BTSS_SECURE_WDOGVALUE_WDOGVALUE_Pos     0UL
#define BTSS_SECURE_WDOGVALUE_WDOGVALUE_Msk     0xFFFFFFFFUL
/* BTSS_SECURE.WDOGCONTROL */
#define BTSS_SECURE_WDOGCONTROL_WDOGCONTROL_WDOGCONTROL_INTEN_Pos 0UL
#define BTSS_SECURE_WDOGCONTROL_WDOGCONTROL_WDOGCONTROL_INTEN_Msk 0x1UL
#define BTSS_SECURE_WDOGCONTROL_WDOGCONTROL_WDOGCONTROL_RESEN_Pos 1UL
#define BTSS_SECURE_WDOGCONTROL_WDOGCONTROL_WDOGCONTROL_RESEN_Msk 0x2UL
/* BTSS_SECURE.WDOGINTCLR */
#define BTSS_SECURE_WDOGINTCLR_WDOGINTCLR_Pos   0UL
#define BTSS_SECURE_WDOGINTCLR_WDOGINTCLR_Msk   0xFFFFFFFFUL
/* BTSS_SECURE.WDOGRIS */
#define BTSS_SECURE_WDOGRIS_WDOGRIS_Pos         0UL
#define BTSS_SECURE_WDOGRIS_WDOGRIS_Msk         0xFFFFFFFFUL
/* BTSS_SECURE.WDOGMIS */
#define BTSS_SECURE_WDOGMIS_WDOGMIS_Pos         0UL
#define BTSS_SECURE_WDOGMIS_WDOGMIS_Msk         0xFFFFFFFFUL
/* BTSS_SECURE.WDOGLOCK */
#define BTSS_SECURE_WDOGLOCK_WDOGLOCK_WDOGLOCK_WR_EN_STS_Pos 0UL
#define BTSS_SECURE_WDOGLOCK_WDOGLOCK_WDOGLOCK_WR_EN_STS_Msk 0x1UL
#define BTSS_SECURE_WDOGLOCK_WDOGLOCK_WDOGLOCK_WR_EN_Pos 1UL
#define BTSS_SECURE_WDOGLOCK_WDOGLOCK_WDOGLOCK_WR_EN_Msk 0xFFFFFFFEUL
/* BTSS_SECURE.WDOGITCR */
#define BTSS_SECURE_WDOGITCR_WDOGITCR_Pos       0UL
#define BTSS_SECURE_WDOGITCR_WDOGITCR_Msk       0xFFFFFFFFUL
/* BTSS_SECURE.WDOGITOP */
#define BTSS_SECURE_WDOGITOP_WDOGITOP_WDOGITOP_RES_Pos 0UL
#define BTSS_SECURE_WDOGITOP_WDOGITOP_WDOGITOP_RES_Msk 0x1UL
#define BTSS_SECURE_WDOGITOP_WDOGITOP_WDOGITOP_INT_Pos 1UL
#define BTSS_SECURE_WDOGITOP_WDOGITOP_WDOGITOP_INT_Msk 0x2UL
/* BTSS_SECURE.WDOGPERIPHID0 */
#define BTSS_SECURE_WDOGPERIPHID0_WDOGPERIPHID0_Pos 0UL
#define BTSS_SECURE_WDOGPERIPHID0_WDOGPERIPHID0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPERIPHID1 */
#define BTSS_SECURE_WDOGPERIPHID1_WDOGPERIPHID1_Pos 0UL
#define BTSS_SECURE_WDOGPERIPHID1_WDOGPERIPHID1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPERIPHID2 */
#define BTSS_SECURE_WDOGPERIPHID2_WDOGPERIPHID2_Pos 0UL
#define BTSS_SECURE_WDOGPERIPHID2_WDOGPERIPHID2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPERIPHID3 */
#define BTSS_SECURE_WDOGPERIPHID3_WDOGPERIPHID3_Pos 0UL
#define BTSS_SECURE_WDOGPERIPHID3_WDOGPERIPHID3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPCELLID0 */
#define BTSS_SECURE_WDOGPCELLID0_WDOGPCELLID0_Pos 0UL
#define BTSS_SECURE_WDOGPCELLID0_WDOGPCELLID0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPCELLID1 */
#define BTSS_SECURE_WDOGPCELLID1_WDOGPCELLID1_Pos 0UL
#define BTSS_SECURE_WDOGPCELLID1_WDOGPCELLID1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPCELLID2 */
#define BTSS_SECURE_WDOGPCELLID2_WDOGPCELLID2_Pos 0UL
#define BTSS_SECURE_WDOGPCELLID2_WDOGPCELLID2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.WDOGPCELLID3 */
#define BTSS_SECURE_WDOGPCELLID3_WDOGPCELLID3_Pos 0UL
#define BTSS_SECURE_WDOGPCELLID3_WDOGPCELLID3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SR_CLK_STATUS */
#define BTSS_SECURE_SR_CLK_STATUS_SR_CLK_STATUS_Pos 0UL
#define BTSS_SECURE_SR_CLK_STATUS_SR_CLK_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SR_PMU_STATUS */
#define BTSS_SECURE_SR_PMU_STATUS_SR_PMU_STATUS_Pos 0UL
#define BTSS_SECURE_SR_PMU_STATUS_SR_PMU_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SR_PMU_EN */
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_BT_WAKE_INT_EN_Pos 0UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_BT_WAKE_INT_EN_Msk 0x1UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_EXT_WAKE_SOURCE_0_Pos 7UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_EXT_WAKE_SOURCE_0_Msk 0x80UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_WD_NMI_EN_Pos 12UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_WD_NMI_EN_Msk 0x1000UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RPU_WAKE_UP_INT_EN_Pos 13UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RPU_WAKE_UP_INT_EN_Msk 0x2000UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RPU_SLEEP_ABORT_0_Pos 17UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RPU_SLEEP_ABORT_0_Msk 0x20000UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_BT_RESET_INT_EN_Pos 21UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_BT_RESET_INT_EN_Msk 0x200000UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RESERVED_22_Pos 22UL
#define BTSS_SECURE_SR_PMU_EN_SR_PMU_EN_RESERVED_22_Msk 0x400000UL
/* BTSS_SECURE.CR_MSTR_SLEEP_SEL */
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_Pos 0UL
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_Msk 0x3UL
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_DIS_BT_ACCESS_FAIL_INT_Pos 2UL
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_DIS_BT_ACCESS_FAIL_INT_Msk 0x4UL
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_BT_ACCESS_FAIL_NMI_EN_Pos 3UL
#define BTSS_SECURE_CR_MSTR_SLEEP_SEL_CR_MSTR_SLEEP_SEL_BT_ACCESS_FAIL_NMI_EN_Msk 0x8UL
/* BTSS_SECURE.CR_SLEEP_EN */
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_SLEEP_EN_1_Pos 0UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_SLEEP_EN_1_Msk 0x1UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_OSC_PWRDN_1_Pos 1UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_OSC_PWRDN_1_Msk 0x2UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_INT_MASK_1_Pos 2UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_INT_MASK_1_Msk 0x4UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_SLEEP_FOREVER_1_1_Pos 3UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_SLEEP_FOREVER_1_1_Msk 0x8UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_5_4_Pos 4UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_5_4_Msk 0x30UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_6_Pos 6UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_6_Msk 0x40UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_7_Pos 7UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_7_Msk 0x80UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_8_Pos 8UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_8_Msk 0x100UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_9_Pos 9UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_9_Msk 0x200UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_CLK_1M_NAT_SEL_Pos 10UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_CLK_1M_NAT_SEL_Msk 0x400UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_11_Pos 11UL
#define BTSS_SECURE_CR_SLEEP_EN_CR_SLEEP_EN_RESERVED_11_Msk 0x800UL
/* BTSS_SECURE.CR_CLK_DIV_SEL */
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_CLK_DIV_SEL_Pos 0UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_CLK_DIV_SEL_Msk 0xFUL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_PAUSE_CLK_DIV_SEL_Pos 4UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_PAUSE_CLK_DIV_SEL_Msk 0x70UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_FAST_PAUSE_CLK_DIV_SEL_Pos 8UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_FAST_PAUSE_CLK_DIV_SEL_Msk 0xF00UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_CLK_DIV_Pos 12UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_CLK_DIV_Msk 0x1000UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_PAUSE_CLK_DIV_Pos 13UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_PAUSE_CLK_DIV_Msk 0x2000UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_FAST_PAUSE_CLK_DIV_Pos 14UL
#define BTSS_SECURE_CR_CLK_DIV_SEL_CR_CLK_DIV_SEL_BYPASS_FAST_PAUSE_CLK_DIV_Msk 0x4000UL
/* BTSS_SECURE.CR_CLK_SRC_SEL */
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_CLK_SRC_SEL_Pos 0UL
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_CLK_SRC_SEL_Msk 0x3UL
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_XT_DIV1_SEL_Pos 2UL
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_XT_DIV1_SEL_Msk 0xCUL
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_BT_CLK_SRC_SEL_Pos 4UL
#define BTSS_SECURE_CR_CLK_SRC_SEL_CR_CLK_SRC_SEL_BT_CLK_SRC_SEL_Msk 0x30UL
/* BTSS_SECURE.CR_CLK_SWITCH */
#define BTSS_SECURE_CR_CLK_SWITCH_CR_CLK_SWITCH_Pos 0UL
#define BTSS_SECURE_CR_CLK_SWITCH_CR_CLK_SWITCH_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_XTAL_LPO_DIV */
#define BTSS_SECURE_CR_XTAL_LPO_DIV_CR_XTAL_LPO_DIV_Pos 0UL
#define BTSS_SECURE_CR_XTAL_LPO_DIV_CR_XTAL_LPO_DIV_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_XTAL_1M_INT */
#define BTSS_SECURE_CR_XTAL_1M_INT_CR_XTAL_1M_INT_Pos 0UL
#define BTSS_SECURE_CR_XTAL_1M_INT_CR_XTAL_1M_INT_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_XTAL_1M_FRAC */
#define BTSS_SECURE_CR_XTAL_1M_FRAC_CR_XTAL_1M_FRAC_Pos 0UL
#define BTSS_SECURE_CR_XTAL_1M_FRAC_CR_XTAL_1M_FRAC_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_TPORT_CLK_SEL */
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_TPORT_CLK_SEL_Pos 0UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_TPORT_CLK_SEL_Msk 0x3UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_CLK_EN_Pos 2UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_CLK_EN_Msk 0x4UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_CLK_SEL_Pos 3UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_CLK_SEL_Msk 0x8UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_HCLK_EN_Pos 4UL
#define BTSS_SECURE_CR_TPORT_CLK_SEL_CR_TPORT_CLK_SEL_DWP_HCLK_EN_Msk 0x10UL
/* BTSS_SECURE.CR_DAP_CLK_SEL */
#define BTSS_SECURE_CR_DAP_CLK_SEL_CR_DAP_CLK_SEL_Pos 0UL
#define BTSS_SECURE_CR_DAP_CLK_SEL_CR_DAP_CLK_SEL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_GCI_CLK_SEL */
#define BTSS_SECURE_CR_GCI_CLK_SEL_CR_GCI_CLK_SEL_Pos 0UL
#define BTSS_SECURE_CR_GCI_CLK_SEL_CR_GCI_CLK_SEL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PTU_CLK_EN */
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_TPORT_CLK_EN_Pos 0UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_TPORT_CLK_EN_Msk 0x1UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_RESERVED_9_1_Pos 1UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_RESERVED_9_1_Msk 0x3FEUL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_GATE_UART_CLK_EN_Pos 10UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_GATE_UART_CLK_EN_Msk 0x400UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_GATE_UART_CLK_WAKE_Pos 11UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_GATE_UART_CLK_WAKE_Msk 0x800UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_RESERVED_31_12_Pos 12UL
#define BTSS_SECURE_CR_PTU_CLK_EN_CR_PTU_CLK_EN_RESERVED_31_12_Msk 0xFFFFF000UL
/* BTSS_SECURE.CR_BPL_UPI_GATE_CTL */
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_BPL_UPI_GATE_CTL_Pos 0UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_BPL_UPI_GATE_CTL_Msk 0x1UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_APU_GATE_CTL_Pos 1UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_APU_GATE_CTL_Msk 0x2UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLB_UPI_GATE_CTL_Pos 2UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLB_UPI_GATE_CTL_Msk 0x4UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLK_CLB_INV_SEL_Pos 3UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLK_CLB_INV_SEL_Msk 0x8UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLK_CLB_DIV24_SEL_Pos 4UL
#define BTSS_SECURE_CR_BPL_UPI_GATE_CTL_CR_BPL_UPI_GATE_CTL_CLK_CLB_DIV24_SEL_Msk 0x10UL
/* BTSS_SECURE.CR_PTU_CLK_GATE_ON */
#define BTSS_SECURE_CR_PTU_CLK_GATE_ON_CR_PTU_CLK_GATE_ON_Pos 0UL
#define BTSS_SECURE_CR_PTU_CLK_GATE_ON_CR_PTU_CLK_GATE_ON_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PTU_CLK_GATE_OFF */
#define BTSS_SECURE_CR_PTU_CLK_GATE_OFF_CR_PTU_CLK_GATE_OFF_Pos 0UL
#define BTSS_SECURE_CR_PTU_CLK_GATE_OFF_CR_PTU_CLK_GATE_OFF_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_MTU_CLK_EN */
#define BTSS_SECURE_CR_MTU_CLK_EN_CR_MTU_CLK_EN_Pos 0UL
#define BTSS_SECURE_CR_MTU_CLK_EN_CR_MTU_CLK_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_AES_CLK_CFG */
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_CLK_SEL_Pos 0UL
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_CLK_SEL_Msk 0x1UL
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_CLK_CORE_EN_REG_Pos 1UL
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_CLK_CORE_EN_REG_Msk 0x2UL
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_PDS_RESET_EN_REG_Pos 16UL
#define BTSS_SECURE_CR_AES_CLK_CFG_CR_AES_CLK_CFG_AES_PDS_RESET_EN_REG_Msk 0x10000UL
/* BTSS_SECURE.CR_BT_N_DIV */
#define BTSS_SECURE_CR_BT_N_DIV_CR_BT_N_DIV_Pos 0UL
#define BTSS_SECURE_CR_BT_N_DIV_CR_BT_N_DIV_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_BT_M_DIV */
#define BTSS_SECURE_CR_BT_M_DIV_CR_BT_M_DIV_Pos 0UL
#define BTSS_SECURE_CR_BT_M_DIV_CR_BT_M_DIV_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_BT_DIV_EN */
#define BTSS_SECURE_CR_BT_DIV_EN_CR_BT_DIV_EN_Pos 0UL
#define BTSS_SECURE_CR_BT_DIV_EN_CR_BT_DIV_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_BT_DIV_UPDATE */
#define BTSS_SECURE_CR_BT_DIV_UPDATE_CR_BT_DIV_UPDATE_Pos 0UL
#define BTSS_SECURE_CR_BT_DIV_UPDATE_CR_BT_DIV_UPDATE_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.XTAL_STRAP */
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_XTAL_SEL_Pos 0UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_XTAL_SEL_Msk 0xFUL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_EXT_LPO_DETECT_Pos 4UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_EXT_LPO_DETECT_Msk 0x10UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_LPO_XTAL_VALID_Pos 5UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_LPO_XTAL_VALID_Msk 0x20UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_UART_RTS_Pos 6UL
#define BTSS_SECURE_XTAL_STRAP_XTAL_STRAP_UART_RTS_Msk 0x40UL
/* BTSS_SECURE.COEX_RST_CTL */
#define BTSS_SECURE_COEX_RST_CTL_COEX_RST_CTL_Pos 0UL
#define BTSS_SECURE_COEX_RST_CTL_COEX_RST_CTL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SRAM_CLK_GATE_OFF */
#define BTSS_SECURE_SRAM_CLK_GATE_OFF_SRAM_CLK_GATE_OFF_Pos 0UL
#define BTSS_SECURE_SRAM_CLK_GATE_OFF_SRAM_CLK_GATE_OFF_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMAC_CLK_EN */
#define BTSS_SECURE_DMAC_CLK_EN_DMAC_CLK_EN_Pos 0UL
#define BTSS_SECURE_DMAC_CLK_EN_DMAC_CLK_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PTU_TOP_CLK_EN */
#define BTSS_SECURE_PTU_TOP_CLK_EN_PTU_TOP_CLK_EN_Pos 0UL
#define BTSS_SECURE_PTU_TOP_CLK_EN_PTU_TOP_CLK_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SR_XTAL_READY_STATUS */
#define BTSS_SECURE_SR_XTAL_READY_STATUS_SR_XTAL_READY_STATUS_Pos 0UL
#define BTSS_SECURE_SR_XTAL_READY_STATUS_SR_XTAL_READY_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SR_XTAL_READY_INT_EN */
#define BTSS_SECURE_SR_XTAL_READY_INT_EN_SR_XTAL_READY_INT_EN_Pos 0UL
#define BTSS_SECURE_SR_XTAL_READY_INT_EN_SR_XTAL_READY_INT_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_MEM_CTL */
#define BTSS_SECURE_CR_MEM_CTL_CR_MEM_CTL_MEM_CTL_Pos 0UL
#define BTSS_SECURE_CR_MEM_CTL_CR_MEM_CTL_MEM_CTL_Msk 0x3FFUL
#define BTSS_SECURE_CR_MEM_CTL_CR_MEM_CTL_SEL_OCF_Pos 10UL
#define BTSS_SECURE_CR_MEM_CTL_CR_MEM_CTL_SEL_OCF_Msk 0x400UL
/* BTSS_SECURE.CR_PULSE_RESET */
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_0_Pos 0UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_0_Msk 0x1UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_1_Pos 1UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_1_Msk 0x2UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_2_Pos 2UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_2_Msk 0x4UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_3_Pos 3UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_3_Msk 0x8UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_4_Pos 4UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_4_Msk 0x10UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_5_Pos 5UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_5_Msk 0x20UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_6_Pos 6UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_6_Msk 0x40UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_7_Pos 7UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_7_Msk 0x80UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_8_Pos 8UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_8_Msk 0x100UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_9_Pos 9UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_9_Msk 0x200UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_10_Pos 10UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_10_Msk 0x400UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_11_Pos 11UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_11_Msk 0x800UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_12_Pos 12UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_12_Msk 0x1000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_13_Pos 13UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_13_Msk 0x2000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_14_Pos 14UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_14_Msk 0x4000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_15_Pos 15UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_15_Msk 0x8000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_16_Pos 16UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_16_Msk 0x10000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_17_Pos 17UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_17_Msk 0x20000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_18_Pos 18UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_18_Msk 0x40000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_19_Pos 19UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_19_Msk 0x80000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_20_Pos 20UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_20_Msk 0x100000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_21_Pos 21UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_21_Msk 0x200000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_22_Pos 22UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_22_Msk 0x400000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_23_Pos 23UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_23_Msk 0x800000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_24_Pos 24UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_24_Msk 0x1000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_25_Pos 25UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_25_Msk 0x2000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_26_Pos 26UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_26_Msk 0x4000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_27_Pos 27UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_27_Msk 0x8000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_28_Pos 28UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_28_Msk 0x10000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_29_Pos 29UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_29_Msk 0x20000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_30_Pos 30UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_30_Msk 0x40000000UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_31_Pos 31UL
#define BTSS_SECURE_CR_PULSE_RESET_CR_PULSE_RESET_CR_PULSE_RESET_31_Msk 0x80000000UL
/* BTSS_SECURE.CR_PULSE_RESET_PERI */
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_0_Pos 0UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_0_Msk 0x1UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_1_Pos 1UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_1_Msk 0x2UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_2_Pos 2UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_2_Msk 0x4UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_3_Pos 3UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_3_Msk 0x8UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_4_Pos 4UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_4_Msk 0x10UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_5_Pos 5UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_5_Msk 0x20UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_6_Pos 6UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_6_Msk 0x40UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_7_Pos 7UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_7_Msk 0x80UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_8_Pos 8UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_8_Msk 0x100UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_9_Pos 9UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_9_Msk 0x200UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_10_Pos 10UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_10_Msk 0x400UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_11_Pos 11UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_11_Msk 0x800UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_12_Pos 12UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_12_Msk 0x1000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_13_Pos 13UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_13_Msk 0x2000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_14_Pos 14UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_14_Msk 0x4000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_15_Pos 15UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_15_Msk 0x8000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_16_Pos 16UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_16_Msk 0x10000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_17_Pos 17UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_17_Msk 0x20000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_18_Pos 18UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_18_Msk 0x40000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_19_Pos 19UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_19_Msk 0x80000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_20_Pos 20UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_20_Msk 0x100000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_21_Pos 21UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_21_Msk 0x200000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_22_Pos 22UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_22_Msk 0x400000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_23_Pos 23UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_23_Msk 0x800000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_24_Pos 24UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_24_Msk 0x1000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_25_Pos 25UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_25_Msk 0x2000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_26_Pos 26UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_26_Msk 0x4000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_27_Pos 27UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_27_Msk 0x8000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_28_Pos 28UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_28_Msk 0x10000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_29_Pos 29UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_29_Msk 0x20000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_30_Pos 30UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_30_Msk 0x40000000UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_31_Pos 31UL
#define BTSS_SECURE_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_CR_PULSE_RESET_PERI_31_Msk 0x80000000UL
/* BTSS_SECURE.CR_LEVEL_RESET */
#define BTSS_SECURE_CR_LEVEL_RESET_CR_LEVEL_RESET_Pos 0UL
#define BTSS_SECURE_CR_LEVEL_RESET_CR_LEVEL_RESET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_LEVEL_RESET_PERI */
#define BTSS_SECURE_CR_LEVEL_RESET_PERI_CR_LEVEL_RESET_PERI_Pos 0UL
#define BTSS_SECURE_CR_LEVEL_RESET_PERI_CR_LEVEL_RESET_PERI_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_WAKE_INT_EN */
#define BTSS_SECURE_CR_WAKE_INT_EN_CR_WAKE_INT_EN_Pos 0UL
#define BTSS_SECURE_CR_WAKE_INT_EN_CR_WAKE_INT_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CPU_INT_RAW_0 */
#define BTSS_SECURE_CPU_INT_RAW_0_CPU_INT_RAW_0_CPU_INT_RAW_015_000_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_0_CPU_INT_RAW_0_CPU_INT_RAW_015_000_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_0_CPU_INT_RAW_0_CPU_INT_RAW_031_016_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_0_CPU_INT_RAW_0_CPU_INT_RAW_031_016_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_1 */
#define BTSS_SECURE_CPU_INT_RAW_1_CPU_INT_RAW_1_CPU_INT_RAW_047_032_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_1_CPU_INT_RAW_1_CPU_INT_RAW_047_032_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_1_CPU_INT_RAW_1_CPU_INT_RAW_063_048_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_1_CPU_INT_RAW_1_CPU_INT_RAW_063_048_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_2 */
#define BTSS_SECURE_CPU_INT_RAW_2_CPU_INT_RAW_2_CPU_INT_RAW_079_064_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_2_CPU_INT_RAW_2_CPU_INT_RAW_079_064_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_2_CPU_INT_RAW_2_CPU_INT_RAW_095_080_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_2_CPU_INT_RAW_2_CPU_INT_RAW_095_080_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_3 */
#define BTSS_SECURE_CPU_INT_RAW_3_CPU_INT_RAW_3_CPU_INT_RAW_111_096_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_3_CPU_INT_RAW_3_CPU_INT_RAW_111_096_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_3_CPU_INT_RAW_3_CPU_INT_RAW_127_112_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_3_CPU_INT_RAW_3_CPU_INT_RAW_127_112_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_4 */
#define BTSS_SECURE_CPU_INT_RAW_4_CPU_INT_RAW_4_CPU_INT_RAW_143_128_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_4_CPU_INT_RAW_4_CPU_INT_RAW_143_128_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_4_CPU_INT_RAW_4_CPU_INT_RAW_159_144_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_4_CPU_INT_RAW_4_CPU_INT_RAW_159_144_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_5 */
#define BTSS_SECURE_CPU_INT_RAW_5_CPU_INT_RAW_5_CPU_INT_RAW_175_160_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_5_CPU_INT_RAW_5_CPU_INT_RAW_175_160_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_5_CPU_INT_RAW_5_CPU_INT_RAW_191_176_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_5_CPU_INT_RAW_5_CPU_INT_RAW_191_176_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_6 */
#define BTSS_SECURE_CPU_INT_RAW_6_CPU_INT_RAW_6_CPU_INT_RAW_207_192_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_6_CPU_INT_RAW_6_CPU_INT_RAW_207_192_Msk 0xFFFFUL
#define BTSS_SECURE_CPU_INT_RAW_6_CPU_INT_RAW_6_CPU_INT_RAW_223_208_Pos 16UL
#define BTSS_SECURE_CPU_INT_RAW_6_CPU_INT_RAW_6_CPU_INT_RAW_223_208_Msk 0xFFFF0000UL
/* BTSS_SECURE.CPU_INT_RAW_7 */
#define BTSS_SECURE_CPU_INT_RAW_7_CPU_INT_RAW_7_Pos 0UL
#define BTSS_SECURE_CPU_INT_RAW_7_CPU_INT_RAW_7_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEC_CFG_FW_LOCK */
#define BTSS_SECURE_SEC_CFG_FW_LOCK_SEC_CFG_FW_LOCK_Pos 0UL
#define BTSS_SECURE_SEC_CFG_FW_LOCK_SEC_CFG_FW_LOCK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BT_SCH_RAM_INTF */
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_SYS_RAM_WR_DIS_Pos 0UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_SYS_RAM_WR_DIS_Msk 0x1UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_SYS_RAM_RD_DIS_Pos 1UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_SYS_RAM_RD_DIS_Msk 0x2UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_DAT_RAM_WR_DIS_Pos 2UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_DAT_RAM_WR_DIS_Msk 0x4UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_DAT_RAM_RD_DIS_Pos 3UL
#define BTSS_SECURE_BT_SCH_RAM_INTF_BT_SCH_RAM_INTF_BT_SCH_DAT_RAM_RD_DIS_Msk 0x8UL
/* BTSS_SECURE.MCUSS_SEC_CTRL */
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_ROM_UNLOCK_Pos 0UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_ROM_UNLOCK_Msk 0x1UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_BTSS_UNLOCK_Pos 1UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_BTSS_UNLOCK_Msk 0x2UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_SEC_UNLOCK_Pos 2UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_SEC_UNLOCK_Msk 0x4UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_DATA_RAM_UNLOCK_Pos 3UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_DATA_RAM_UNLOCK_Msk 0x8UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_DEBUGGER_UNLOCK_Pos 4UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_DEBUGGER_UNLOCK_Msk 0x10UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_EXTHOST_UNLOCK_Pos 5UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_EXTHOST_UNLOCK_Msk 0x20UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_TEST_DISABLE_Pos 6UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_TEST_DISABLE_Msk 0xC0UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_DEBUG_DISABLE_Pos 8UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_DEBUG_DISABLE_Msk 0x300UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_EXTHOST_DISABLE_Pos 10UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_CONN_EXTHOST_DISABLE_Msk 0xC00UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_KEY_STRUCT_MODE_Pos 12UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_TEST_KEY_STRUCT_MODE_Msk 0x1000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_PROTECTION_CONTEXT_Pos 16UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_PROTECTION_CONTEXT_Msk 0xF0000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_ROM_EN_Pos 20UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_ROM_EN_Msk 0x100000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_BTSS_EN_Pos 21UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_BTSS_EN_Msk 0x200000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_SEC_EN_Pos 22UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_SEC_EN_Msk 0x400000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_DATA_RAM_EN_Pos 23UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_MCU_ACCESS_DATA_RAM_EN_Msk 0x800000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_DEBUGGER_EN_Pos 24UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_DEBUGGER_EN_Msk 0x1000000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_EXTHOST_EN_Pos 25UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BTSS_EXTHOST_EN_Msk 0x2000000UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BT2MCU_PRIVILEGED_MASK_Pos 26UL
#define BTSS_SECURE_MCUSS_SEC_CTRL_MCUSS_SEC_CTRL_BT2MCU_PRIVILEGED_MASK_Msk 0xFC000000UL
/* BTSS_SECURE.MXIPC_SELF_TEST */
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MXIPC_SELF_TEST_EN_Pos 0UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MXIPC_SELF_TEST_EN_Msk 0x1UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_PRIVILEGED_Pos 2UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_PRIVILEGED_Msk 0x4UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_NONSEC_Pos 3UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_NONSEC_Msk 0x8UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_PROTECTION_CONTEXT_Pos 4UL
#define BTSS_SECURE_MXIPC_SELF_TEST_MXIPC_SELF_TEST_MCUSS_PROTECTION_CONTEXT_Msk 0xF0UL
/* BTSS_SECURE.WDOG_AUTO_HALT */
#define BTSS_SECURE_WDOG_AUTO_HALT_WDOG_AUTO_HALT_Pos 0UL
#define BTSS_SECURE_WDOG_AUTO_HALT_WDOG_AUTO_HALT_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CLOCK_GATING_DISABLE */
#define BTSS_SECURE_CLOCK_GATING_DISABLE_CLOCK_GATING_DISABLE_Pos 0UL
#define BTSS_SECURE_CLOCK_GATING_DISABLE_CLOCK_GATING_DISABLE_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.ROM_MPC_R0_BASE */
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_PRIVILEGED_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_PRIVILEGED_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_XOM_Pos 1UL
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_XOM_Msk 0x2UL
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_ROM_MPC_R0_BASE_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_R0_LAST */
#define BTSS_SECURE_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_ROM_MPC_R0_EN_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_ROM_MPC_R0_EN_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_ROM_MPC_R0_LAST_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_R1_BASE */
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_PRIVILEGED_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_PRIVILEGED_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_XOM_Pos 1UL
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_XOM_Msk 0x2UL
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_ROM_MPC_R1_BASE_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_R1_LAST */
#define BTSS_SECURE_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_ROM_MPC_R1_EN_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_ROM_MPC_R1_EN_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_ROM_MPC_R1_LAST_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_R2_BASE */
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_PRIVILEGED_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_PRIVILEGED_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_XOM_Pos 1UL
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_XOM_Msk 0x2UL
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_ROM_MPC_R2_BASE_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_R2_LAST */
#define BTSS_SECURE_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_ROM_MPC_R2_EN_Pos 0UL
#define BTSS_SECURE_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_ROM_MPC_R2_EN_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_Pos 2UL
#define BTSS_SECURE_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_ROM_MPC_R2_LAST_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.PRC_MPC_R0_BASE */
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_PRIVILEGED_Pos 0UL
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_PRIVILEGED_Msk 0x1UL
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_XOM_Pos 1UL
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_XOM_Msk 0x2UL
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_Pos 2UL
#define BTSS_SECURE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_PRC_MPC_R0_BASE_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.PRC_MPC_R0_LAST */
#define BTSS_SECURE_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_PRC_MPC_R0_EN_Pos 0UL
#define BTSS_SECURE_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_PRC_MPC_R0_EN_Msk 0x1UL
#define BTSS_SECURE_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_Pos 2UL
#define BTSS_SECURE_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_PRC_MPC_R0_LAST_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.PRC_MPC_R1_BASE */
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_PRIVILEGED_Pos 0UL
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_PRIVILEGED_Msk 0x1UL
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_XOM_Pos 1UL
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_XOM_Msk 0x2UL
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_Pos 2UL
#define BTSS_SECURE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_PRC_MPC_R1_BASE_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.PRC_MPC_R1_LAST */
#define BTSS_SECURE_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_PRC_MPC_R1_EN_Pos 0UL
#define BTSS_SECURE_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_PRC_MPC_R1_EN_Msk 0x1UL
#define BTSS_SECURE_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_Pos 2UL
#define BTSS_SECURE_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_PRC_MPC_R1_LAST_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.ROM_MPC_ERR_STATUS */
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_ALL_ST_Pos 0UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_ALL_ST_Msk 0x1UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_PVG_ST_Pos 1UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_PVG_ST_Msk 0x2UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_XOM_ST_Pos 2UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_XOM_ST_Msk 0x4UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_SEC_ST_Pos 3UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_SEC_ST_Msk 0x8UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R0_ERR_Pos 4UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R0_ERR_Msk 0x10UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R1_ERR_Pos 5UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R1_ERR_Msk 0x20UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R2_ERR_Pos 6UL
#define BTSS_SECURE_ROM_MPC_ERR_STATUS_ROM_MPC_ERR_STATUS_ROM_MPC_R2_ERR_Msk 0x40UL
/* BTSS_SECURE.PRC_MPC_ERR_STATUS */
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_ALL_ST_Pos 0UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_ALL_ST_Msk 0x1UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_PVG_ST_Pos 1UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_PVG_ST_Msk 0x2UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_XOM_ST_Pos 2UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_XOM_ST_Msk 0x4UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_SEC_ST_Pos 3UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_SEC_ST_Msk 0x8UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_R0_ERR_Pos 4UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_R0_ERR_Msk 0x10UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_R1_ERR_Pos 5UL
#define BTSS_SECURE_PRC_MPC_ERR_STATUS_PRC_MPC_ERR_STATUS_PRC_MPC_R1_ERR_Msk 0x20UL
/* BTSS_SECURE.PRIVILEGED_SLV_EN */
#define BTSS_SECURE_PRIVILEGED_SLV_EN_PRIVILEGED_SLV_EN_Pos 0UL
#define BTSS_SECURE_PRIVILEGED_SLV_EN_PRIVILEGED_SLV_EN_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY1_P0 */
#define BTSS_SECURE_BTSS_KEY1_P0_BTSS_KEY1_P0_Pos 0UL
#define BTSS_SECURE_BTSS_KEY1_P0_BTSS_KEY1_P0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY1_P1 */
#define BTSS_SECURE_BTSS_KEY1_P1_BTSS_KEY1_P1_Pos 0UL
#define BTSS_SECURE_BTSS_KEY1_P1_BTSS_KEY1_P1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY1_P2 */
#define BTSS_SECURE_BTSS_KEY1_P2_BTSS_KEY1_P2_Pos 0UL
#define BTSS_SECURE_BTSS_KEY1_P2_BTSS_KEY1_P2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY1_P3 */
#define BTSS_SECURE_BTSS_KEY1_P3_BTSS_KEY1_P3_Pos 0UL
#define BTSS_SECURE_BTSS_KEY1_P3_BTSS_KEY1_P3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY2_P0 */
#define BTSS_SECURE_BTSS_KEY2_P0_BTSS_KEY2_P0_Pos 0UL
#define BTSS_SECURE_BTSS_KEY2_P0_BTSS_KEY2_P0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY2_P1 */
#define BTSS_SECURE_BTSS_KEY2_P1_BTSS_KEY2_P1_Pos 0UL
#define BTSS_SECURE_BTSS_KEY2_P1_BTSS_KEY2_P1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY2_P2 */
#define BTSS_SECURE_BTSS_KEY2_P2_BTSS_KEY2_P2_Pos 0UL
#define BTSS_SECURE_BTSS_KEY2_P2_BTSS_KEY2_P2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.BTSS_KEY2_P3 */
#define BTSS_SECURE_BTSS_KEY2_P3_BTSS_KEY2_P3_Pos 0UL
#define BTSS_SECURE_BTSS_KEY2_P3_BTSS_KEY2_P3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEC_CFG_SPARE_0 */
#define BTSS_SECURE_SEC_CFG_SPARE_0_SEC_CFG_SPARE_0_Pos 0UL
#define BTSS_SECURE_SEC_CFG_SPARE_0_SEC_CFG_SPARE_0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEC_CFG_SPARE_1 */
#define BTSS_SECURE_SEC_CFG_SPARE_1_SEC_CFG_SPARE_1_Pos 0UL
#define BTSS_SECURE_SEC_CFG_SPARE_1_SEC_CFG_SPARE_1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_BRK_OUT0_ADR */
#define BTSS_SECURE_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT0_ADR_PRC_BRK_OUT0_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1_ADR_PRC_BRK_OUT1_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2_ADR_PRC_BRK_OUT2_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3_ADR_PRC_BRK_OUT3_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4_ADR_PRC_BRK_OUT4_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5_ADR_PRC_BRK_OUT5_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6_ADR_PRC_BRK_OUT6_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7_ADR_PRC_BRK_OUT7_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT8_ADR */
#define BTSS_SECURE_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT8_ADR_PRC_BRK_OUT8_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT9_ADR */
#define BTSS_SECURE_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT9_ADR_PRC_BRK_OUT9_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTA_ADR */
#define BTSS_SECURE_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTA_ADR_PRC_BRK_OUTA_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTB_ADR */
#define BTSS_SECURE_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTB_ADR_PRC_BRK_OUTB_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTC_ADR */
#define BTSS_SECURE_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTC_ADR_PRC_BRK_OUTC_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTD_ADR */
#define BTSS_SECURE_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTD_ADR_PRC_BRK_OUTD_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTE_ADR */
#define BTSS_SECURE_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTE_ADR_PRC_BRK_OUTE_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUTF_ADR */
#define BTSS_SECURE_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUTF_ADR_PRC_BRK_OUTF_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT10_ADR */
#define BTSS_SECURE_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT10_ADR_PRC_BRK_OUT10_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT11_ADR */
#define BTSS_SECURE_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT11_ADR_PRC_BRK_OUT11_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT12_ADR */
#define BTSS_SECURE_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT12_ADR_PRC_BRK_OUT12_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT13_ADR */
#define BTSS_SECURE_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT13_ADR_PRC_BRK_OUT13_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT14_ADR */
#define BTSS_SECURE_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT14_ADR_PRC_BRK_OUT14_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT15_ADR */
#define BTSS_SECURE_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT15_ADR_PRC_BRK_OUT15_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT16_ADR */
#define BTSS_SECURE_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT16_ADR_PRC_BRK_OUT16_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT17_ADR */
#define BTSS_SECURE_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT17_ADR_PRC_BRK_OUT17_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT18_ADR */
#define BTSS_SECURE_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT18_ADR_PRC_BRK_OUT18_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT19_ADR */
#define BTSS_SECURE_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT19_ADR_PRC_BRK_OUT19_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1A_ADR_PRC_BRK_OUT1A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1B_ADR_PRC_BRK_OUT1B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1C_ADR_PRC_BRK_OUT1C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1D_ADR_PRC_BRK_OUT1D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1E_ADR_PRC_BRK_OUT1E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT1F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT1F_ADR_PRC_BRK_OUT1F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT20_ADR */
#define BTSS_SECURE_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT20_ADR_PRC_BRK_OUT20_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT21_ADR */
#define BTSS_SECURE_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT21_ADR_PRC_BRK_OUT21_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT22_ADR */
#define BTSS_SECURE_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT22_ADR_PRC_BRK_OUT22_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT23_ADR */
#define BTSS_SECURE_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT23_ADR_PRC_BRK_OUT23_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT24_ADR */
#define BTSS_SECURE_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT24_ADR_PRC_BRK_OUT24_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT25_ADR */
#define BTSS_SECURE_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT25_ADR_PRC_BRK_OUT25_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT26_ADR */
#define BTSS_SECURE_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT26_ADR_PRC_BRK_OUT26_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT27_ADR */
#define BTSS_SECURE_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT27_ADR_PRC_BRK_OUT27_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT28_ADR */
#define BTSS_SECURE_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT28_ADR_PRC_BRK_OUT28_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT29_ADR */
#define BTSS_SECURE_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT29_ADR_PRC_BRK_OUT29_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2A_ADR_PRC_BRK_OUT2A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2B_ADR_PRC_BRK_OUT2B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2C_ADR_PRC_BRK_OUT2C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2D_ADR_PRC_BRK_OUT2D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2E_ADR_PRC_BRK_OUT2E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT2F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT2F_ADR_PRC_BRK_OUT2F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT30_ADR */
#define BTSS_SECURE_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT30_ADR_PRC_BRK_OUT30_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT31_ADR */
#define BTSS_SECURE_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT31_ADR_PRC_BRK_OUT31_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT32_ADR */
#define BTSS_SECURE_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT32_ADR_PRC_BRK_OUT32_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT33_ADR */
#define BTSS_SECURE_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT33_ADR_PRC_BRK_OUT33_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT34_ADR */
#define BTSS_SECURE_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT34_ADR_PRC_BRK_OUT34_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT35_ADR */
#define BTSS_SECURE_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT35_ADR_PRC_BRK_OUT35_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT36_ADR */
#define BTSS_SECURE_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT36_ADR_PRC_BRK_OUT36_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT37_ADR */
#define BTSS_SECURE_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT37_ADR_PRC_BRK_OUT37_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT38_ADR */
#define BTSS_SECURE_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT38_ADR_PRC_BRK_OUT38_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT39_ADR */
#define BTSS_SECURE_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT39_ADR_PRC_BRK_OUT39_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3A_ADR_PRC_BRK_OUT3A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3B_ADR_PRC_BRK_OUT3B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3C_ADR_PRC_BRK_OUT3C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3D_ADR_PRC_BRK_OUT3D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3E_ADR_PRC_BRK_OUT3E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT3F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT3F_ADR_PRC_BRK_OUT3F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT40_ADR */
#define BTSS_SECURE_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT40_ADR_PRC_BRK_OUT40_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT41_ADR */
#define BTSS_SECURE_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT41_ADR_PRC_BRK_OUT41_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT42_ADR */
#define BTSS_SECURE_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT42_ADR_PRC_BRK_OUT42_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT43_ADR */
#define BTSS_SECURE_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT43_ADR_PRC_BRK_OUT43_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT44_ADR */
#define BTSS_SECURE_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT44_ADR_PRC_BRK_OUT44_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT45_ADR */
#define BTSS_SECURE_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT45_ADR_PRC_BRK_OUT45_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT46_ADR */
#define BTSS_SECURE_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT46_ADR_PRC_BRK_OUT46_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT47_ADR */
#define BTSS_SECURE_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT47_ADR_PRC_BRK_OUT47_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT48_ADR */
#define BTSS_SECURE_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT48_ADR_PRC_BRK_OUT48_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT49_ADR */
#define BTSS_SECURE_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT49_ADR_PRC_BRK_OUT49_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4A_ADR_PRC_BRK_OUT4A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4B_ADR_PRC_BRK_OUT4B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4C_ADR_PRC_BRK_OUT4C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4D_ADR_PRC_BRK_OUT4D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4E_ADR_PRC_BRK_OUT4E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT4F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT4F_ADR_PRC_BRK_OUT4F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT50_ADR */
#define BTSS_SECURE_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT50_ADR_PRC_BRK_OUT50_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT51_ADR */
#define BTSS_SECURE_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT51_ADR_PRC_BRK_OUT51_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT52_ADR */
#define BTSS_SECURE_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT52_ADR_PRC_BRK_OUT52_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT53_ADR */
#define BTSS_SECURE_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT53_ADR_PRC_BRK_OUT53_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT54_ADR */
#define BTSS_SECURE_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT54_ADR_PRC_BRK_OUT54_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT55_ADR */
#define BTSS_SECURE_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT55_ADR_PRC_BRK_OUT55_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT56_ADR */
#define BTSS_SECURE_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT56_ADR_PRC_BRK_OUT56_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT57_ADR */
#define BTSS_SECURE_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT57_ADR_PRC_BRK_OUT57_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT58_ADR */
#define BTSS_SECURE_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT58_ADR_PRC_BRK_OUT58_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT59_ADR */
#define BTSS_SECURE_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT59_ADR_PRC_BRK_OUT59_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5A_ADR_PRC_BRK_OUT5A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5B_ADR_PRC_BRK_OUT5B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5C_ADR_PRC_BRK_OUT5C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5D_ADR_PRC_BRK_OUT5D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5E_ADR_PRC_BRK_OUT5E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT5F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT5F_ADR_PRC_BRK_OUT5F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT60_ADR */
#define BTSS_SECURE_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT60_ADR_PRC_BRK_OUT60_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT61_ADR */
#define BTSS_SECURE_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT61_ADR_PRC_BRK_OUT61_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT62_ADR */
#define BTSS_SECURE_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT62_ADR_PRC_BRK_OUT62_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT63_ADR */
#define BTSS_SECURE_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT63_ADR_PRC_BRK_OUT63_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT64_ADR */
#define BTSS_SECURE_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT64_ADR_PRC_BRK_OUT64_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT65_ADR */
#define BTSS_SECURE_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT65_ADR_PRC_BRK_OUT65_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT66_ADR */
#define BTSS_SECURE_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT66_ADR_PRC_BRK_OUT66_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT67_ADR */
#define BTSS_SECURE_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT67_ADR_PRC_BRK_OUT67_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT68_ADR */
#define BTSS_SECURE_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT68_ADR_PRC_BRK_OUT68_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT69_ADR */
#define BTSS_SECURE_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT69_ADR_PRC_BRK_OUT69_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6A_ADR_PRC_BRK_OUT6A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6B_ADR_PRC_BRK_OUT6B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6C_ADR_PRC_BRK_OUT6C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6D_ADR_PRC_BRK_OUT6D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6E_ADR_PRC_BRK_OUT6E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT6F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT6F_ADR_PRC_BRK_OUT6F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT70_ADR */
#define BTSS_SECURE_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT70_ADR_PRC_BRK_OUT70_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT71_ADR */
#define BTSS_SECURE_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT71_ADR_PRC_BRK_OUT71_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT72_ADR */
#define BTSS_SECURE_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT72_ADR_PRC_BRK_OUT72_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT73_ADR */
#define BTSS_SECURE_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT73_ADR_PRC_BRK_OUT73_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT74_ADR */
#define BTSS_SECURE_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT74_ADR_PRC_BRK_OUT74_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT75_ADR */
#define BTSS_SECURE_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT75_ADR_PRC_BRK_OUT75_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT76_ADR */
#define BTSS_SECURE_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT76_ADR_PRC_BRK_OUT76_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT77_ADR */
#define BTSS_SECURE_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT77_ADR_PRC_BRK_OUT77_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT78_ADR */
#define BTSS_SECURE_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT78_ADR_PRC_BRK_OUT78_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT79_ADR */
#define BTSS_SECURE_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT79_ADR_PRC_BRK_OUT79_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7A_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7A_ADR_PRC_BRK_OUT7A_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7B_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7B_ADR_PRC_BRK_OUT7B_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7C_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7C_ADR_PRC_BRK_OUT7C_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7D_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7D_ADR_PRC_BRK_OUT7D_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7E_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7E_ADR_PRC_BRK_OUT7E_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_BRK_OUT7F_ADR */
#define BTSS_SECURE_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_Pos 0UL
#define BTSS_SECURE_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_BRK_OUT7F_ADR_PRC_BRK_OUT7F_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_PATCH_REG_EN0 */
#define BTSS_SECURE_PRC_PATCH_REG_EN0_PRC_PATCH_REG_EN0_Pos 0UL
#define BTSS_SECURE_PRC_PATCH_REG_EN0_PRC_PATCH_REG_EN0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_PATCH_REG_EN1 */
#define BTSS_SECURE_PRC_PATCH_REG_EN1_PRC_PATCH_REG_EN1_Pos 0UL
#define BTSS_SECURE_PRC_PATCH_REG_EN1_PRC_PATCH_REG_EN1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_PATCH_REG_EN2 */
#define BTSS_SECURE_PRC_PATCH_REG_EN2_PRC_PATCH_REG_EN2_Pos 0UL
#define BTSS_SECURE_PRC_PATCH_REG_EN2_PRC_PATCH_REG_EN2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_PATCH_REG_EN3 */
#define BTSS_SECURE_PRC_PATCH_REG_EN3_PRC_PATCH_REG_EN3_Pos 0UL
#define BTSS_SECURE_PRC_PATCH_REG_EN3_PRC_PATCH_REG_EN3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_DPATCH_EN_ADR */
#define BTSS_SECURE_PRC_DPATCH_EN_ADR_PRC_DPATCH_EN_ADR_PATCH_DPAT_EN_Pos 0UL
#define BTSS_SECURE_PRC_DPATCH_EN_ADR_PRC_DPATCH_EN_ADR_PATCH_DPAT_EN_Msk 0xFFUL
#define BTSS_SECURE_PRC_DPATCH_EN_ADR_PRC_DPATCH_EN_ADR_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRC_DPATCH_EN_ADR_PRC_DPATCH_EN_ADR_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRC_DATA_BRK0_ADR */
#define BTSS_SECURE_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_Pos 0UL
#define BTSS_SECURE_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_DATA_BRK0_ADR_PRC_DATA_BRK0_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_DATA_BRK1_ADR */
#define BTSS_SECURE_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_Pos 0UL
#define BTSS_SECURE_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_DATA_BRK1_ADR_PRC_DATA_BRK1_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_DATA_BRK2_ADR */
#define BTSS_SECURE_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_Pos 0UL
#define BTSS_SECURE_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_DATA_BRK2_ADR_PRC_DATA_BRK2_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_DATA_BRK3_ADR */
#define BTSS_SECURE_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_Pos 0UL
#define BTSS_SECURE_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_Msk 0x7FFFFUL
#define BTSS_SECURE_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_ADR_RESERVED_31TO19_Pos 19UL
#define BTSS_SECURE_PRC_DATA_BRK3_ADR_PRC_DATA_BRK3_ADR_RESERVED_31TO19_Msk 0xFFF80000UL
/* BTSS_SECURE.PRC_DATA_PAT0_ADR */
#define BTSS_SECURE_PRC_DATA_PAT0_ADR_PRC_DATA_PAT0_ADR_Pos 0UL
#define BTSS_SECURE_PRC_DATA_PAT0_ADR_PRC_DATA_PAT0_ADR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_DATA_PAT1_ADR */
#define BTSS_SECURE_PRC_DATA_PAT1_ADR_PRC_DATA_PAT1_ADR_Pos 0UL
#define BTSS_SECURE_PRC_DATA_PAT1_ADR_PRC_DATA_PAT1_ADR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_DATA_PAT2_ADR */
#define BTSS_SECURE_PRC_DATA_PAT2_ADR_PRC_DATA_PAT2_ADR_Pos 0UL
#define BTSS_SECURE_PRC_DATA_PAT2_ADR_PRC_DATA_PAT2_ADR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRC_DATA_PAT3_ADR */
#define BTSS_SECURE_PRC_DATA_PAT3_ADR_PRC_DATA_PAT3_ADR_Pos 0UL
#define BTSS_SECURE_PRC_DATA_PAT3_ADR_PRC_DATA_PAT3_ADR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.PRCPROTECTION_ADR */
#define BTSS_SECURE_PRCPROTECTION_ADR_PRCPROTECTION_ADR_PRCPROTECTION_Pos 0UL
#define BTSS_SECURE_PRCPROTECTION_ADR_PRCPROTECTION_ADR_PRCPROTECTION_Msk 0x1UL
#define BTSS_SECURE_PRCPROTECTION_ADR_PRCPROTECTION_ADR_RESERVED_31TO1_Pos 1UL
#define BTSS_SECURE_PRCPROTECTION_ADR_PRCPROTECTION_ADR_RESERVED_31TO1_Msk 0xFFFFFFFEUL
/* BTSS_SECURE.PRCPERIPHID0 */
#define BTSS_SECURE_PRCPERIPHID0_PRCPERIPHID0_PRCPERIPHID0_Pos 0UL
#define BTSS_SECURE_PRCPERIPHID0_PRCPERIPHID0_PRCPERIPHID0_Msk 0xFFUL
#define BTSS_SECURE_PRCPERIPHID0_PRCPERIPHID0_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPERIPHID0_PRCPERIPHID0_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPERIPHID1 */
#define BTSS_SECURE_PRCPERIPHID1_PRCPERIPHID1_PRCPERIPHID1_Pos 0UL
#define BTSS_SECURE_PRCPERIPHID1_PRCPERIPHID1_PRCPERIPHID1_Msk 0xFFUL
#define BTSS_SECURE_PRCPERIPHID1_PRCPERIPHID1_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPERIPHID1_PRCPERIPHID1_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPERIPHID2 */
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_PRCPERIPHID2_Pos 0UL
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_PRCPERIPHID2_Msk 0xFUL
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_REVISION_Pos 4UL
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_REVISION_Msk 0xF0UL
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPERIPHID2_PRCPERIPHID2_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPERIPHID3 */
#define BTSS_SECURE_PRCPERIPHID3_PRCPERIPHID3_PRCPERIPHID3_Pos 0UL
#define BTSS_SECURE_PRCPERIPHID3_PRCPERIPHID3_PRCPERIPHID3_Msk 0xFFUL
#define BTSS_SECURE_PRCPERIPHID3_PRCPERIPHID3_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPERIPHID3_PRCPERIPHID3_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPCELLID0 */
#define BTSS_SECURE_PRCPCELLID0_PRCPCELLID0_PRCPCELLID0_Pos 0UL
#define BTSS_SECURE_PRCPCELLID0_PRCPCELLID0_PRCPCELLID0_Msk 0xFFUL
#define BTSS_SECURE_PRCPCELLID0_PRCPCELLID0_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPCELLID0_PRCPCELLID0_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPCELLID1 */
#define BTSS_SECURE_PRCPCELLID1_PRCPCELLID1_PRCPCELLID1_Pos 0UL
#define BTSS_SECURE_PRCPCELLID1_PRCPCELLID1_PRCPCELLID1_Msk 0xFFUL
#define BTSS_SECURE_PRCPCELLID1_PRCPCELLID1_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPCELLID1_PRCPCELLID1_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPCELLID2 */
#define BTSS_SECURE_PRCPCELLID2_PRCPCELLID2_PRCPCELLID2_Pos 0UL
#define BTSS_SECURE_PRCPCELLID2_PRCPCELLID2_PRCPCELLID2_Msk 0xFFUL
#define BTSS_SECURE_PRCPCELLID2_PRCPCELLID2_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPCELLID2_PRCPCELLID2_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.PRCPCELLID3 */
#define BTSS_SECURE_PRCPCELLID3_PRCPCELLID3_PRCPCELLID3_Pos 0UL
#define BTSS_SECURE_PRCPCELLID3_PRCPCELLID3_PRCPCELLID3_Msk 0xFFUL
#define BTSS_SECURE_PRCPCELLID3_PRCPCELLID3_RESERVED_31TO8_Pos 8UL
#define BTSS_SECURE_PRCPCELLID3_PRCPCELLID3_RESERVED_31TO8_Msk 0xFFFFFF00UL
/* BTSS_SECURE.CORECAPABILITIES0 */
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_COREREV_0_Pos 0UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_COREREV_0_Msk 0xFFUL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_ONCHIPIPS_8_Pos 8UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_ONCHIPIPS_8_Msk 0xFF00UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_OFFCHIPIPS_16_Pos 16UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_OFFCHIPIPS_16_Msk 0xFF0000UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_MYID_24_Pos 24UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_MYID_24_Msk 0x7000000UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_NUMOFSEMAPHORE_27_Pos 27UL
#define BTSS_SECURE_CORECAPABILITIES0_CORECAPABILITIES0_NUMOFSEMAPHORE_27_Msk 0xF8000000UL
/* BTSS_SECURE.CORECAPABILITIES1 */
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_MAXNUMOFGPIOS_0_Pos 0UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_MAXNUMOFGPIOS_0_Msk 0xFUL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_INBANDINTERRUPTSUPPORTED_4_Pos 4UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_INBANDINTERRUPTSUPPORTED_4_Msk 0x10UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_RESERVED_5_Pos 5UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_RESERVED_5_Msk 0xE0UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMCHIPCONTROLREG_8_Pos 8UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMCHIPCONTROLREG_8_Msk 0xF00UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMCHIPSTATUSREG_12_Pos 12UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMCHIPSTATUSREG_12_Msk 0xF000UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_UARTFIFODEPTH_16_Pos 16UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_UARTFIFODEPTH_16_Msk 0xF0000UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_UARTTXFIFODEPTH_20_Pos 20UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_UARTTXFIFODEPTH_20_Msk 0xF00000UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMOFSECIIN_24_Pos 24UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMOFSECIIN_24_Msk 0xF000000UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMOFSECIOUT_28_Pos 28UL
#define BTSS_SECURE_CORECAPABILITIES1_CORECAPABILITIES1_NUMOFSECIOUT_28_Msk 0xF0000000UL
/* BTSS_SECURE.CORECAPABILITIES2 */
#define BTSS_SECURE_CORECAPABILITIES2_CORECAPABILITIES2_I2C_SLAVE_PRESENT_Pos 0UL
#define BTSS_SECURE_CORECAPABILITIES2_CORECAPABILITIES2_I2C_SLAVE_PRESENT_Msk 0x1UL
#define BTSS_SECURE_CORECAPABILITIES2_CORECAPABILITIES2_RSVD_1_Pos 1UL
#define BTSS_SECURE_CORECAPABILITIES2_CORECAPABILITIES2_RSVD_1_Msk 0xFFFFFFFEUL
/* BTSS_SECURE.CORECTRL */
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIRESET_0_Pos 0UL
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIRESET_0_Msk 0x1UL
#define BTSS_SECURE_CORECTRL_CORECTRL_RESETSECILOGIC_1_Pos 1UL
#define BTSS_SECURE_CORECTRL_CORECTRL_RESETSECILOGIC_1_Msk 0x2UL
#define BTSS_SECURE_CORECTRL_CORECTRL_ENABLESECI_2_Pos 2UL
#define BTSS_SECURE_CORECTRL_CORECTRL_ENABLESECI_2_Msk 0x4UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCESECIOUTLOW_3_Pos 3UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCESECIOUTLOW_3_Msk 0x8UL
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIOPMODE_4_Pos 4UL
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIOPMODE_4_Msk 0x70UL
#define BTSS_SECURE_CORECTRL_CORECTRL_UPDATESECI_7_Pos 7UL
#define BTSS_SECURE_CORECTRL_CORECTRL_UPDATESECI_7_Msk 0x80UL
#define BTSS_SECURE_CORECTRL_CORECTRL_BREAKONSLEEP_8_Pos 8UL
#define BTSS_SECURE_CORECTRL_CORECTRL_BREAKONSLEEP_8_Msk 0x100UL
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIINLOWTIMEOU_9_Pos 9UL
#define BTSS_SECURE_CORECTRL_CORECTRL_SECIINLOWTIMEOU_9_Msk 0x600UL
#define BTSS_SECURE_CORECTRL_CORECTRL_RESETOFFCHIPCOEX_11_Pos 11UL
#define BTSS_SECURE_CORECTRL_CORECTRL_RESETOFFCHIPCOEX_11_Msk 0x800UL
#define BTSS_SECURE_CORECTRL_CORECTRL_AUTO_BT_SIG_RESEND_N_Pos 12UL
#define BTSS_SECURE_CORECTRL_CORECTRL_AUTO_BT_SIG_RESEND_N_Msk 0x1000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKREQ_16_Pos 16UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKREQ_16_Msk 0x10000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEHWCLOCKREQOFF_17_Pos 17UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEHWCLOCKREQOFF_17_Msk 0x20000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEREGCLK_Pos 18UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEREGCLK_Msk 0x40000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCESECICLK_Pos 19UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCESECICLK_Msk 0x80000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKAVAIL_Pos 20UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKAVAIL_Msk 0x100000UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKAVAILVAL_Pos 21UL
#define BTSS_SECURE_CORECTRL_CORECTRL_FORCEGCICLKAVAILVAL_Msk 0x200000UL
/* BTSS_SECURE.CORESTATUS */
#define BTSS_SECURE_CORESTATUS_CORESTATUS_BREAKIN_0_Pos 0UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_BREAKIN_0_Msk 0x1UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_BREAKOUT_1_Pos 1UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_BREAKOUT_1_Msk 0x2UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_GCICLKAVAIL_16_Pos 16UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_GCICLKAVAIL_16_Msk 0x10000UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_GCICLKAVAILPRE_17_Pos 17UL
#define BTSS_SECURE_CORESTATUS_CORESTATUS_GCICLKAVAILPRE_17_Msk 0x20000UL
/* BTSS_SECURE.GCIINTSTATUSREGISTER */
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RXBREAKINTERRUPT_0_Pos 0UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RXBREAKINTERRUPT_0_Msk 0x1UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_UARTBREAKINTERRUPT_1_Pos 1UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_UARTBREAKINTERRUPT_1_Msk 0x2UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIPARITYERROR_2_Pos 2UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIPARITYERROR_2_Msk 0x4UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIFRAMINGERROR_3_Pos 3UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIFRAMINGERROR_3_Msk 0x8UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIDATAUPDATED_4_Pos 4UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIDATAUPDATED_4_Msk 0x10UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIAUXILARYDATAUPDATED_5_Pos 5UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIAUXILARYDATAUPDATED_5_Msk 0x20UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXUPDATEDDONE_6_Pos 6UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXUPDATEDDONE_6_Msk 0x40UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RSVD0_7_Pos 7UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RSVD0_7_Msk 0x80UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RSVD1_8_Pos 8UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_RSVD1_8_Msk 0x100UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXIDLETIMERINTERRUPT_9_Pos 9UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXIDLETIMERINTERRUPT_9_Msk 0x200UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXFIFOFULL_10_Pos 10UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXFIFOFULL_10_Msk 0x400UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXFIFOALMOSTEMPTY_11_Pos 11UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECITXFIFOALMOSTEMPTY_11_Msk 0x800UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFOALMOSTFULL_12_Pos 12UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFOALMOSTFULL_12_Msk 0x1000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIFLOWCONTROLEVENT_13_Pos 13UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIFLOWCONTROLEVENT_13_Msk 0x2000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFONOTEMPTY_14_Pos 14UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFONOTEMPTY_14_Msk 0x4000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFOOVERFLOW_15_Pos 15UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SECIRXFIFOOVERFLOW_15_Msk 0x8000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCILEVELINTERRUPT_20_Pos 20UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCILEVELINTERRUPT_20_Msk 0x100000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIEVENTINTERRUPT_21_Pos 21UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIEVENTINTERRUPT_21_Msk 0x200000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIWAKELEVELINTERRUPT_22_Pos 22UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIWAKELEVELINTERRUPT_22_Msk 0x400000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIWAKEEVENTINTERRUPT_23_Pos 23UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIWAKEEVENTINTERRUPT_23_Msk 0x800000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SEMAPHOREINTERRUPT_24_Pos 24UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_SEMAPHOREINTERRUPT_24_Msk 0x1000000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIGPIOINT_25_Pos 25UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIGPIOINT_25_Msk 0x2000000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIGPIOWAKE_26_Pos 26UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_GCIGPIOWAKE_26_Msk 0x4000000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_BATTERYINTERRUPT_27_Pos 27UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_BATTERYINTERRUPT_27_Msk 0x8000000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_I2C_INTERRUPT_28_Pos 28UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_I2C_INTERRUPT_28_Msk 0x10000000UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_I2C_WAKE_INTERRUPT_29_Pos 29UL
#define BTSS_SECURE_GCIINTSTATUSREGISTER_GCIINTSTATUSREGISTER_I2C_WAKE_INTERRUPT_29_Msk 0x20000000UL
/* BTSS_SECURE.GCIINTMASKREGISTER */
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_RXBREAKINTERRUPT_0_Pos 0UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_RXBREAKINTERRUPT_0_Msk 0x1UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_UARTBREAKINTERRUPT_1_Pos 1UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_UARTBREAKINTERRUPT_1_Msk 0x2UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIPARITYERROR_2_Pos 2UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIPARITYERROR_2_Msk 0x4UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIFRAMINGERROR_3_Pos 3UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIFRAMINGERROR_3_Msk 0x8UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIDATAUPDATED_4_Pos 4UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIDATAUPDATED_4_Msk 0x10UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIAUXILARYDATAUPDATED_5_Pos 5UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIAUXILARYDATAUPDATED_5_Msk 0x20UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXUPDATEDDONE_6_Pos 6UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXUPDATEDDONE_6_Msk 0x40UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXIDLETIMERINTERRUPT_9_Pos 9UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXIDLETIMERINTERRUPT_9_Msk 0x200UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXFIFOFULL_10_Pos 10UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXFIFOFULL_10_Msk 0x400UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXFIFOALMOSTEMPTY_11_Pos 11UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECITXFIFOALMOSTEMPTY_11_Msk 0x800UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFOALMOSTFULL_12_Pos 12UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFOALMOSTFULL_12_Msk 0x1000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIFLOWCONTROLEVENT_13_Pos 13UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIFLOWCONTROLEVENT_13_Msk 0x2000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFONOTEMPTY_14_Pos 14UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFONOTEMPTY_14_Msk 0x4000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFONOTEMPTYTIMEOUTINTERRUPT_15_Pos 15UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SECIRXFIFONOTEMPTYTIMEOUTINTERRUPT_15_Msk 0x8000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_RESERVED_20_Pos 20UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_RESERVED_20_Msk 0x100000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIEVENTINTERRUPT_21_Pos 21UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIEVENTINTERRUPT_21_Msk 0x200000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIWAKELEVELINTERRUPT_22_Pos 22UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIWAKELEVELINTERRUPT_22_Msk 0x400000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIWAKEEVENTINTERRUPT_23_Pos 23UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIWAKEEVENTINTERRUPT_23_Msk 0x800000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SEMAPHOREINTERRUPT_24_Pos 24UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_SEMAPHOREINTERRUPT_24_Msk 0x1000000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIGPIOINT_25_Pos 25UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIGPIOINT_25_Msk 0x2000000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIGPIOWAKE_26_Pos 26UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_GCIGPIOWAKE_26_Msk 0x4000000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_BATTERYINTERRUPT_27_Pos 27UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_BATTERYINTERRUPT_27_Msk 0x8000000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_I2C_INTERRUPT_28_Pos 28UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_I2C_INTERRUPT_28_Msk 0x10000000UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_I2C_WAKE_INTERRUPT_29_Pos 29UL
#define BTSS_SECURE_GCIINTMASKREGISTER_GCIINTMASKREGISTER_I2C_WAKE_INTERRUPT_29_Msk 0x20000000UL
/* BTSS_SECURE.GCIWAKEMASKREGISTER */
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_RXBREAKINTERRUPT_0_Pos 0UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_RXBREAKINTERRUPT_0_Msk 0x1UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_UARTBREAKINTERRUPT_1_Pos 1UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_UARTBREAKINTERRUPT_1_Msk 0x2UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIPARITYERROR_2_Pos 2UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIPARITYERROR_2_Msk 0x4UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIFRAMINGERROR_3_Pos 3UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIFRAMINGERROR_3_Msk 0x8UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIDATAUPDATED_4_Pos 4UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIDATAUPDATED_4_Msk 0x10UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIAUXILARYDATAUPDATED_5_Pos 5UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIAUXILARYDATAUPDATED_5_Msk 0x20UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXUPDATEDDONE_6_Pos 6UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXUPDATEDDONE_6_Msk 0x40UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXIDLETIMERINTERRUPT_9_Pos 9UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXIDLETIMERINTERRUPT_9_Msk 0x200UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXFIFOFULL_10_Pos 10UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXFIFOFULL_10_Msk 0x400UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXFIFOALMOSTEMPTY_11_Pos 11UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECITXFIFOALMOSTEMPTY_11_Msk 0x800UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFOALMOSTFULL_12_Pos 12UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFOALMOSTFULL_12_Msk 0x1000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIFLOWCONTROLEVENT_13_Pos 13UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIFLOWCONTROLEVENT_13_Msk 0x2000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFONOTEMPTY_14_Pos 14UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFONOTEMPTY_14_Msk 0x4000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFONOTEMPTYTIMEOUTINTERRUPT_15_Pos 15UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SECIRXFIFONOTEMPTYTIMEOUTINTERRUPT_15_Msk 0x8000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_RESERVED_20_Pos 20UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_RESERVED_20_Msk 0x100000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIEVENTINTERRUPT_21_Pos 21UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIEVENTINTERRUPT_21_Msk 0x200000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIWAKELEVELINTERRUPT_22_Pos 22UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIWAKELEVELINTERRUPT_22_Msk 0x400000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIWAKEEVENTINTERRUPT_Pos 23UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIWAKEEVENTINTERRUPT_Msk 0x800000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SEMAPHOREINTERRUPT_Pos 24UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_SEMAPHOREINTERRUPT_Msk 0x1000000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIGPIOINT_25_Pos 25UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIGPIOINT_25_Msk 0x2000000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIGPIOWAKE_26_Pos 26UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_GCIGPIOWAKE_26_Msk 0x4000000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_BATTERYINTERRUPT_27_Pos 27UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_BATTERYINTERRUPT_27_Msk 0x8000000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_I2C_INTERRUPT_28_Pos 28UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_I2C_INTERRUPT_28_Msk 0x10000000UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_I2C_WAKE_INTERRUPT_29_Pos 29UL
#define BTSS_SECURE_GCIWAKEMASKREGISTER_GCIWAKEMASKREGISTER_I2C_WAKE_INTERRUPT_29_Msk 0x20000000UL
/* BTSS_SECURE.GCILEVELINTERRUPTSTATUSSUMMARYREGISTER */
#define BTSS_SECURE_GCILEVELINTERRUPTSTATUSSUMMARYREGISTER_GCILEVELINTERRUPTSTATUSSUMMARYREGISTER_Pos 0UL
#define BTSS_SECURE_GCILEVELINTERRUPTSTATUSSUMMARYREGISTER_GCILEVELINTERRUPTSTATUSSUMMARYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER */
#define BTSS_SECURE_GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER_GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER_GCIEVENTINTERRUPTSTATUSSUMMARYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER */
#define BTSS_SECURE_GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER_GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER_Pos 0UL
#define BTSS_SECURE_GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER_GCIWAKELEVELINTERRUPTSTATUSSUMMARYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER */
#define BTSS_SECURE_GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER_GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER_Pos 0UL
#define BTSS_SECURE_GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER_GCIWAKEEVENTINTERRUPTSTATUSSUMMARYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEMAPHOREINTERRUPTSTATUSREGISTER */
#define BTSS_SECURE_SEMAPHOREINTERRUPTSTATUSREGISTER_SEMAPHOREINTERRUPTSTATUSREGISTER_Pos 0UL
#define BTSS_SECURE_SEMAPHOREINTERRUPTSTATUSREGISTER_SEMAPHOREINTERRUPTSTATUSREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEMAPHOREINTERRUPTMASKREGISTER */
#define BTSS_SECURE_SEMAPHOREINTERRUPTMASKREGISTER_SEMAPHOREINTERRUPTMASKREGISTER_Pos 0UL
#define BTSS_SECURE_SEMAPHOREINTERRUPTMASKREGISTER_SEMAPHOREINTERRUPTMASKREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEMAPHOREREQUESTREGISTER */
#define BTSS_SECURE_SEMAPHOREREQUESTREGISTER_SEMAPHOREREQUESTREGISTER_Pos 0UL
#define BTSS_SECURE_SEMAPHOREREQUESTREGISTER_SEMAPHOREREQUESTREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SEMAPHORERESERVEREGISTER */
#define BTSS_SECURE_SEMAPHORERESERVEREGISTER_SEMAPHORERESERVEREGISTER_Pos 0UL
#define BTSS_SECURE_SEMAPHORERESERVEREGISTER_SEMAPHORERESERVEREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINDIRECTADDRESSREGISTER */
#define BTSS_SECURE_GCIINDIRECTADDRESSREGISTER_GCIINDIRECTADDRESSREGISTER_REGINDEX_0_Pos 0UL
#define BTSS_SECURE_GCIINDIRECTADDRESSREGISTER_GCIINDIRECTADDRESSREGISTER_REGINDEX_0_Msk 0x1FUL
#define BTSS_SECURE_GCIINDIRECTADDRESSREGISTER_GCIINDIRECTADDRESSREGISTER_GPIOINDEX_16_Pos 16UL
#define BTSS_SECURE_GCIINDIRECTADDRESSREGISTER_GCIINDIRECTADDRESSREGISTER_GPIOINDEX_16_Msk 0xF0000UL
/* BTSS_SECURE.GCIGPIOCONTROL */
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_INPUTENABLE_0_Pos 0UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_INPUTENABLE_0_Msk 0x1UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_OUTPUTENABLE_1_Pos 1UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_OUTPUTENABLE_1_Msk 0x2UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_INVERT_2_Pos 2UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_INVERT_2_Msk 0x4UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_PUP_3_Pos 3UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_PUP_3_Msk 0x8UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_PDN_4_Pos 4UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_PDN_4_Msk 0x10UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_BTSIGENABLE_5_Pos 5UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_BTSIGENABLE_5_Msk 0x20UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_OPENDRAINOUTPUTENABLE_6_Pos 6UL
#define BTSS_SECURE_GCIGPIOCONTROL_GCIGPIOCONTROL_OPENDRAINOUTPUTENABLE_6_Msk 0x40UL
/* BTSS_SECURE.GCIGPIOSTATUS */
#define BTSS_SECURE_GCIGPIOSTATUS_GCIGPIOSTATUS_Pos 0UL
#define BTSS_SECURE_GCIGPIOSTATUS_GCIGPIOSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIGPIOMASK */
#define BTSS_SECURE_GCIGPIOMASK_GCIGPIOMASK_Pos 0UL
#define BTSS_SECURE_GCIGPIOMASK_GCIGPIOMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENTSUMMARYREGISTER */
#define BTSS_SECURE_GCIEVENTSUMMARYREGISTER_GCIEVENTSUMMARYREGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENTSUMMARYREGISTER_GCIEVENTSUMMARYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIMISCCNTRLREGISTER */
#define BTSS_SECURE_GCIMISCCNTRLREGISTER_GCIMISCCNTRLREGISTER_Pos 0UL
#define BTSS_SECURE_GCIMISCCNTRLREGISTER_GCIMISCCNTRLREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIGPIOINTMASK */
#define BTSS_SECURE_GCIGPIOINTMASK_GCIGPIOINTMASK_Pos 0UL
#define BTSS_SECURE_GCIGPIOINTMASK_GCIGPIOINTMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIGPIOWAKEMASK */
#define BTSS_SECURE_GCIGPIOWAKEMASK_GCIGPIOWAKEMASK_Pos 0UL
#define BTSS_SECURE_GCIGPIOWAKEMASK_GCIGPIOWAKEMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT0REGISTER */
#define BTSS_SECURE_GCIINPUT0REGISTER_GCIINPUT0REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT0REGISTER_GCIINPUT0REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT1REGISTER */
#define BTSS_SECURE_GCIINPUT1REGISTER_GCIINPUT1REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT1REGISTER_GCIINPUT1REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT2REGISTER */
#define BTSS_SECURE_GCIINPUT2REGISTER_GCIINPUT2REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT2REGISTER_GCIINPUT2REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT3REGISTER */
#define BTSS_SECURE_GCIINPUT3REGISTER_GCIINPUT3REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT3REGISTER_GCIINPUT3REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT4REGISTER */
#define BTSS_SECURE_GCIINPUT4REGISTER_GCIINPUT4REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT4REGISTER_GCIINPUT4REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT5REGISTER */
#define BTSS_SECURE_GCIINPUT5REGISTER_GCIINPUT5REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT5REGISTER_GCIINPUT5REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT6REGISTER */
#define BTSS_SECURE_GCIINPUT6REGISTER_GCIINPUT6REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT6REGISTER_GCIINPUT6REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT7REGISTER */
#define BTSS_SECURE_GCIINPUT7REGISTER_GCIINPUT7REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT7REGISTER_GCIINPUT7REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT8REGISTER */
#define BTSS_SECURE_GCIINPUT8REGISTER_GCIINPUT8REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT8REGISTER_GCIINPUT8REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT9REGISTER */
#define BTSS_SECURE_GCIINPUT9REGISTER_GCIINPUT9REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT9REGISTER_GCIINPUT9REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT10REGISTER */
#define BTSS_SECURE_GCIINPUT10REGISTER_GCIINPUT10REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT10REGISTER_GCIINPUT10REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT11REGISTER */
#define BTSS_SECURE_GCIINPUT11REGISTER_GCIINPUT11REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT11REGISTER_GCIINPUT11REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT12REGISTER */
#define BTSS_SECURE_GCIINPUT12REGISTER_GCIINPUT12REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT12REGISTER_GCIINPUT12REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT13REGISTER */
#define BTSS_SECURE_GCIINPUT13REGISTER_GCIINPUT13REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT13REGISTER_GCIINPUT13REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT14REGISTER */
#define BTSS_SECURE_GCIINPUT14REGISTER_GCIINPUT14REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT14REGISTER_GCIINPUT14REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT15REGISTER */
#define BTSS_SECURE_GCIINPUT15REGISTER_GCIINPUT15REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT15REGISTER_GCIINPUT15REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT16REGISTER */
#define BTSS_SECURE_GCIINPUT16REGISTER_GCIINPUT16REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT16REGISTER_GCIINPUT16REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT17REGISTER */
#define BTSS_SECURE_GCIINPUT17REGISTER_GCIINPUT17REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT17REGISTER_GCIINPUT17REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT18REGISTER */
#define BTSS_SECURE_GCIINPUT18REGISTER_GCIINPUT18REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT18REGISTER_GCIINPUT18REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT19REGISTER */
#define BTSS_SECURE_GCIINPUT19REGISTER_GCIINPUT19REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT19REGISTER_GCIINPUT19REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT20REGISTER */
#define BTSS_SECURE_GCIINPUT20REGISTER_GCIINPUT20REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT20REGISTER_GCIINPUT20REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT21REGISTER */
#define BTSS_SECURE_GCIINPUT21REGISTER_GCIINPUT21REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT21REGISTER_GCIINPUT21REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT22REGISTER */
#define BTSS_SECURE_GCIINPUT22REGISTER_GCIINPUT22REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT22REGISTER_GCIINPUT22REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT23REGISTER */
#define BTSS_SECURE_GCIINPUT23REGISTER_GCIINPUT23REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT23REGISTER_GCIINPUT23REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT24REGISTER */
#define BTSS_SECURE_GCIINPUT24REGISTER_GCIINPUT24REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT24REGISTER_GCIINPUT24REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT25REGISTER */
#define BTSS_SECURE_GCIINPUT25REGISTER_GCIINPUT25REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT25REGISTER_GCIINPUT25REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT26REGISTER */
#define BTSS_SECURE_GCIINPUT26REGISTER_GCIINPUT26REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT26REGISTER_GCIINPUT26REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT27REGISTER */
#define BTSS_SECURE_GCIINPUT27REGISTER_GCIINPUT27REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT27REGISTER_GCIINPUT27REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT28REGISTER */
#define BTSS_SECURE_GCIINPUT28REGISTER_GCIINPUT28REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT28REGISTER_GCIINPUT28REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT29REGISTER */
#define BTSS_SECURE_GCIINPUT29REGISTER_GCIINPUT29REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT29REGISTER_GCIINPUT29REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT30REGISTER */
#define BTSS_SECURE_GCIINPUT30REGISTER_GCIINPUT30REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT30REGISTER_GCIINPUT30REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINPUT31REGISTER */
#define BTSS_SECURE_GCIINPUT31REGISTER_GCIINPUT31REGISTER_Pos 0UL
#define BTSS_SECURE_GCIINPUT31REGISTER_GCIINPUT31REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT0REGISTER */
#define BTSS_SECURE_GCIEVENT0REGISTER_GCIEVENT0REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT0REGISTER_GCIEVENT0REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT1REGISTER */
#define BTSS_SECURE_GCIEVENT1REGISTER_GCIEVENT1REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT1REGISTER_GCIEVENT1REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT2REGISTER */
#define BTSS_SECURE_GCIEVENT2REGISTER_GCIEVENT2REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT2REGISTER_GCIEVENT2REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT3REGISTER */
#define BTSS_SECURE_GCIEVENT3REGISTER_GCIEVENT3REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT3REGISTER_GCIEVENT3REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT4REGISTER */
#define BTSS_SECURE_GCIEVENT4REGISTER_GCIEVENT4REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT4REGISTER_GCIEVENT4REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT5REGISTER */
#define BTSS_SECURE_GCIEVENT5REGISTER_GCIEVENT5REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT5REGISTER_GCIEVENT5REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT6REGISTER */
#define BTSS_SECURE_GCIEVENT6REGISTER_GCIEVENT6REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT6REGISTER_GCIEVENT6REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT7REGISTER */
#define BTSS_SECURE_GCIEVENT7REGISTER_GCIEVENT7REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT7REGISTER_GCIEVENT7REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT8REGISTER */
#define BTSS_SECURE_GCIEVENT8REGISTER_GCIEVENT8REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT8REGISTER_GCIEVENT8REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT9REGISTER */
#define BTSS_SECURE_GCIEVENT9REGISTER_GCIEVENT9REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT9REGISTER_GCIEVENT9REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT10REGISTER */
#define BTSS_SECURE_GCIEVENT10REGISTER_GCIEVENT10REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT10REGISTER_GCIEVENT10REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT11REGISTER */
#define BTSS_SECURE_GCIEVENT11REGISTER_GCIEVENT11REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT11REGISTER_GCIEVENT11REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT12REGISTER */
#define BTSS_SECURE_GCIEVENT12REGISTER_GCIEVENT12REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT12REGISTER_GCIEVENT12REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT13REGISTER */
#define BTSS_SECURE_GCIEVENT13REGISTER_GCIEVENT13REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT13REGISTER_GCIEVENT13REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT14REGISTER */
#define BTSS_SECURE_GCIEVENT14REGISTER_GCIEVENT14REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT14REGISTER_GCIEVENT14REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT15REGISTER */
#define BTSS_SECURE_GCIEVENT15REGISTER_GCIEVENT15REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT15REGISTER_GCIEVENT15REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT16REGISTER */
#define BTSS_SECURE_GCIEVENT16REGISTER_GCIEVENT16REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT16REGISTER_GCIEVENT16REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT17REGISTER */
#define BTSS_SECURE_GCIEVENT17REGISTER_GCIEVENT17REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT17REGISTER_GCIEVENT17REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT18REGISTER */
#define BTSS_SECURE_GCIEVENT18REGISTER_GCIEVENT18REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT18REGISTER_GCIEVENT18REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT19REGISTER */
#define BTSS_SECURE_GCIEVENT19REGISTER_GCIEVENT19REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT19REGISTER_GCIEVENT19REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT20REGISTER */
#define BTSS_SECURE_GCIEVENT20REGISTER_GCIEVENT20REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT20REGISTER_GCIEVENT20REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT21REGISTER */
#define BTSS_SECURE_GCIEVENT21REGISTER_GCIEVENT21REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT21REGISTER_GCIEVENT21REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT22REGISTER */
#define BTSS_SECURE_GCIEVENT22REGISTER_GCIEVENT22REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT22REGISTER_GCIEVENT22REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT23REGISTER */
#define BTSS_SECURE_GCIEVENT23REGISTER_GCIEVENT23REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT23REGISTER_GCIEVENT23REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT24REGISTER */
#define BTSS_SECURE_GCIEVENT24REGISTER_GCIEVENT24REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT24REGISTER_GCIEVENT24REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT25REGISTER */
#define BTSS_SECURE_GCIEVENT25REGISTER_GCIEVENT25REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT25REGISTER_GCIEVENT25REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT26REGISTER */
#define BTSS_SECURE_GCIEVENT26REGISTER_GCIEVENT26REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT26REGISTER_GCIEVENT26REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT27REGISTER */
#define BTSS_SECURE_GCIEVENT27REGISTER_GCIEVENT27REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT27REGISTER_GCIEVENT27REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT28REGISTER */
#define BTSS_SECURE_GCIEVENT28REGISTER_GCIEVENT28REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT28REGISTER_GCIEVENT28REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT29REGISTER */
#define BTSS_SECURE_GCIEVENT29REGISTER_GCIEVENT29REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT29REGISTER_GCIEVENT29REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT30REGISTER */
#define BTSS_SECURE_GCIEVENT30REGISTER_GCIEVENT30REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT30REGISTER_GCIEVENT30REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENT31REGISTER */
#define BTSS_SECURE_GCIEVENT31REGISTER_GCIEVENT31REGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENT31REGISTER_GCIEVENT31REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIOUTPUT0REGISTER */
#define BTSS_SECURE_GCIOUTPUT0REGISTER_GCIOUTPUT0REGISTER_Pos 0UL
#define BTSS_SECURE_GCIOUTPUT0REGISTER_GCIOUTPUT0REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIOUTPUT1REGISTER */
#define BTSS_SECURE_GCIOUTPUT1REGISTER_GCIOUTPUT1REGISTER_Pos 0UL
#define BTSS_SECURE_GCIOUTPUT1REGISTER_GCIOUTPUT1REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIOUTPUT2REGISTER */
#define BTSS_SECURE_GCIOUTPUT2REGISTER_GCIOUTPUT2REGISTER_Pos 0UL
#define BTSS_SECURE_GCIOUTPUT2REGISTER_GCIOUTPUT2REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIOUTPUT3REGISTER */
#define BTSS_SECURE_GCIOUTPUT3REGISTER_GCIOUTPUT3REGISTER_Pos 0UL
#define BTSS_SECURE_GCIOUTPUT3REGISTER_GCIOUTPUT3REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCICONTROL0REGISTER */
#define BTSS_SECURE_GCICONTROL0REGISTER_GCICONTROL0REGISTER_Pos 0UL
#define BTSS_SECURE_GCICONTROL0REGISTER_GCICONTROL0REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCICONTROL1REGISTER */
#define BTSS_SECURE_GCICONTROL1REGISTER_GCICONTROL1REGISTER_Pos 0UL
#define BTSS_SECURE_GCICONTROL1REGISTER_GCICONTROL1REGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINTERRUPTPOLARITYREGISTER */
#define BTSS_SECURE_GCIINTERRUPTPOLARITYREGISTER_GCIINTERRUPTPOLARITYREGISTER_Pos 0UL
#define BTSS_SECURE_GCIINTERRUPTPOLARITYREGISTER_GCIINTERRUPTPOLARITYREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCILEVELINTERRUPTMASK */
#define BTSS_SECURE_GCILEVELINTERRUPTMASK_GCILEVELINTERRUPTMASK_Pos 0UL
#define BTSS_SECURE_GCILEVELINTERRUPTMASK_GCILEVELINTERRUPTMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIEVENTINTERRUPTMASKREGISTER */
#define BTSS_SECURE_GCIEVENTINTERRUPTMASKREGISTER_GCIEVENTINTERRUPTMASKREGISTER_Pos 0UL
#define BTSS_SECURE_GCIEVENTINTERRUPTMASKREGISTER_GCIEVENTINTERRUPTMASKREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIWAKELEVELINTERRUPTMASKREGISTER */
#define BTSS_SECURE_GCIWAKELEVELINTERRUPTMASKREGISTER_GCIWAKELEVELINTERRUPTMASKREGISTER_Pos 0UL
#define BTSS_SECURE_GCIWAKELEVELINTERRUPTMASKREGISTER_GCIWAKELEVELINTERRUPTMASKREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIWAKEEVENTINTERRUPTMASKREGISTER */
#define BTSS_SECURE_GCIWAKEEVENTINTERRUPTMASKREGISTER_GCIWAKEEVENTINTERRUPTMASKREGISTER_Pos 0UL
#define BTSS_SECURE_GCIWAKEEVENTINTERRUPTMASKREGISTER_GCIWAKEEVENTINTERRUPTMASKREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIHWMASKREGISTER */
#define BTSS_SECURE_GCIHWMASKREGISTER_GCIHWMASKREGISTER_Pos 0UL
#define BTSS_SECURE_GCIHWMASKREGISTER_GCIHWMASKREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINBANDLEVELINTERRUPTMASK */
#define BTSS_SECURE_GCIINBANDLEVELINTERRUPTMASK_GCIINBANDLEVELINTERRUPTMASK_Pos 0UL
#define BTSS_SECURE_GCIINBANDLEVELINTERRUPTMASK_GCIINBANDLEVELINTERRUPTMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINBANDEVENTINTERRUPTMASK */
#define BTSS_SECURE_GCIINBANDEVENTINTERRUPTMASK_GCIINBANDEVENTINTERRUPTMASK_Pos 0UL
#define BTSS_SECURE_GCIINBANDEVENTINTERRUPTMASK_GCIINBANDEVENTINTERRUPTMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINBANDLEVELINTERRUPTSTATUSSUMMARY */
#define BTSS_SECURE_GCIINBANDLEVELINTERRUPTSTATUSSUMMARY_GCIINBANDLEVELINTERRUPTSTATUSSUMMARY_Pos 0UL
#define BTSS_SECURE_GCIINBANDLEVELINTERRUPTSTATUSSUMMARY_GCIINBANDLEVELINTERRUPTSTATUSSUMMARY_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIINBANDEVENTINTERRUPTSTATUSSUMMARY */
#define BTSS_SECURE_GCIINBANDEVENTINTERRUPTSTATUSSUMMARY_GCIINBANDEVENTINTERRUPTSTATUSSUMMARY_Pos 0UL
#define BTSS_SECURE_GCIINBANDEVENTINTERRUPTSTATUSSUMMARY_GCIINBANDEVENTINTERRUPTSTATUSSUMMARY_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIAUXTX */
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_SECIAUTXDATA_0_Pos 0UL
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_SECIAUTXDATA_0_Msk 0xFFUL
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_AUTX_TXID_Pos 8UL
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_AUTX_TXID_Msk 0xF00UL
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_STARTBUSY_31_Pos 31UL
#define BTSS_SECURE_SECIAUXTX_SECIAUXTX_STARTBUSY_31_Msk 0x80000000UL
/* BTSS_SECURE.SECIAUXRX */
#define BTSS_SECURE_SECIAUXRX_SECIAUXRX_SECIAUXRXDATA_0_Pos 0UL
#define BTSS_SECURE_SECIAUXRX_SECIAUXRX_SECIAUXRXDATA_0_Msk 0xFFUL
#define BTSS_SECURE_SECIAUXRX_SECIAUXRX_AURX_RXID_Pos 8UL
#define BTSS_SECURE_SECIAUXRX_SECIAUXRX_AURX_RXID_Msk 0xF00UL
/* BTSS_SECURE.SECITXDATATAG */
#define BTSS_SECURE_SECITXDATATAG_SECITXDATATAG_Pos 0UL
#define BTSS_SECURE_SECITXDATATAG_SECITXDATATAG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIRXDATATAG */
#define BTSS_SECURE_SECIRXDATATAG_SECIRXDATATAG_Pos 0UL
#define BTSS_SECURE_SECIRXDATATAG_SECIRXDATATAG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECITXDATAMASK */
#define BTSS_SECURE_SECITXDATAMASK_SECITXDATAMASK_Pos 0UL
#define BTSS_SECURE_SECITXDATAMASK_SECITXDATAMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIUSEFORMAT0TX */
#define BTSS_SECURE_SECIUSEFORMAT0TX_SECIUSEFORMAT0TX_Pos 0UL
#define BTSS_SECURE_SECIUSEFORMAT0TX_SECIUSEFORMAT0TX_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIFORMAT0TXOFFSET */
#define BTSS_SECURE_SECIFORMAT0TXOFFSET_SECIFORMAT0TXOFFSET_Pos 0UL
#define BTSS_SECURE_SECIFORMAT0TXOFFSET_SECIFORMAT0TXOFFSET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIRXADDRESSOFFSET */
#define BTSS_SECURE_SECIRXADDRESSOFFSET_SECIRXADDRESSOFFSET_Pos 0UL
#define BTSS_SECURE_SECIRXADDRESSOFFSET_SECIRXADDRESSOFFSET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIFORMAT1TXOFFSET */
#define BTSS_SECURE_SECIFORMAT1TXOFFSET_SECIFORMAT1TXOFFSET_Pos 0UL
#define BTSS_SECURE_SECIFORMAT1TXOFFSET_SECIFORMAT1TXOFFSET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIRXFIFOCOMMONCONTROL */
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_AUXROUTEGROUP_0_Pos 0UL
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_AUXROUTEGROUP_0_Msk 0xFFUL
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_FIFOROUTEGROUP_8_Pos 8UL
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_FIFOROUTEGROUP_8_Msk 0xFF00UL
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_HALTWRITEONFULL_16_Pos 16UL
#define BTSS_SECURE_GCIRXFIFOCOMMONCONTROL_GCIRXFIFOCOMMONCONTROL_HALTWRITEONFULL_16_Msk 0x10000UL
/* BTSS_SECURE.GCIRXFIFOPERIPCONTROL */
#define BTSS_SECURE_GCIRXFIFOPERIPCONTROL_GCIRXFIFOPERIPCONTROL_RXFIFOLEVEL_0_Pos 0UL
#define BTSS_SECURE_GCIRXFIFOPERIPCONTROL_GCIRXFIFOPERIPCONTROL_RXFIFOLEVEL_0_Msk 0xFFUL
#define BTSS_SECURE_GCIRXFIFOPERIPCONTROL_GCIRXFIFOPERIPCONTROL_RXFIFOTIMEOUT_8_Pos 8UL
#define BTSS_SECURE_GCIRXFIFOPERIPCONTROL_GCIRXFIFOPERIPCONTROL_RXFIFOTIMEOUT_8_Msk 0xFF00UL
/* BTSS_SECURE.SECIUARTESCAPEVALUE */
#define BTSS_SECURE_SECIUARTESCAPEVALUE_SECIUARTESCAPEVALUE_Pos 0UL
#define BTSS_SECURE_SECIUARTESCAPEVALUE_SECIUARTESCAPEVALUE_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIUARTAUTOBAUDCTR */
#define BTSS_SECURE_SECIUARTAUTOBAUDCTR_SECIUARTAUTOBAUDCTR_AUTOBAUDLOWCOUNT_0_Pos 0UL
#define BTSS_SECURE_SECIUARTAUTOBAUDCTR_SECIUARTAUTOBAUDCTR_AUTOBAUDLOWCOUNT_0_Msk 0xFFFFUL
#define BTSS_SECURE_SECIUARTAUTOBAUDCTR_SECIUARTAUTOBAUDCTR_AUTOBAUDHIGHCOUNT_16_Pos 16UL
#define BTSS_SECURE_SECIUARTAUTOBAUDCTR_SECIUARTAUTOBAUDCTR_AUTOBAUDHIGHCOUNT_16_Msk 0xFFFF0000UL
/* BTSS_SECURE.SECIFIFOLEVEL */
#define BTSS_SECURE_SECIFIFOLEVEL_SECIFIFOLEVEL_RESERVED_0_Pos 0UL
#define BTSS_SECURE_SECIFIFOLEVEL_SECIFIFOLEVEL_RESERVED_0_Msk 0xFFUL
#define BTSS_SECURE_SECIFIFOLEVEL_SECIFIFOLEVEL_TXFIFOLEVEL_8_Pos 8UL
#define BTSS_SECURE_SECIFIFOLEVEL_SECIFIFOLEVEL_TXFIFOLEVEL_8_Msk 0x3F00UL
/* BTSS_SECURE.SECIUARTDATA */
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_SECIUARTDATA_0_Pos 0UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_SECIUARTDATA_0_Msk 0xFFUL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_ID_8_Pos 8UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_ID_8_Msk 0xF00UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFONOTEMPTY_12_Pos 12UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFONOTEMPTY_12_Msk 0x1000UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOFULL_13_Pos 13UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOFULL_13_Msk 0x2000UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOOVERFLOW_14_Pos 14UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOOVERFLOW_14_Msk 0x4000UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RESERVED2_15_Pos 15UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RESERVED2_15_Msk 0x8000UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOREADPOINTER_16_Pos 16UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOREADPOINTER_16_Msk 0xFF0000UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOWRITEPOINTER_24_Pos 24UL
#define BTSS_SECURE_SECIUARTDATA_SECIUARTDATA_RXFIFOWRITEPOINTER_24_Msk 0xFF000000UL
/* BTSS_SECURE.SECIUARTBAUDRATEDIVISOR */
#define BTSS_SECURE_SECIUARTBAUDRATEDIVISOR_SECIUARTBAUDRATEDIVISOR_Pos 0UL
#define BTSS_SECURE_SECIUARTBAUDRATEDIVISOR_SECIUARTBAUDRATEDIVISOR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIUARTFCR */
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_RXFIFORESET_0_Pos 0UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_RXFIFORESET_0_Msk 0x1UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_TXFIFORESET_1_Pos 1UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_TXFIFORESET_1_Msk 0x2UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_SLIPRESYNC_2_Pos 2UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_SLIPRESYNC_2_Msk 0x4UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_TXHCIPACKET_3_Pos 3UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_TXHCIPACKET_3_Msk 0x8UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOBAUD_4_Pos 4UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOBAUD_4_Msk 0x10UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOTXOE_5_Pos 5UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOTXOE_5_Msk 0x20UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTORTSOE_6_Pos 6UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTORTSOE_6_Msk 0x40UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOBAUDVALIDATE_7_Pos 7UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOBAUDVALIDATE_7_Msk 0x80UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOLOADMODE_8_Pos 8UL
#define BTSS_SECURE_SECIUARTFCR_SECIUARTFCR_AUTOLOADMODE_8_Msk 0x100UL
/* BTSS_SECURE.SECIUARTLCR */
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_STOPBITS_0_Pos 0UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_STOPBITS_0_Msk 0x1UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_PARITYENABLE_1_Pos 1UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_PARITYENABLE_1_Msk 0x2UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_EVENPARITYSELECT_2_Pos 2UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_EVENPARITYSELECT_2_Msk 0x4UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXENABLE_3_Pos 3UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXENABLE_3_Msk 0x8UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_LINEBREAKCONTROL_4_Pos 4UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_LINEBREAKCONTROL_4_Msk 0x10UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_TXOUTPUTENABLE_5_Pos 5UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_TXOUTPUTENABLE_5_Msk 0x20UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RTSOUTPUTENABLE_6_Pos 6UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RTSOUTPUTENABLE_6_Msk 0x40UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_SLIPMODEENABLE_7_Pos 7UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_SLIPMODEENABLE_7_Msk 0x80UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXCRCCHECK_8_Pos 8UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXCRCCHECK_8_Msk 0x100UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_CRCINVERT_9_Pos 9UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_CRCINVERT_9_Msk 0x200UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_CRCLSBFIRST_10_Pos 10UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_CRCLSBFIRST_10_Msk 0x400UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_TXCRCENABLE_11_Pos 11UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_TXCRCENABLE_11_Msk 0x800UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXSYNCENABLE_12_Pos 12UL
#define BTSS_SECURE_SECIUARTLCR_SECIUARTLCR_RXSYNCENABLE_12_Msk 0x1000UL
/* BTSS_SECURE.SECIUARTMCR */
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_TXENABLE_0_Pos 0UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_TXENABLE_0_Msk 0x1UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_PROGRAMMEDRTS_1_Pos 1UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_PROGRAMMEDRTS_1_Msk 0x2UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_SWFLOWCONTROLENABLE_2_Pos 2UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_SWFLOWCONTROLENABLE_2_Msk 0x4UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_HIGHRATEMODE_3_Pos 3UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_HIGHRATEMODE_3_Msk 0x8UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_LOOPBACK_4_Pos 4UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_LOOPBACK_4_Msk 0x10UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_AUTORTS_5_Pos 5UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_AUTORTS_5_Msk 0x20UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_AUTOTXDISABLE_6_Pos 6UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_AUTOTXDISABLE_6_Msk 0x40UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_BAUDRATEADJUSTENABLE_7_Pos 7UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_BAUDRATEADJUSTENABLE_7_Msk 0x80UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_XONXOFFREPEAT_9_Pos 9UL
#define BTSS_SECURE_SECIUARTMCR_SECIUARTMCR_XONXOFFREPEAT_9_Msk 0x200UL
/* BTSS_SECURE.SECIUARTLSR */
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_RXFIFOOVERFLOW_0_Pos 0UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_RXFIFOOVERFLOW_0_Msk 0x1UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_RXFIFOFULL_1_Pos 1UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_RXFIFOFULL_1_Msk 0x2UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXFIFONOTEMPTY_2_Pos 2UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXFIFONOTEMPTY_2_Msk 0x4UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXIDLE_3_Pos 3UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXIDLE_3_Msk 0x8UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXPACKETREADY_4_Pos 4UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXPACKETREADY_4_Msk 0x10UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXHALT_5_Pos 5UL
#define BTSS_SECURE_SECIUARTLSR_SECIUARTLSR_TXHALT_5_Msk 0x20UL
/* BTSS_SECURE.SECIUARTMSR */
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_CTSSTATE_0_Pos 0UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_CTSSTATE_0_Msk 0x1UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_RTSSTATE_1_Pos 1UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_RTSSTATE_1_Msk 0x2UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_SECI_INSTATE_2_Pos 2UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_SECI_INSTATE_2_Msk 0x4UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_SECI_IN2STATE_3_Pos 3UL
#define BTSS_SECURE_SECIUARTMSR_SECIUARTMSR_SECI_IN2STATE_3_Msk 0x8UL
/* BTSS_SECURE.SECIUARTBAUDRATEADJUSTMENT */
#define BTSS_SECURE_SECIUARTBAUDRATEADJUSTMENT_SECIUARTBAUDRATEADJUSTMENT_BAUDRATEADJ1_0_Pos 0UL
#define BTSS_SECURE_SECIUARTBAUDRATEADJUSTMENT_SECIUARTBAUDRATEADJUSTMENT_BAUDRATEADJ1_0_Msk 0xFUL
#define BTSS_SECURE_SECIUARTBAUDRATEADJUSTMENT_SECIUARTBAUDRATEADJUSTMENT_BAUDRATEADJ0_4_Pos 4UL
#define BTSS_SECURE_SECIUARTBAUDRATEADJUSTMENT_SECIUARTBAUDRATEADJUSTMENT_BAUDRATEADJ0_4_Msk 0xF0UL
/* BTSS_SECURE.GCIINBANDINTMASK */
#define BTSS_SECURE_GCIINBANDINTMASK_GCIINBANDINTMASK_Pos 0UL
#define BTSS_SECURE_GCIINBANDINTMASK_GCIINBANDINTMASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCICHIPCONTROLREGISTER */
#define BTSS_SECURE_GCICHIPCONTROLREGISTER_GCICHIPCONTROLREGISTER_Pos 0UL
#define BTSS_SECURE_GCICHIPCONTROLREGISTER_GCICHIPCONTROLREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCICHIPSTATUSREGISTER */
#define BTSS_SECURE_GCICHIPSTATUSREGISTER_GCICHIPSTATUSREGISTER_Pos 0UL
#define BTSS_SECURE_GCICHIPSTATUSREGISTER_GCICHIPSTATUSREGISTER_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCIGPIOOUT */
#define BTSS_SECURE_GCIGPIOOUT_GCIGPIOOUT_Pos   0UL
#define BTSS_SECURE_GCIGPIOOUT_GCIGPIOOUT_Msk   0xFFFFFFFFUL
/* BTSS_SECURE.GCIGPIOOUTREAD */
#define BTSS_SECURE_GCIGPIOOUTREAD_GCIGPIOOUTREAD_Pos 0UL
#define BTSS_SECURE_GCIGPIOOUTREAD_GCIGPIOOUTREAD_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.MULTIPOINTWAKETX */
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_GCICLKDIV_0_Pos 0UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_GCICLKDIV_0_Msk 0x7UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_3_Pos 3UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_3_Msk 0x8UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_NUMOFPULSES_4_Pos 4UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_NUMOFPULSES_4_Msk 0x3FF0UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_14_Pos 14UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_14_Msk 0xC000UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_NUMOFLPOCLKS_Pos 16UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_NUMOFLPOCLKS_Msk 0x70000UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_19_Pos 19UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_RSVD_19_Msk 0x80000UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_GPIONUMBER_Pos 20UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_GPIONUMBER_Msk 0xF00000UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_STARTBUSY_31_Pos 31UL
#define BTSS_SECURE_MULTIPOINTWAKETX_MULTIPOINTWAKETX_STARTBUSY_31_Msk 0x80000000UL
/* BTSS_SECURE.MULTIPOINTWAKEDETECT */
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_ALLOWEDERROR_0_Pos 0UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_ALLOWEDERROR_0_Msk 0xFUL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_EXPNUMOFPULSES_4_Pos 4UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_EXPNUMOFPULSES_4_Msk 0x3FF0UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_RSVD_14_Pos 14UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_RSVD_14_Msk 0xC000UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_EXPNUMOFLPOCLKS_Pos 16UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_EXPNUMOFLPOCLKS_Msk 0x70000UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_RSVD_19_Pos 19UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_RSVD_19_Msk 0x80000UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_WAKEDETECTENABLE_31_Pos 31UL
#define BTSS_SECURE_MULTIPOINTWAKEDETECT_MULTIPOINTWAKEDETECT_WAKEDETECTENABLE_31_Msk 0x80000000UL
/* BTSS_SECURE.SECIINCTRL */
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_SECIINOPMODE_0_Pos 0UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_SECIINOPMODE_0_Msk 0x7UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RSVD_3_Pos 3UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RSVD_3_Msk 0x8UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_SECIINGPIONUMBER_4_Pos 4UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_SECIINGPIONUMBER_4_Msk 0xF0UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RX_ID2IP_8_Pos 8UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RX_ID2IP_8_Msk 0x700UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RSVD_11_Pos 11UL
#define BTSS_SECURE_SECIINCTRL_SECIINCTRL_RSVD_11_Msk 0x800UL
/* BTSS_SECURE.SECIOUTCTRL */
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIOUTOPMODE_0_Pos 0UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIOUTOPMODE_0_Msk 0x7UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_RSVD_3_Pos 3UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_RSVD_3_Msk 0x8UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIOUTGPIONUMBER_4_Pos 4UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIOUTGPIONUMBER_4_Msk 0xF0UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_LOOPBACK_8_Pos 8UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_LOOPBACK_8_Msk 0x100UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_TXIDLEONRXBREAK_9_Pos 9UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_TXIDLEONRXBREAK_9_Msk 0x200UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_RSVD_10_Pos 10UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_RSVD_10_Msk 0xFC00UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIINRELATED_16_Pos 16UL
#define BTSS_SECURE_SECIOUTCTRL_SECIOUTCTRL_SECIINRELATED_16_Msk 0xF0000UL
/* BTSS_SECURE.SECIAUXFIFORXEN */
#define BTSS_SECURE_SECIAUXFIFORXEN_SECIAUXFIFORXEN_SECIAUXRXENABLE_0_Pos 0UL
#define BTSS_SECURE_SECIAUXFIFORXEN_SECIAUXFIFORXEN_SECIAUXRXENABLE_0_Msk 0xFUL
#define BTSS_SECURE_SECIAUXFIFORXEN_SECIAUXFIFORXEN_SECIFIFORXENABLE_16_Pos 16UL
#define BTSS_SECURE_SECIAUXFIFORXEN_SECIAUXFIFORXEN_SECIFIFORXENABLE_16_Msk 0xF0000UL
/* BTSS_SECURE.SECITXENTXBREAK */
#define BTSS_SECURE_SECITXENTXBREAK_SECITXENTXBREAK_SECITXENABLE_0_Pos 0UL
#define BTSS_SECURE_SECITXENTXBREAK_SECITXENTXBREAK_SECITXENABLE_0_Msk 0xFUL
#define BTSS_SECURE_SECITXENTXBREAK_SECITXENTXBREAK_SECITXBREAK_16_Pos 16UL
#define BTSS_SECURE_SECITXENTXBREAK_SECITXENTXBREAK_SECITXBREAK_16_Msk 0xF0000UL
/* BTSS_SECURE.SECIRXBREAKSTATUS */
#define BTSS_SECURE_SECIRXBREAKSTATUS_SECIRXBREAKSTATUS_SECIRXBREAK_0_Pos 0UL
#define BTSS_SECURE_SECIRXBREAKSTATUS_SECIRXBREAKSTATUS_SECIRXBREAK_0_Msk 0xFUL
#define BTSS_SECURE_SECIRXBREAKSTATUS_SECIRXBREAKSTATUS_SECIRXBREAKEVENT_16_Pos 16UL
#define BTSS_SECURE_SECIRXBREAKSTATUS_SECIRXBREAKSTATUS_SECIRXBREAKEVENT_16_Msk 0xF0000UL
/* BTSS_SECURE.SECIRXERRSTATUS */
#define BTSS_SECURE_SECIRXERRSTATUS_SECIRXERRSTATUS_SECIPARITYERR_0_Pos 0UL
#define BTSS_SECURE_SECIRXERRSTATUS_SECIRXERRSTATUS_SECIPARITYERR_0_Msk 0xFUL
#define BTSS_SECURE_SECIRXERRSTATUS_SECIRXERRSTATUS_SECIFRAMINGERR_16_Pos 16UL
#define BTSS_SECURE_SECIRXERRSTATUS_SECIRXERRSTATUS_SECIFRAMINGERR_16_Msk 0xF0000UL
/* BTSS_SECURE.SECIINFLOWSTATUS */
#define BTSS_SECURE_SECIINFLOWSTATUS_SECIINFLOWSTATUS_Pos 0UL
#define BTSS_SECURE_SECIINFLOWSTATUS_SECIINFLOWSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.SECIOUTTXSTATUS */
#define BTSS_SECURE_SECIOUTTXSTATUS_SECIOUTTXSTATUS_TXIDLE_0_Pos 0UL
#define BTSS_SECURE_SECIOUTTXSTATUS_SECIOUTTXSTATUS_TXIDLE_0_Msk 0xFUL
#define BTSS_SECURE_SECIOUTTXSTATUS_SECIOUTTXSTATUS_TXHALT_16_Pos 16UL
#define BTSS_SECURE_SECIOUTTXSTATUS_SECIOUTTXSTATUS_TXHALT_16_Msk 0xF0000UL
/* BTSS_SECURE.SECIOUTTXBREAKSTATUS */
#define BTSS_SECURE_SECIOUTTXBREAKSTATUS_SECIOUTTXBREAKSTATUS_Pos 0UL
#define BTSS_SECURE_SECIOUTTXBREAKSTATUS_SECIOUTTXBREAKSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_CHIP_ID_REG */
#define BTSS_SECURE_GCI_CHIP_ID_REG_GCI_CHIP_ID_REG_Pos 0UL
#define BTSS_SECURE_GCI_CHIP_ID_REG_GCI_CHIP_ID_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_STATUS_REG */
#define BTSS_SECURE_GCI_OTP_STATUS_REG_GCI_OTP_STATUS_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_STATUS_REG_GCI_OTP_STATUS_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_CONTROL_REG */
#define BTSS_SECURE_GCI_OTP_CONTROL_REG_GCI_OTP_CONTROL_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_CONTROL_REG_GCI_OTP_CONTROL_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_PROG_REG */
#define BTSS_SECURE_GCI_OTP_PROG_REG_GCI_OTP_PROG_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_PROG_REG_GCI_OTP_PROG_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_LAYOUT_REG */
#define BTSS_SECURE_GCI_OTP_LAYOUT_REG_GCI_OTP_LAYOUT_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_LAYOUT_REG_GCI_OTP_LAYOUT_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_LAYOUT_EXT_REG */
#define BTSS_SECURE_GCI_OTP_LAYOUT_EXT_REG_GCI_OTP_LAYOUT_EXT_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_LAYOUT_EXT_REG_GCI_OTP_LAYOUT_EXT_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.GCI_OTP_CONTROL_1_REG */
#define BTSS_SECURE_GCI_OTP_CONTROL_1_REG_GCI_OTP_CONTROL_1_REG_Pos 0UL
#define BTSS_SECURE_GCI_OTP_CONTROL_1_REG_GCI_OTP_CONTROL_1_REG_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_CTRL */
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_EPDS_MODE_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_EPDS_MODE_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_BT_CLK_ON_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_BT_CLK_ON_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_RPU_CLK_ON_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_RPU_CLK_ON_Msk 0x4UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_PRE_DS_CNT_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_PRE_DS_CNT_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_POST_DS_CNT_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_CTRL_CR_PDS_V2_CTRL_POST_DS_CNT_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_WAKE_TARGET */
#define BTSS_SECURE_CR_PDS_V2_WAKE_TARGET_CR_PDS_V2_WAKE_TARGET_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_WAKE_TARGET_CR_PDS_V2_WAKE_TARGET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_DP_THRESHOLD */
#define BTSS_SECURE_CR_PDS_V2_DP_THRESHOLD_CR_PDS_V2_DP_THRESHOLD_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_DP_THRESHOLD_CR_PDS_V2_DP_THRESHOLD_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_RFLDO_CTRL */
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_FORCE_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_FORCE_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_FORCE_VALUE_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_FORCE_VALUE_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_EPDS_VALUE_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_PD_EPDS_VALUE_Msk 0x4UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_READY_Pos 3UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_RFLDO_READY_Msk 0x8UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_XOSC_OFF_WHEN_LS_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_XOSC_OFF_WHEN_LS_Msk 0x10UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_XOSC_STA_CLR_Pos 31UL
#define BTSS_SECURE_CR_PDS_V2_RFLDO_CTRL_CR_PDS_V2_RFLDO_CTRL_XOSC_STA_CLR_Msk 0x80000000UL
/* BTSS_SECURE.CR_PDS_V2_XTAL_BUF_CTRL */
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_FORCE_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_FORCE_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_FORCE_VALUE_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_FORCE_VALUE_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_EPDS_VALUE_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_EPDS_VALUE_Msk 0x4UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_DLY_CNT_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_BUF_CTRL_CR_PDS_V2_XTAL_BUF_CTRL_XTAL_BB_PWRDN_DLY_CNT_Msk 0xFF00UL
/* BTSS_SECURE.CR_PDS_V2_XTAL_CORE_CTRL */
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_FORCE_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_FORCE_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_FORCE_VALUE_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_FORCE_VALUE_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_RESET_FORCE_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_RESET_FORCE_Msk 0x4UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_RESET_FORCE_VALUE_Pos 3UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_RESET_FORCE_VALUE_Msk 0x8UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_EPDS_VALUE_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_PWRDN_EPDS_VALUE_Msk 0x10UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_FW_XOSC_REQ_EN_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_FW_XOSC_REQ_EN_Msk 0x10000UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_READY_BAJA_Pos 17UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_READY_BAJA_Msk 0x20000UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_READY_DLY_Pos 18UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_CORE_CTRL_CR_PDS_V2_XTAL_CORE_CTRL_XTAL_READY_DLY_Msk 0x40000UL
/* BTSS_SECURE.CR_PDS_V2_XTAL_PU_TARGET */
#define BTSS_SECURE_CR_PDS_V2_XTAL_PU_TARGET_CR_PDS_V2_XTAL_PU_TARGET_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_PU_TARGET_CR_PDS_V2_XTAL_PU_TARGET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_XTAL_READY_CTRL */
#define BTSS_SECURE_CR_PDS_V2_XTAL_READY_CTRL_CR_PDS_V2_XTAL_READY_CTRL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_XTAL_READY_CTRL_CR_PDS_V2_XTAL_READY_CTRL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_BT_ACT_POWER_PU_TARGET */
#define BTSS_SECURE_CR_PDS_V2_BT_ACT_POWER_PU_TARGET_CR_PDS_V2_BT_ACT_POWER_PU_TARGET_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_BT_ACT_POWER_PU_TARGET_CR_PDS_V2_BT_ACT_POWER_PU_TARGET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_BTSS_AWAKE */
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_FW_BTSS_ACTIVE_STATUS_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_FW_BTSS_ACTIVE_STATUS_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HW_BTSS_ACTIVE_STATUS_ENABLE_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HW_BTSS_ACTIVE_STATUS_ENABLE_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HOST_WAKE_Pos 30UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HOST_WAKE_Msk 0x40000000UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HOST_AWAKE_Pos 31UL
#define BTSS_SECURE_CR_PDS_V2_BTSS_AWAKE_CR_PDS_V2_BTSS_AWAKE_HOST_AWAKE_Msk 0x80000000UL
/* BTSS_SECURE.CR_PDS_V2_MEM_CTRL */
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_CR_PDS_V2_MEM_CTRL_MEM_SD_EPDS_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_CR_PDS_V2_MEM_CTRL_MEM_SD_EPDS_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_CR_PDS_V2_MEM_CTRL_MEM_DS_EPDS_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_CR_PDS_V2_MEM_CTRL_MEM_DS_EPDS_Msk 0xFF00UL
/* BTSS_SECURE.CR_PDS_V2_MEM_CTRL_0 */
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_0_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_0_Msk 0x3UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_1_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_1_Msk 0xCUL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_2_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_2_Msk 0x30UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_3_Pos 6UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_3_Msk 0xC0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_4_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_4_Msk 0x300UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_5_Pos 10UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_5_Msk 0xC00UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_6_Pos 12UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_6_Msk 0x3000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_7_Pos 14UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_7_Msk 0xC000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_8_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_8_Msk 0x30000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_9_Pos 18UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_9_Msk 0xC0000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_10_Pos 20UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_10_Msk 0x300000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_11_Pos 22UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_11_Msk 0xC00000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_12_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_12_Msk 0x3000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_13_Pos 26UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_13_Msk 0xC000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_14_Pos 28UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_14_Msk 0x30000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_15_Pos 30UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_0_CR_PDS_V2_MEM_CTRL_0_MEM_MODE_ACT_15_Msk 0xC0000000UL
/* BTSS_SECURE.CR_PDS_V2_MEM_CTRL_1 */
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_0_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_0_Msk 0x3UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_1_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_1_Msk 0xCUL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_2_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_2_Msk 0x30UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_3_Pos 6UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_3_Msk 0xC0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_4_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_4_Msk 0x300UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_5_Pos 10UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_5_Msk 0xC00UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_6_Pos 12UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_6_Msk 0x3000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_7_Pos 14UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_7_Msk 0xC000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_8_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_8_Msk 0x30000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_9_Pos 18UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_9_Msk 0xC0000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_10_Pos 20UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_10_Msk 0x300000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_11_Pos 22UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_11_Msk 0xC00000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_12_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_12_Msk 0x3000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_13_Pos 26UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_13_Msk 0xC000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_14_Pos 28UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_14_Msk 0x30000000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_15_Pos 30UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_1_CR_PDS_V2_MEM_CTRL_1_MEM_MODE_LS_15_Msk 0xC0000000UL
/* BTSS_SECURE.CR_PDS_V2_MEM_CTRL_2 */
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_0_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_0_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_1_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_1_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_2_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_2_Msk 0x4UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_3_Pos 3UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_3_Msk 0x8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_4_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_4_Msk 0x10UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_5_Pos 5UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_5_Msk 0x20UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_6_Pos 6UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_6_Msk 0x40UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_7_Pos 7UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_7_Msk 0x80UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_8_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_8_Msk 0x100UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_9_Pos 9UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_9_Msk 0x200UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_10_Pos 10UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_10_Msk 0x400UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_11_Pos 11UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_11_Msk 0x800UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_12_Pos 12UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_12_Msk 0x1000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_13_Pos 13UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_13_Msk 0x2000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_14_Pos 14UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_14_Msk 0x4000UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_15_Pos 15UL
#define BTSS_SECURE_CR_PDS_V2_MEM_CTRL_2_CR_PDS_V2_MEM_CTRL_2_MEM_MODE_DS_15_Msk 0x8000UL
/* BTSS_SECURE.CR_PDS_V2_SRAM_CLK_GATE_OFF */
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_4_Pos 4UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_4_Msk 0x10UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_5_Pos 5UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_5_Msk 0x20UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_6_Pos 6UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_6_Msk 0x40UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_7_Pos 7UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_7_Msk 0x80UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_8_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_8_Msk 0x100UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_9_Pos 9UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_9_Msk 0x200UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_10_Pos 10UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_10_Msk 0x400UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_11_Pos 11UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_11_Msk 0x800UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_12_Pos 12UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_12_Msk 0x1000UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_13_Pos 13UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_13_Msk 0x2000UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_14_Pos 14UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_14_Msk 0x4000UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_15_Pos 15UL
#define BTSS_SECURE_CR_PDS_V2_SRAM_CLK_GATE_OFF_CR_PDS_V2_SRAM_CLK_GATE_OFF_MEM_CLK_OFF_15_Msk 0x8000UL
/* BTSS_SECURE.CR_PDS_V2_MEM_DLY */
#define BTSS_SECURE_CR_PDS_V2_MEM_DLY_CR_PDS_V2_MEM_DLY_MEM_SETUP_CNT_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_MEM_DLY_CR_PDS_V2_MEM_DLY_MEM_SETUP_CNT_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_MEM_DLY_CR_PDS_V2_MEM_DLY_MEM_RECOVER_CNT_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_MEM_DLY_CR_PDS_V2_MEM_DLY_MEM_RECOVER_CNT_Msk 0xFF00UL
/* BTSS_SECURE.CR_PDS_V2_LPO_SRC_SEL */
#define BTSS_SECURE_CR_PDS_V2_LPO_SRC_SEL_CR_PDS_V2_LPO_SRC_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_LPO_SRC_SEL_CR_PDS_V2_LPO_SRC_SEL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_SNAP */
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_RTC_COUNT_EN_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_RTC_COUNT_EN_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_AUTO_SNAP_EN_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_AUTO_SNAP_EN_Msk 0x2UL
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_RTC_CLR_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_SNAP_CR_PDS_V2_SNAP_RTC_CLR_Msk 0x4UL
/* BTSS_SECURE.CR_PDS_V2_STATUS */
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_HW_WENT_EPDS_STATUS_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_HW_WENT_EPDS_STATUS_Msk 0x1UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_FW_RESERVED_BITS_Pos 1UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_FW_RESERVED_BITS_Msk 0xFFFEUL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QREQ_N_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QREQ_N_Msk 0x10000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QACTIVE_Pos 17UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QACTIVE_Msk 0x20000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QACCEPT_N_Pos 18UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QACCEPT_N_Msk 0x40000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QDENY_Pos 19UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_VCCRF_PWR_QDENY_Msk 0x80000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QREQ_N_Pos 20UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QREQ_N_Msk 0x100000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QACTIVE_Pos 21UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QACTIVE_Msk 0x200000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QACCEPT_N_Pos 22UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QACCEPT_N_Msk 0x400000UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QDENY_Pos 23UL
#define BTSS_SECURE_CR_PDS_V2_STATUS_CR_PDS_V2_STATUS_XOSC_CLK_QDENY_Msk 0x800000UL
/* BTSS_SECURE.CR_PDS_V2_KEEPSTATE_0 */
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_0_CR_PDS_V2_KEEPSTATE_0_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_0_CR_PDS_V2_KEEPSTATE_0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_KEEPSTATE_1 */
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_1_CR_PDS_V2_KEEPSTATE_1_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_1_CR_PDS_V2_KEEPSTATE_1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_KEEPSTATE_2 */
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_2_CR_PDS_V2_KEEPSTATE_2_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_KEEPSTATE_2_CR_PDS_V2_KEEPSTATE_2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_SPARE */
#define BTSS_SECURE_CR_PDS_V2_SPARE_CR_PDS_V2_SPARE_UPI_RESERVED_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_SPARE_CR_PDS_V2_SPARE_UPI_RESERVED_Msk 0xFUL
#define BTSS_SECURE_CR_PDS_V2_SPARE_CR_PDS_V2_SPARE_CM3_LOCK_DEBUG_INV_Pos 15UL
#define BTSS_SECURE_CR_PDS_V2_SPARE_CR_PDS_V2_SPARE_CM3_LOCK_DEBUG_INV_Msk 0x8000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_CTRL_0 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_DEBUG_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_DEBUG_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_PHY_DEBUG_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_PHY_DEBUG_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_MAC_DEBUG_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_MAC_DEBUG_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_RPU_DEBUG_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_0_CR_PDS_V2_PAD_DBG_CTRL_0_RPU_DEBUG_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_CTRL_1 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_PCRC_DEBUG_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_PCRC_DEBUG_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_PTU_DEBUG_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_PTU_DEBUG_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_LCSS_DEBUG_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_1_CR_PDS_V2_PAD_DBG_CTRL_1_LCSS_DEBUG_SEL_Msk 0xFF0000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_CTRL_2 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_2_CR_PDS_V2_PAD_DBG_CTRL_2_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_CTRL_2_CR_PDS_V2_PAD_DBG_CTRL_2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_SMUX_0 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_0_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_0_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_1_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_1_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_2_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_2_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_3_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_0_CR_PDS_V2_PAD_DBG_SMUX_0_DEBUG_OUT_SMUX_3_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_SMUX_1 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_4_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_4_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_5_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_5_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_6_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_6_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_7_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_1_CR_PDS_V2_PAD_DBG_SMUX_1_DEBUG_OUT_SMUX_7_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_SMUX_2 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_8_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_8_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_9_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_9_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_10_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_10_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_11_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_2_CR_PDS_V2_PAD_DBG_SMUX_2_DEBUG_OUT_SMUX_11_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_DBG_SMUX_3 */
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_12_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_12_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_13_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_13_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_14_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_14_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_15_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_DBG_SMUX_3_CR_PDS_V2_PAD_DBG_SMUX_3_DEBUG_OUT_SMUX_15_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_RTC_COUNT_SNAPPED */
#define BTSS_SECURE_CR_PDS_V2_RTC_COUNT_SNAPPED_CR_PDS_V2_RTC_COUNT_SNAPPED_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_RTC_COUNT_SNAPPED_CR_PDS_V2_RTC_COUNT_SNAPPED_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED */
#define BTSS_SECURE_CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED_CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED_CR_PDS_V2_CTS_NAT_PSLOT_SNAPPED_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_CTS_NAT_SLOT_SNAPPED */
#define BTSS_SECURE_CR_PDS_V2_CTS_NAT_SLOT_SNAPPED_CR_PDS_V2_CTS_NAT_SLOT_SNAPPED_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_CTS_NAT_SLOT_SNAPPED_CR_PDS_V2_CTS_NAT_SLOT_SNAPPED_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CR_PDS_V2_PAD_MAC_DBG_SMUX_0 */
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_0_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_0_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_1_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_1_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_2_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_2_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_3_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_CR_PDS_V2_PAD_MAC_DBG_SMUX_0_MAC_DEBUG_OUT_SMUX_3_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_MAC_DBG_SMUX_1 */
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_4_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_4_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_5_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_5_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_6_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_6_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_7_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_CR_PDS_V2_PAD_MAC_DBG_SMUX_1_MAC_DEBUG_OUT_SMUX_7_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_MAC_DBG_SMUX_2 */
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_8_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_8_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_9_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_9_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_10_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_10_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_11_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_CR_PDS_V2_PAD_MAC_DBG_SMUX_2_MAC_DEBUG_OUT_SMUX_11_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_PAD_MAC_DBG_SMUX_3 */
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_15_SEL_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_15_SEL_Msk 0xFFUL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_14_SEL_Pos 8UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_14_SEL_Msk 0xFF00UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_13_SEL_Pos 16UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_13_SEL_Msk 0xFF0000UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_12_SEL_Pos 24UL
#define BTSS_SECURE_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_CR_PDS_V2_PAD_MAC_DBG_SMUX_3_MAC_DEBUG_OUT_SMUX_12_SEL_Msk 0xFF000000UL
/* BTSS_SECURE.CR_PDS_V2_DPSLP_XTAL_CORE_CTRL */
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_15_14_DPSLP_Pos 0UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_15_14_DPSLP_Msk 0x3UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL1_6_0_DPSLP_Pos 2UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL1_6_0_DPSLP_Msk 0x1FCUL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL3_11_DPSLP_Pos 9UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL3_11_DPSLP_Msk 0x200UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_6_0_DPSLP_Pos 10UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_6_0_DPSLP_Msk 0x1FC00UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_14_9_DPSLP_Pos 17UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_14_9_DPSLP_Msk 0x7E0000UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL_EXTRA2_3_0_DPSLP_Pos 23UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL_EXTRA2_3_0_DPSLP_Msk 0x7800000UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_13_OVERRIDE_EN_Pos 27UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_13_OVERRIDE_EN_Msk 0x8000000UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_13_OVERRIDE_VAL_Pos 28UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL0_13_OVERRIDE_VAL_Msk 0x10000000UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_8_DPSLP_Pos 29UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL4_8_DPSLP_Msk 0x20000000UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL_RESERVED_DPSLP_Pos 30UL
#define BTSS_SECURE_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_CR_PDS_V2_DPSLP_XTAL_CORE_CTRL_XTAL_CTRL_RESERVED_DPSLP_Msk 0xC0000000UL
/* BTSS_SECURE.CRYPTO_CTL */
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_P_Pos 0UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_P_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_NS_Pos 1UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_NS_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_PC_Pos 4UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_PC_Msk 0xF0UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_MS_Pos 8UL
#define BTSS_SECURE_CRYPTO_CTL_CRYPTO_CTL_MS_Msk 0xF00UL
/* BTSS_SECURE.CRYPTO_STATUS */
#define BTSS_SECURE_CRYPTO_STATUS_CRYPTO_STATUS_Pos 0UL
#define BTSS_SECURE_CRYPTO_STATUS_CRYPTO_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_AES_DESCR */
#define BTSS_SECURE_CRYPTO_AES_DESCR_CRYPTO_AES_DESCR_Pos 0UL
#define BTSS_SECURE_CRYPTO_AES_DESCR_CRYPTO_AES_DESCR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_VU_DESCR */
#define BTSS_SECURE_CRYPTO_VU_DESCR_CRYPTO_VU_DESCR_Pos 0UL
#define BTSS_SECURE_CRYPTO_VU_DESCR_CRYPTO_VU_DESCR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_SHA_DESCR */
#define BTSS_SECURE_CRYPTO_SHA_DESCR_CRYPTO_SHA_DESCR_Pos 0UL
#define BTSS_SECURE_CRYPTO_SHA_DESCR_CRYPTO_SHA_DESCR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_INTR_ERROR */
#define BTSS_SECURE_CRYPTO_INTR_ERROR_CRYPTO_INTR_ERROR_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_ERROR_CRYPTO_INTR_ERROR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_INTR_ERROR_SET */
#define BTSS_SECURE_CRYPTO_INTR_ERROR_SET_CRYPTO_INTR_ERROR_SET_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_ERROR_SET_CRYPTO_INTR_ERROR_SET_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_INTR_ERROR_MASK */
#define BTSS_SECURE_CRYPTO_INTR_ERROR_MASK_CRYPTO_INTR_ERROR_MASK_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_ERROR_MASK_CRYPTO_INTR_ERROR_MASK_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_INTR_ERROR_MASKED */
#define BTSS_SECURE_CRYPTO_INTR_ERROR_MASKED_CRYPTO_INTR_ERROR_MASKED_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_ERROR_MASKED_CRYPTO_INTR_ERROR_MASKED_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_CTL0 */
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_SAMPLE_CLOCK_DIV_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_SAMPLE_CLOCK_DIV_Msk 0xFFUL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_RED_CLOCK_DIV_Pos 8UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_RED_CLOCK_DIV_Msk 0xFF00UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_INIT_DELAY_Pos 16UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_INIT_DELAY_Msk 0xFF0000UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_VON_NEUMANN_CORR_Pos 24UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_VON_NEUMANN_CORR_Msk 0x1000000UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_FEEDBACK_EN_Pos 25UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_FEEDBACK_EN_Msk 0x2000000UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_STOP_ON_AP_DETECT_Pos 28UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_STOP_ON_AP_DETECT_Msk 0x10000000UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_STOP_ON_RC_DETECT_Pos 29UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL0_CRYPTO_TRNG_CTL0_STOP_ON_RC_DETECT_Msk 0x20000000UL
/* BTSS_SECURE.CRYPTO_TRNG_CTL1 */
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_RO11_EN_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_RO11_EN_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_RO15_EN_Pos 1UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_RO15_EN_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_GARO15_EN_Pos 2UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_GARO15_EN_Msk 0x4UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_GARO31_EN_Pos 3UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_GARO31_EN_Msk 0x8UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_FIRO15_EN_Pos 4UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_FIRO15_EN_Msk 0x10UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_FIRO31_EN_Pos 5UL
#define BTSS_SECURE_CRYPTO_TRNG_CTL1_CRYPTO_TRNG_CTL1_FIRO31_EN_Msk 0x20UL
/* BTSS_SECURE.CRYPTO_TRNG_STATUS */
#define BTSS_SECURE_CRYPTO_TRNG_STATUS_CRYPTO_TRNG_STATUS_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_STATUS_CRYPTO_TRNG_STATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_RESULT */
#define BTSS_SECURE_CRYPTO_TRNG_RESULT_CRYPTO_TRNG_RESULT_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_RESULT_CRYPTO_TRNG_RESULT_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_GARO_CTL */
#define BTSS_SECURE_CRYPTO_TRNG_GARO_CTL_CRYPTO_TRNG_GARO_CTL_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_GARO_CTL_CRYPTO_TRNG_GARO_CTL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_FIRO_CTL */
#define BTSS_SECURE_CRYPTO_TRNG_FIRO_CTL_CRYPTO_TRNG_FIRO_CTL_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_FIRO_CTL_CRYPTO_TRNG_FIRO_CTL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_MON_CTL */
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_BITSTREAM_SEL_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_BITSTREAM_SEL_Msk 0x3UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_AP_Pos 8UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_AP_Msk 0x100UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_RC_Pos 9UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_CTL_CRYPTO_TRNG_MON_CTL_RC_Msk 0x200UL
/* BTSS_SECURE.CRYPTO_TRNG_MON_RC_CTL */
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_CTL_CRYPTO_TRNG_MON_RC_CTL_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_CTL_CRYPTO_TRNG_MON_RC_CTL_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_MON_RC_STATUS0 */
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_STATUS0_CRYPTO_TRNG_MON_RC_STATUS0_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_STATUS0_CRYPTO_TRNG_MON_RC_STATUS0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_MON_RC_STATUS1 */
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_STATUS1_CRYPTO_TRNG_MON_RC_STATUS1_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_RC_STATUS1_CRYPTO_TRNG_MON_RC_STATUS1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_MON_AP_CTL */
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_CTL_CRYPTO_TRNG_MON_AP_CTL_CUTOFF_COUNT16_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_CTL_CRYPTO_TRNG_MON_AP_CTL_CUTOFF_COUNT16_Msk 0xFFFFUL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_CTL_CRYPTO_TRNG_MON_AP_CTL_WINDOW_SIZE_Pos 16UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_CTL_CRYPTO_TRNG_MON_AP_CTL_WINDOW_SIZE_Msk 0xFFFF0000UL
/* BTSS_SECURE.CRYPTO_TRNG_MON_AP_STATUS0 */
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS0_CRYPTO_TRNG_MON_AP_STATUS0_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS0_CRYPTO_TRNG_MON_AP_STATUS0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.CRYPTO_TRNG_MON_AP_STATUS1 */
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS1_CRYPTO_TRNG_MON_AP_STATUS1_OCC_COUNT_Pos 0UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS1_CRYPTO_TRNG_MON_AP_STATUS1_OCC_COUNT_Msk 0xFFFFUL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS1_CRYPTO_TRNG_MON_AP_STATUS1_WINDOW_INDEX_Pos 16UL
#define BTSS_SECURE_CRYPTO_TRNG_MON_AP_STATUS1_CRYPTO_TRNG_MON_AP_STATUS1_WINDOW_INDEX_Msk 0xFFFF0000UL
/* BTSS_SECURE.CRYPTO_INTR_TRNG */
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_INITIALIZED_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_INITIALIZED_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_DATA_AVAILABLE_Pos 1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_DATA_AVAILABLE_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_AP_DETECT_Pos 2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_AP_DETECT_Msk 0x4UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_RC_DETECT_Pos 3UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_CRYPTO_INTR_TRNG_RC_DETECT_Msk 0x8UL
/* BTSS_SECURE.CRYPTO_INTR_TRNG_SET */
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_INITIALIZED_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_INITIALIZED_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_DATA_AVAILABLE_Pos 1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_DATA_AVAILABLE_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_AP_DETECT_Pos 2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_AP_DETECT_Msk 0x4UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_RC_DETECT_Pos 3UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_SET_CRYPTO_INTR_TRNG_SET_RC_DETECT_Msk 0x8UL
/* BTSS_SECURE.CRYPTO_INTR_TRNG_MASK */
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_INITIALIZED_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_INITIALIZED_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_DATA_AVAILABLE_Pos 1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_DATA_AVAILABLE_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_AP_DETECT_Pos 2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_AP_DETECT_Msk 0x4UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_RC_DETECT_Pos 3UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASK_CRYPTO_INTR_TRNG_MASK_RC_DETECT_Msk 0x8UL
/* BTSS_SECURE.CRYPTO_INTR_TRNG_MASKED */
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_INITIALIZED_Pos 0UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_INITIALIZED_Msk 0x1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_DATA_AVAILABLE_Pos 1UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_DATA_AVAILABLE_Msk 0x2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_AP_DETECT_Pos 2UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_AP_DETECT_Msk 0x4UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_RC_DETECT_Pos 3UL
#define BTSS_SECURE_CRYPTO_INTR_TRNG_MASKED_CRYPTO_INTR_TRNG_MASKED_RC_DETECT_Msk 0x8UL
/* BTSS_SECURE.DMACINTSTATUS */
#define BTSS_SECURE_DMACINTSTATUS_DMACINTSTATUS_Pos 0UL
#define BTSS_SECURE_DMACINTSTATUS_DMACINTSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACINTTCSTATUS */
#define BTSS_SECURE_DMACINTTCSTATUS_DMACINTTCSTATUS_Pos 0UL
#define BTSS_SECURE_DMACINTTCSTATUS_DMACINTTCSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACINTTCCLEAR */
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC0_Pos 0UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC0_Msk 0x1UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC1_Pos 1UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC1_Msk 0x2UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC2_Pos 2UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC2_Msk 0x4UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC3_Pos 3UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC3_Msk 0x8UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC4_Pos 4UL
#define BTSS_SECURE_DMACINTTCCLEAR_DMACINTTCCLEAR_CLRINTTC4_Msk 0x10UL
/* BTSS_SECURE.DMACINTERRORSTATUS */
#define BTSS_SECURE_DMACINTERRORSTATUS_DMACINTERRORSTATUS_Pos 0UL
#define BTSS_SECURE_DMACINTERRORSTATUS_DMACINTERRORSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACINTERRCLR */
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR0_Pos 0UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR0_Msk 0x1UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR1_Pos 1UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR1_Msk 0x2UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR2_Pos 2UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR2_Msk 0x4UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR3_Pos 3UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR3_Msk 0x8UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR4_Pos 4UL
#define BTSS_SECURE_DMACINTERRCLR_DMACINTERRCLR_CLRINTERR4_Msk 0x10UL
/* BTSS_SECURE.RAWINTTCSTATUS */
#define BTSS_SECURE_RAWINTTCSTATUS_RAWINTTCSTATUS_Pos 0UL
#define BTSS_SECURE_RAWINTTCSTATUS_RAWINTTCSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACRAWINTERRORSTATUS */
#define BTSS_SECURE_DMACRAWINTERRORSTATUS_DMACRAWINTERRORSTATUS_Pos 0UL
#define BTSS_SECURE_DMACRAWINTERRORSTATUS_DMACRAWINTERRORSTATUS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACENBLDCHNS */
#define BTSS_SECURE_DMACENBLDCHNS_DMACENBLDCHNS_Pos 0UL
#define BTSS_SECURE_DMACENBLDCHNS_DMACENBLDCHNS_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACSOFTBREQ */
#define BTSS_SECURE_DMACSOFTBREQ_DMACSOFTBREQ_Pos 0UL
#define BTSS_SECURE_DMACSOFTBREQ_DMACSOFTBREQ_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACSOFTSREQ */
#define BTSS_SECURE_DMACSOFTSREQ_DMACSOFTSREQ_Pos 0UL
#define BTSS_SECURE_DMACSOFTSREQ_DMACSOFTSREQ_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACSOFTLBREQ */
#define BTSS_SECURE_DMACSOFTLBREQ_DMACSOFTLBREQ_Pos 0UL
#define BTSS_SECURE_DMACSOFTLBREQ_DMACSOFTLBREQ_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACSOFTLSREQ */
#define BTSS_SECURE_DMACSOFTLSREQ_DMACSOFTLSREQ_Pos 0UL
#define BTSS_SECURE_DMACSOFTLSREQ_DMACSOFTLSREQ_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACCONFIGURATION */
#define BTSS_SECURE_DMACCONFIGURATION_DMACCONFIGURATION_IDMACEN_Pos 0UL
#define BTSS_SECURE_DMACCONFIGURATION_DMACCONFIGURATION_IDMACEN_Msk 0x1UL
#define BTSS_SECURE_DMACCONFIGURATION_DMACCONFIGURATION_BIGENDIANM_Pos 1UL
#define BTSS_SECURE_DMACCONFIGURATION_DMACCONFIGURATION_BIGENDIANM_Msk 0x2UL
/* BTSS_SECURE.DMACSYNC */
#define BTSS_SECURE_DMACSYNC_DMACSYNC_Pos       0UL
#define BTSS_SECURE_DMACSYNC_DMACSYNC_Msk       0xFFFFFFFFUL
/* BTSS_SECURE.DMACC0SRCADDR */
#define BTSS_SECURE_DMACC0SRCADDR_DMACC0SRCADDR_Pos 0UL
#define BTSS_SECURE_DMACC0SRCADDR_DMACC0SRCADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC0DESTADDR */
#define BTSS_SECURE_DMACC0DESTADDR_DMACC0DESTADDR_Pos 0UL
#define BTSS_SECURE_DMACC0DESTADDR_DMACC0DESTADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC0LLI */
#define BTSS_SECURE_DMACC0LLI_DMACC0LLI_RESERVED_1_0_Pos 0UL
#define BTSS_SECURE_DMACC0LLI_DMACC0LLI_RESERVED_1_0_Msk 0x3UL
#define BTSS_SECURE_DMACC0LLI_DMACC0LLI_LLIADDRESSUB_Pos 2UL
#define BTSS_SECURE_DMACC0LLI_DMACC0LLI_LLIADDRESSUB_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.DMACC0CONTROL */
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_TRFSIZE_Pos 0UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_TRFSIZE_Msk 0xFFFUL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_SBSIZE_Pos 12UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_SBSIZE_Msk 0x7000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_IDBSIZE_Pos 15UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_IDBSIZE_Msk 0x38000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_ISWIDTH_Pos 18UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_ISWIDTH_Msk 0x1C0000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_IDWIDTH_Pos 21UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_IDWIDTH_Msk 0xE00000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_RESERVED_25_24_Pos 24UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_RESERVED_25_24_Msk 0x3000000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_SRCINCR_Pos 26UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_SRCINCR_Msk 0x4000000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_DESTINCR_Pos 27UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_DESTINCR_Msk 0x8000000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_PROTSTAT_Pos 28UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_PROTSTAT_Msk 0x70000000UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_INTTCENABLE_Pos 31UL
#define BTSS_SECURE_DMACC0CONTROL_DMACC0CONTROL_INTTCENABLE_Msk 0x80000000UL
/* BTSS_SECURE.DMACC0CONFIGURATION */
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_ICHANNELEN_Pos 0UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_ICHANNELEN_Msk 0x1UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_SRCPERIPH_Pos 1UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_SRCPERIPH_Msk 0x1EUL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_5_Pos 5UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_5_Msk 0x20UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_DSTPERIPH_Pos 6UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_DSTPERIPH_Msk 0x3C0UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_10_Pos 10UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_10_Msk 0x400UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_FLOWCNTL_Pos 11UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_FLOWCNTL_Msk 0x3800UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_ERRINTMASK_Pos 14UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_ERRINTMASK_Msk 0x4000UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_TCINTMASK_Pos 15UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_TCINTMASK_Msk 0x8000UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_CHLOCK_Pos 16UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_CHLOCK_Msk 0x10000UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_FIFONONEMPTY_Pos 17UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_FIFONONEMPTY_Msk 0x20000UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_IHALT_Pos 18UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_IHALT_Msk 0x40000UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_31_19_Pos 19UL
#define BTSS_SECURE_DMACC0CONFIGURATION_DMACC0CONFIGURATION_RESERVED_31_19_Msk 0xFFF80000UL
/* BTSS_SECURE.DMACC1SRCADDR */
#define BTSS_SECURE_DMACC1SRCADDR_DMACC1SRCADDR_Pos 0UL
#define BTSS_SECURE_DMACC1SRCADDR_DMACC1SRCADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC1DESTADDR */
#define BTSS_SECURE_DMACC1DESTADDR_DMACC1DESTADDR_Pos 0UL
#define BTSS_SECURE_DMACC1DESTADDR_DMACC1DESTADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC1LLI */
#define BTSS_SECURE_DMACC1LLI_DMACC1LLI_RESERVED_1_0_Pos 0UL
#define BTSS_SECURE_DMACC1LLI_DMACC1LLI_RESERVED_1_0_Msk 0x3UL
#define BTSS_SECURE_DMACC1LLI_DMACC1LLI_LLIADDRESSUB_Pos 2UL
#define BTSS_SECURE_DMACC1LLI_DMACC1LLI_LLIADDRESSUB_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.DMACC1CONTROL */
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_TRFSIZE_Pos 0UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_TRFSIZE_Msk 0xFFFUL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_SBSIZE_Pos 12UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_SBSIZE_Msk 0x7000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_IDBSIZE_Pos 15UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_IDBSIZE_Msk 0x38000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_ISWIDTH_Pos 18UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_ISWIDTH_Msk 0x1C0000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_IDWIDTH_Pos 21UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_IDWIDTH_Msk 0xE00000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_RESERVED_25_24_Pos 24UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_RESERVED_25_24_Msk 0x3000000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_SRCINCR_Pos 26UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_SRCINCR_Msk 0x4000000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_DESTINCR_Pos 27UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_DESTINCR_Msk 0x8000000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_PROTSTAT_Pos 28UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_PROTSTAT_Msk 0x70000000UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_INTTCENABLE_Pos 31UL
#define BTSS_SECURE_DMACC1CONTROL_DMACC1CONTROL_INTTCENABLE_Msk 0x80000000UL
/* BTSS_SECURE.DMACC1CONFIGURATION */
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_ICHANNELEN_Pos 0UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_ICHANNELEN_Msk 0x1UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_SRCPERIPH_Pos 1UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_SRCPERIPH_Msk 0x1EUL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_5_Pos 5UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_5_Msk 0x20UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_DSTPERIPH_Pos 6UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_DSTPERIPH_Msk 0x3C0UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_10_Pos 10UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_10_Msk 0x400UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_FLOWCNTL_Pos 11UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_FLOWCNTL_Msk 0x3800UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_ERRINTMASK_Pos 14UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_ERRINTMASK_Msk 0x4000UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_TCINTMASK_Pos 15UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_TCINTMASK_Msk 0x8000UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_CHLOCK_Pos 16UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_CHLOCK_Msk 0x10000UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_FIFONONEMPTY_Pos 17UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_FIFONONEMPTY_Msk 0x20000UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_IHALT_Pos 18UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_IHALT_Msk 0x40000UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_31_19_Pos 19UL
#define BTSS_SECURE_DMACC1CONFIGURATION_DMACC1CONFIGURATION_RESERVED_31_19_Msk 0xFFF80000UL
/* BTSS_SECURE.DMACC2SRCADDR */
#define BTSS_SECURE_DMACC2SRCADDR_DMACC2SRCADDR_Pos 0UL
#define BTSS_SECURE_DMACC2SRCADDR_DMACC2SRCADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC2DESTADDR */
#define BTSS_SECURE_DMACC2DESTADDR_DMACC2DESTADDR_Pos 0UL
#define BTSS_SECURE_DMACC2DESTADDR_DMACC2DESTADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC2LLI */
#define BTSS_SECURE_DMACC2LLI_DMACC2LLI_RESERVED_1_0_Pos 0UL
#define BTSS_SECURE_DMACC2LLI_DMACC2LLI_RESERVED_1_0_Msk 0x3UL
#define BTSS_SECURE_DMACC2LLI_DMACC2LLI_LLIADDRESSUB_Pos 2UL
#define BTSS_SECURE_DMACC2LLI_DMACC2LLI_LLIADDRESSUB_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.DMACC2CONTROL */
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_TRFSIZE_Pos 0UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_TRFSIZE_Msk 0xFFFUL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_SBSIZE_Pos 12UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_SBSIZE_Msk 0x7000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_IDBSIZE_Pos 15UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_IDBSIZE_Msk 0x38000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_ISWIDTH_Pos 18UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_ISWIDTH_Msk 0x1C0000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_IDWIDTH_Pos 21UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_IDWIDTH_Msk 0xE00000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_RESERVED_25_24_Pos 24UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_RESERVED_25_24_Msk 0x3000000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_SRCINCR_Pos 26UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_SRCINCR_Msk 0x4000000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_DESTINCR_Pos 27UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_DESTINCR_Msk 0x8000000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_PROTSTAT_Pos 28UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_PROTSTAT_Msk 0x70000000UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_INTTCENABLE_Pos 31UL
#define BTSS_SECURE_DMACC2CONTROL_DMACC2CONTROL_INTTCENABLE_Msk 0x80000000UL
/* BTSS_SECURE.DMACC2CONFIGURATION */
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_ICHANNELEN_Pos 0UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_ICHANNELEN_Msk 0x1UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_SRCPERIPH_Pos 1UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_SRCPERIPH_Msk 0x1EUL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_5_Pos 5UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_5_Msk 0x20UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_DSTPERIPH_Pos 6UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_DSTPERIPH_Msk 0x3C0UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_10_Pos 10UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_10_Msk 0x400UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_FLOWCNTL_Pos 11UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_FLOWCNTL_Msk 0x3800UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_ERRINTMASK_Pos 14UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_ERRINTMASK_Msk 0x4000UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_TCINTMASK_Pos 15UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_TCINTMASK_Msk 0x8000UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_CHLOCK_Pos 16UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_CHLOCK_Msk 0x10000UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_FIFONONEMPTY_Pos 17UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_FIFONONEMPTY_Msk 0x20000UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_IHALT_Pos 18UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_IHALT_Msk 0x40000UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_31_19_Pos 19UL
#define BTSS_SECURE_DMACC2CONFIGURATION_DMACC2CONFIGURATION_RESERVED_31_19_Msk 0xFFF80000UL
/* BTSS_SECURE.DMACC3SRCADDR */
#define BTSS_SECURE_DMACC3SRCADDR_DMACC3SRCADDR_Pos 0UL
#define BTSS_SECURE_DMACC3SRCADDR_DMACC3SRCADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC3DESTADDR */
#define BTSS_SECURE_DMACC3DESTADDR_DMACC3DESTADDR_Pos 0UL
#define BTSS_SECURE_DMACC3DESTADDR_DMACC3DESTADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC3LLI */
#define BTSS_SECURE_DMACC3LLI_DMACC3LLI_RESERVED_1_0_Pos 0UL
#define BTSS_SECURE_DMACC3LLI_DMACC3LLI_RESERVED_1_0_Msk 0x3UL
#define BTSS_SECURE_DMACC3LLI_DMACC3LLI_LLIADDRESSUB_Pos 2UL
#define BTSS_SECURE_DMACC3LLI_DMACC3LLI_LLIADDRESSUB_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.DMACC3CONTROL */
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_TRFSIZE_Pos 0UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_TRFSIZE_Msk 0xFFFUL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_SBSIZE_Pos 12UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_SBSIZE_Msk 0x7000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_IDBSIZE_Pos 15UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_IDBSIZE_Msk 0x38000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_ISWIDTH_Pos 18UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_ISWIDTH_Msk 0x1C0000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_IDWIDTH_Pos 21UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_IDWIDTH_Msk 0xE00000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_RESERVED_25_24_Pos 24UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_RESERVED_25_24_Msk 0x3000000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_SRCINCR_Pos 26UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_SRCINCR_Msk 0x4000000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_DESTINCR_Pos 27UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_DESTINCR_Msk 0x8000000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_PROTSTAT_Pos 28UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_PROTSTAT_Msk 0x70000000UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_INTTCENABLE_Pos 31UL
#define BTSS_SECURE_DMACC3CONTROL_DMACC3CONTROL_INTTCENABLE_Msk 0x80000000UL
/* BTSS_SECURE.DMACC3CONFIGURATION */
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_ICHANNELEN_Pos 0UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_ICHANNELEN_Msk 0x1UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_SRCPERIPH_Pos 1UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_SRCPERIPH_Msk 0x1EUL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_5_Pos 5UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_5_Msk 0x20UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_DSTPERIPH_Pos 6UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_DSTPERIPH_Msk 0x3C0UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_10_Pos 10UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_10_Msk 0x400UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_FLOWCNTL_Pos 11UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_FLOWCNTL_Msk 0x3800UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_ERRINTMASK_Pos 14UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_ERRINTMASK_Msk 0x4000UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_TCINTMASK_Pos 15UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_TCINTMASK_Msk 0x8000UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_CHLOCK_Pos 16UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_CHLOCK_Msk 0x10000UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_FIFONONEMPTY_Pos 17UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_FIFONONEMPTY_Msk 0x20000UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_IHALT_Pos 18UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_IHALT_Msk 0x40000UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_31_19_Pos 19UL
#define BTSS_SECURE_DMACC3CONFIGURATION_DMACC3CONFIGURATION_RESERVED_31_19_Msk 0xFFF80000UL
/* BTSS_SECURE.DMACC4SRCADDR */
#define BTSS_SECURE_DMACC4SRCADDR_DMACC4SRCADDR_Pos 0UL
#define BTSS_SECURE_DMACC4SRCADDR_DMACC4SRCADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC4DESTADDR */
#define BTSS_SECURE_DMACC4DESTADDR_DMACC4DESTADDR_Pos 0UL
#define BTSS_SECURE_DMACC4DESTADDR_DMACC4DESTADDR_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACC4LLI */
#define BTSS_SECURE_DMACC4LLI_DMACC4LLI_RESERVED_1_0_Pos 0UL
#define BTSS_SECURE_DMACC4LLI_DMACC4LLI_RESERVED_1_0_Msk 0x3UL
#define BTSS_SECURE_DMACC4LLI_DMACC4LLI_LLIADDRESSUB_Pos 2UL
#define BTSS_SECURE_DMACC4LLI_DMACC4LLI_LLIADDRESSUB_Msk 0xFFFFFFFCUL
/* BTSS_SECURE.DMACC4CONTROL */
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_TRFSIZE_Pos 0UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_TRFSIZE_Msk 0xFFFUL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_SBSIZE_Pos 12UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_SBSIZE_Msk 0x7000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_IDBSIZE_Pos 15UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_IDBSIZE_Msk 0x38000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_ISWIDTH_Pos 18UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_ISWIDTH_Msk 0x1C0000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_IDWIDTH_Pos 21UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_IDWIDTH_Msk 0xE00000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_RESERVED_25_24_Pos 24UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_RESERVED_25_24_Msk 0x3000000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_SRCINCR_Pos 26UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_SRCINCR_Msk 0x4000000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_DESTINCR_Pos 27UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_DESTINCR_Msk 0x8000000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_PROTSTAT_Pos 28UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_PROTSTAT_Msk 0x70000000UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_INTTCENABLE_Pos 31UL
#define BTSS_SECURE_DMACC4CONTROL_DMACC4CONTROL_INTTCENABLE_Msk 0x80000000UL
/* BTSS_SECURE.DMACC4CONFIGURATION */
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_ICHANNELEN_Pos 0UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_ICHANNELEN_Msk 0x1UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_SRCPERIPH_Pos 1UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_SRCPERIPH_Msk 0x1EUL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_5_Pos 5UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_5_Msk 0x20UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_DSTPERIPH_Pos 6UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_DSTPERIPH_Msk 0x3C0UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_10_Pos 10UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_10_Msk 0x400UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_FLOWCNTL_Pos 11UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_FLOWCNTL_Msk 0x3800UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_ERRINTMASK_Pos 14UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_ERRINTMASK_Msk 0x4000UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_TCINTMASK_Pos 15UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_TCINTMASK_Msk 0x8000UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_CHLOCK_Pos 16UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_CHLOCK_Msk 0x10000UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_FIFONONEMPTY_Pos 17UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_FIFONONEMPTY_Msk 0x20000UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_IHALT_Pos 18UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_IHALT_Msk 0x40000UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_31_19_Pos 19UL
#define BTSS_SECURE_DMACC4CONFIGURATION_DMACC4CONFIGURATION_RESERVED_31_19_Msk 0xFFF80000UL
/* BTSS_SECURE.DMACTCR */
#define BTSS_SECURE_DMACTCR_DMACTCR_Pos         0UL
#define BTSS_SECURE_DMACTCR_DMACTCR_Msk         0xFFFFFFFFUL
/* BTSS_SECURE.DMACITOP1 */
#define BTSS_SECURE_DMACITOP1_DMACITOP1_Pos     0UL
#define BTSS_SECURE_DMACITOP1_DMACITOP1_Msk     0xFFFFFFFFUL
/* BTSS_SECURE.DMACITOP2 */
#define BTSS_SECURE_DMACITOP2_DMACITOP2_Pos     0UL
#define BTSS_SECURE_DMACITOP2_DMACITOP2_Msk     0xFFFFFFFFUL
/* BTSS_SECURE.DMACITOP3 */
#define BTSS_SECURE_DMACITOP3_DMACITOP3_DMACINTTC_Pos 0UL
#define BTSS_SECURE_DMACITOP3_DMACITOP3_DMACINTTC_Msk 0x1UL
#define BTSS_SECURE_DMACITOP3_DMACITOP3_DMACINTERR_Pos 1UL
#define BTSS_SECURE_DMACITOP3_DMACITOP3_DMACINTERR_Msk 0x2UL
/* BTSS_SECURE.DMACPERIPHID0 */
#define BTSS_SECURE_DMACPERIPHID0_DMACPERIPHID0_Pos 0UL
#define BTSS_SECURE_DMACPERIPHID0_DMACPERIPHID0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPERIPHID1 */
#define BTSS_SECURE_DMACPERIPHID1_DMACPERIPHID1_Pos 0UL
#define BTSS_SECURE_DMACPERIPHID1_DMACPERIPHID1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPERIPHID2 */
#define BTSS_SECURE_DMACPERIPHID2_DMACPERIPHID2_REVISION_Pos 0UL
#define BTSS_SECURE_DMACPERIPHID2_DMACPERIPHID2_REVISION_Msk 0xFUL
#define BTSS_SECURE_DMACPERIPHID2_DMACPERIPHID2_PERIPHID2_Pos 4UL
#define BTSS_SECURE_DMACPERIPHID2_DMACPERIPHID2_PERIPHID2_Msk 0xF0UL
/* BTSS_SECURE.DMACPERIPHID3 */
#define BTSS_SECURE_DMACPERIPHID3_DMACPERIPHID3_Pos 0UL
#define BTSS_SECURE_DMACPERIPHID3_DMACPERIPHID3_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPCELLID0 */
#define BTSS_SECURE_DMACPCELLID0_DMACPCELLID0_Pos 0UL
#define BTSS_SECURE_DMACPCELLID0_DMACPCELLID0_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPCELLID1 */
#define BTSS_SECURE_DMACPCELLID1_DMACPCELLID1_Pos 0UL
#define BTSS_SECURE_DMACPCELLID1_DMACPCELLID1_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPCELLID2 */
#define BTSS_SECURE_DMACPCELLID2_DMACPCELLID2_Pos 0UL
#define BTSS_SECURE_DMACPCELLID2_DMACPCELLID2_Msk 0xFFFFFFFFUL
/* BTSS_SECURE.DMACPCELLID3 */
#define BTSS_SECURE_DMACPCELLID3_DMACPCELLID3_Pos 0UL
#define BTSS_SECURE_DMACPCELLID3_DMACPCELLID3_Msk 0xFFFFFFFFUL


#endif /* _CYIP_BTSS_H_ */


/* [] END OF FILE */
