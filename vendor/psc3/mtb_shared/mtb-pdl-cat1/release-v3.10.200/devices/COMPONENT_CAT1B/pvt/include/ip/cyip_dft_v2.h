/***************************************************************************//**
* \file cyip_dft_v2.h
*
* \brief
* DFT IP definitions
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

#ifndef _CYIP_DFT_V2_H_
#define _CYIP_DFT_V2_H_

#include "cyip_headers.h"

/*******************************************************************************
*                                     DFT
*******************************************************************************/

#define DFT_SECTION_SIZE                        0x00001000UL

/**
  * \brief BIST Interface Peripheral (DFT)
  */
typedef struct {
  __IOM uint32_t DFT_CHAIN_CTL;                 /*!< 0x00000000 Configure test control chain */
   __IM uint32_t RESERVED[3];
  __IOM uint32_t DFT_BISR_CTL;                  /*!< 0x00000010 Configure BISR */
   __IM uint32_t DFT_BISR_STATUS;               /*!< 0x00000014 BISR STATUS */
   __IM uint32_t RESERVED1[3];
  __IOM uint32_t BISTMON;                       /*!< 0x00000024 Monitor BIST */
  __IOM uint32_t BISTMON_SET;                   /*!< 0x00000028 Monitor BIST Set */
   __IM uint32_t RESERVED2;
  __IOM uint32_t DFT_FW;                        /*!< 0x00000030 Generic DFT Firmware control */
  __IOM uint32_t DFT_FW_CLEAR;                  /*!< 0x00000034 Generic DFT Firmware control Clear */
   __IM uint32_t RESERVED3[2];
   __IM uint32_t BISTMON_LBIST_COMPLETED;       /*!< 0x00000040 Monitor LBIST completed */
   __IM uint32_t RESERVED4[3];
   __IM uint32_t BISTMON_MBIST0_COMPLETED;      /*!< 0x00000050 Monitor MBIST0 completed */
   __IM uint32_t BISTMON_MBIST1_COMPLETED;      /*!< 0x00000054 Monitor MBIST1 completed */
   __IM uint32_t BISTMON_MBIST2_COMPLETED;      /*!< 0x00000058 Monitor MBIST2 completed */
   __IM uint32_t BISTMON_MBIST3_COMPLETED;      /*!< 0x0000005C Monitor MBIST3 completed */
  __IOM uint32_t DIRECT_MBIST_CTL;              /*!< 0x00000060 Direct MBIST access control register */
   __IM uint32_t DIRECT_MBIST_STATUS;           /*!< 0x00000064 Direct MBIST access status register */
   __IM uint32_t RESERVED5[2];
  __IOM uint32_t DIRECT_MBIST0_SEL;             /*!< 0x00000070 Direct MBIST access select register 0 */
  __IOM uint32_t DIRECT_MBIST1_SEL;             /*!< 0x00000074 Direct MBIST access select register 1 */
  __IOM uint32_t DIRECT_MBIST2_SEL;             /*!< 0x00000078 Direct MBIST access select register 2 */
  __IOM uint32_t DIRECT_MBIST3_SEL;             /*!< 0x0000007C Direct MBIST access select register 3 */
   __IM uint32_t DIRECT_MBIST0_RESULT;          /*!< 0x00000080 Direct MBIST access result register 0 */
   __IM uint32_t DIRECT_MBIST1_RESULT;          /*!< 0x00000084 Direct MBIST access result register 1 */
   __IM uint32_t DIRECT_MBIST2_RESULT;          /*!< 0x00000088 Direct MBIST access result register 2 */
   __IM uint32_t DIRECT_MBIST3_RESULT;          /*!< 0x0000008C Direct MBIST access result register 3 */
} DFT_Type;                                     /*!< Size = 144 (0x90) */


/* DFT.DFT_CHAIN_CTL */
#define DFT_DFT_CHAIN_CTL_UPDATE_Pos            0UL
#define DFT_DFT_CHAIN_CTL_UPDATE_Msk            0x1UL
#define DFT_DFT_CHAIN_CTL_CAPTURE_Pos           1UL
#define DFT_DFT_CHAIN_CTL_CAPTURE_Msk           0x2UL
#define DFT_DFT_CHAIN_CTL_IO_LOOPBACK_Pos       2UL
#define DFT_DFT_CHAIN_CTL_IO_LOOPBACK_Msk       0x4UL
#define DFT_DFT_CHAIN_CTL_FLASH_DBI_START_Pos   3UL
#define DFT_DFT_CHAIN_CTL_FLASH_DBI_START_Msk   0x8UL
#define DFT_DFT_CHAIN_CTL_CLOCK_DIV_Pos         8UL
#define DFT_DFT_CHAIN_CTL_CLOCK_DIV_Msk         0x300UL
#define DFT_DFT_CHAIN_CTL_CLOCK_IMO_SEL_Pos     11UL
#define DFT_DFT_CHAIN_CTL_CLOCK_IMO_SEL_Msk     0x800UL
#define DFT_DFT_CHAIN_CTL_CLOCK_IO_SEL_Pos      13UL
#define DFT_DFT_CHAIN_CTL_CLOCK_IO_SEL_Msk      0x6000UL
#define DFT_DFT_CHAIN_CTL_EXTRA_Pos             24UL
#define DFT_DFT_CHAIN_CTL_EXTRA_Msk             0xF000000UL
/* DFT.DFT_BISR_CTL */
#define DFT_DFT_BISR_CTL_BISR_CLOCK_EN_Pos      0UL
#define DFT_DFT_BISR_CTL_BISR_CLOCK_EN_Msk      0x1UL
#define DFT_DFT_BISR_CTL_BISR_EN_Pos            1UL
#define DFT_DFT_BISR_CTL_BISR_EN_Msk            0x2UL
#define DFT_DFT_BISR_CTL_BISR_CHAIN_EN_Pos      16UL
#define DFT_DFT_BISR_CTL_BISR_CHAIN_EN_Msk      0xFFFF0000UL
/* DFT.DFT_BISR_STATUS */
#define DFT_DFT_BISR_STATUS_BISR_LOAD_DONE_Pos  0UL
#define DFT_DFT_BISR_STATUS_BISR_LOAD_DONE_Msk  0x1UL
#define DFT_DFT_BISR_STATUS_BISR_LOAD_SUCCESS_Pos 1UL
#define DFT_DFT_BISR_STATUS_BISR_LOAD_SUCCESS_Msk 0x2UL
#define DFT_DFT_BISR_STATUS_BISR_CHAIN_DONE_Pos 16UL
#define DFT_DFT_BISR_STATUS_BISR_CHAIN_DONE_Msk 0xFFFF0000UL
/* DFT.BISTMON */
#define DFT_BISTMON_LBIST_SCAN_Pos              0UL
#define DFT_BISTMON_LBIST_SCAN_Msk              0xFUL
#define DFT_BISTMON_MBIST_Pos                   4UL
#define DFT_BISTMON_MBIST_Msk                   0xF0UL
#define DFT_BISTMON_FLASH_DBI_Pos               8UL
#define DFT_BISTMON_FLASH_DBI_Msk               0xF00UL
#define DFT_BISTMON_IOBSC_Pos                   12UL
#define DFT_BISTMON_IOBSC_Msk                   0xF000UL
/* DFT.BISTMON_SET */
#define DFT_BISTMON_SET_LBIST_SCAN_Pos          0UL
#define DFT_BISTMON_SET_LBIST_SCAN_Msk          0xFUL
#define DFT_BISTMON_SET_MBIST_Pos               4UL
#define DFT_BISTMON_SET_MBIST_Msk               0xF0UL
#define DFT_BISTMON_SET_FLASH_DBI_Pos           8UL
#define DFT_BISTMON_SET_FLASH_DBI_Msk           0xF00UL
#define DFT_BISTMON_SET_IOBSC_Pos               12UL
#define DFT_BISTMON_SET_IOBSC_Msk               0xF000UL
/* DFT.DFT_FW */
#define DFT_DFT_FW_FW_Pos                       0UL
#define DFT_DFT_FW_FW_Msk                       0xFFFFUL
/* DFT.DFT_FW_CLEAR */
#define DFT_DFT_FW_CLEAR_FW_Pos                 0UL
#define DFT_DFT_FW_CLEAR_FW_Msk                 0xFFFFUL
/* DFT.BISTMON_LBIST_COMPLETED */
#define DFT_BISTMON_LBIST_COMPLETED_LBIST_COMPLETED_Pos 0UL
#define DFT_BISTMON_LBIST_COMPLETED_LBIST_COMPLETED_Msk 0xFFFFFFFFUL
/* DFT.BISTMON_MBIST0_COMPLETED */
#define DFT_BISTMON_MBIST0_COMPLETED_MBIST_COMPLETED_Pos 0UL
#define DFT_BISTMON_MBIST0_COMPLETED_MBIST_COMPLETED_Msk 0xFFFFFFFFUL
/* DFT.BISTMON_MBIST1_COMPLETED */
#define DFT_BISTMON_MBIST1_COMPLETED_MBIST_COMPLETED_Pos 0UL
#define DFT_BISTMON_MBIST1_COMPLETED_MBIST_COMPLETED_Msk 0xFFFFFFFFUL
/* DFT.BISTMON_MBIST2_COMPLETED */
#define DFT_BISTMON_MBIST2_COMPLETED_MBIST_COMPLETED_Pos 0UL
#define DFT_BISTMON_MBIST2_COMPLETED_MBIST_COMPLETED_Msk 0xFFFFFFFFUL
/* DFT.BISTMON_MBIST3_COMPLETED */
#define DFT_BISTMON_MBIST3_COMPLETED_MBIST_COMPLETED_Pos 0UL
#define DFT_BISTMON_MBIST3_COMPLETED_MBIST_COMPLETED_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST_CTL */
#define DFT_DIRECT_MBIST_CTL_BIST_INIT_Pos      0UL
#define DFT_DIRECT_MBIST_CTL_BIST_INIT_Msk      0x1UL
#define DFT_DIRECT_MBIST_CTL_BIST_START_Pos     1UL
#define DFT_DIRECT_MBIST_CTL_BIST_START_Msk     0x2UL
#define DFT_DIRECT_MBIST_CTL_BIST_STEP_SEL_EN_Pos 2UL
#define DFT_DIRECT_MBIST_CTL_BIST_STEP_SEL_EN_Msk 0x4UL
#define DFT_DIRECT_MBIST_CTL_BIST_MEM_SEL_EN_Pos 3UL
#define DFT_DIRECT_MBIST_CTL_BIST_MEM_SEL_EN_Msk 0x8UL
#define DFT_DIRECT_MBIST_CTL_BIST_STEP_SEL_Pos  4UL
#define DFT_DIRECT_MBIST_CTL_BIST_STEP_SEL_Msk  0xF0UL
#define DFT_DIRECT_MBIST_CTL_BAP_MASK_Pos       8UL
#define DFT_DIRECT_MBIST_CTL_BAP_MASK_Msk       0xFF00UL
#define DFT_DIRECT_MBIST_CTL_BIST_MEM_SEL_Pos   16UL
#define DFT_DIRECT_MBIST_CTL_BIST_MEM_SEL_Msk   0xFFFF0000UL
/* DFT.DIRECT_MBIST_STATUS */
#define DFT_DIRECT_MBIST_STATUS_BIST_PASS_Pos   0UL
#define DFT_DIRECT_MBIST_STATUS_BIST_PASS_Msk   0x1UL
#define DFT_DIRECT_MBIST_STATUS_BIST_DONE_Pos   1UL
#define DFT_DIRECT_MBIST_STATUS_BIST_DONE_Msk   0x2UL
/* DFT.DIRECT_MBIST0_SEL */
#define DFT_DIRECT_MBIST0_SEL_BIST_CTRL_SEL_Pos 0UL
#define DFT_DIRECT_MBIST0_SEL_BIST_CTRL_SEL_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST1_SEL */
#define DFT_DIRECT_MBIST1_SEL_BIST_CTRL_SEL_Pos 0UL
#define DFT_DIRECT_MBIST1_SEL_BIST_CTRL_SEL_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST2_SEL */
#define DFT_DIRECT_MBIST2_SEL_BIST_CTRL_SEL_Pos 0UL
#define DFT_DIRECT_MBIST2_SEL_BIST_CTRL_SEL_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST3_SEL */
#define DFT_DIRECT_MBIST3_SEL_BIST_CTRL_SEL_Pos 0UL
#define DFT_DIRECT_MBIST3_SEL_BIST_CTRL_SEL_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST0_RESULT */
#define DFT_DIRECT_MBIST0_RESULT_BIST_CTRL_PASS_Pos 0UL
#define DFT_DIRECT_MBIST0_RESULT_BIST_CTRL_PASS_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST1_RESULT */
#define DFT_DIRECT_MBIST1_RESULT_BIST_CTRL_PASS_Pos 0UL
#define DFT_DIRECT_MBIST1_RESULT_BIST_CTRL_PASS_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST2_RESULT */
#define DFT_DIRECT_MBIST2_RESULT_BIST_CTRL_PASS_Pos 0UL
#define DFT_DIRECT_MBIST2_RESULT_BIST_CTRL_PASS_Msk 0xFFFFFFFFUL
/* DFT.DIRECT_MBIST3_RESULT */
#define DFT_DIRECT_MBIST3_RESULT_BIST_CTRL_PASS_Pos 0UL
#define DFT_DIRECT_MBIST3_RESULT_BIST_CTRL_PASS_Msk 0xFFFFFFFFUL


#endif /* _CYIP_DFT_V2_H_ */


/* [] END OF FILE */
