/***************************************************************************//**
* \file cyip_efuse_data_v3_psc3.h
*
* \brief
* EFUSE_DATA IP definitions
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

#ifndef _CYIP_EFUSE_DATA_V3_PSC3_H_
#define _CYIP_EFUSE_DATA_V3_PSC3_H_

#include "cyip_headers.h"

/*******************************************************************************
*                                  EFUSE_DATA
*******************************************************************************/

#define EFUSE_DATA_SECTION_SIZE                 0x00000200UL

/**
  * \brief eFUSE memory (EFUSE_DATA)
  */
typedef struct {
  __IOM uint32_t BOOTROW;                       /*!< 0x00000000 BOOTROW contains magic key, LCS */
  __IOM uint32_t NUM_ZEROS;                     /*!< 0x00000004 Number of zeros for Asset hash, Factory hash, Secure hash,
                                                                Protected FW hash */
  __IOM uint32_t UNUSED_WORD;                   /*!< 0x00000008 Unused 32-bit word */
  __IOM uint32_t BASIC_TRIM_0;                  /*!< 0x0000000C Basic Trim 0 (Power Reference Trim) */
  __IOM uint32_t BASIC_TRIM_1;                  /*!< 0x00000010 Basic Trim 1 (Clock IMO Trim) */
  __IOM uint32_t BASIC_TRIM_2;                  /*!< 0x00000014 Basic Trim 2 (Clock IHO Trim) */
  __IOM uint32_t BASIC_TRIM_3;                  /*!< 0x00000018 Basic Trim 3 (Clock CCO Trim) */
  __IOM uint32_t BASIC_TRIM_4;                  /*!< 0x0000001C Basic Trim 4 (Power BODOVP Trim and Power Switching Regulator
                                                                Trim) */
  __IOM uint32_t BASIC_TRIM_5;                  /*!< 0x00000020 Basic Trim 5 (Clock CCO Trim, Power PMU Trim, and Number of
                                                                Zeros 0) */
  __IOM uint32_t WOUNDING;                      /*!< 0x00000024 Wounding (CPUSS_RAM, LIN, CAN_FD), ICV Key Revocation, and
                                                                Number of Zeros 2 */
   __IM uint32_t RESERVED[2];
  __IOM uint32_t FLASH_TRIMS_0;                 /*!< 0x00000030 CAL_CTL1[18;15] - IPREF_TC_HV (4b) CAL_CTL1[14;10] -
                                                                IPREF_TRIM_HV (5b) CAL_CTL1[9;6] - ICREF_TC_TRIM_HV (4b)
                                                                CAL_CTL1[5;0] - ICREF_TRIM_HV (6b) CAL_CTL0[17;14] -
                                                                VBG_TC_TRIM_HV (4b) CAL_CTL0[13;8] - VBG_TRIM_HV (6b) */
  __IOM uint32_t FLASH_TRIMS_1;                 /*!< 0x00000034 CAL_CTL4[12:7] - ITIM_ULP_HV (6b) CAL_CTL4[1;0] -
                                                                VLIM_TRIM_ULP_HV (2b) CAL_CTL3[6] - OSC_TEMPCO_HV (1b)
                                                                CAL_CTL3[4] - OSC_RANGE_TRIM_HV (1b) CAL_CTL3[3;0] - OSC_TRIM_HV
                                                                (4b) CAL_CTL2[17:10] - IDAC_LP_HV (8b) CAL_CTL2[7:0] -
                                                                IDAC_ULP_HV (8b) */
  __IOM uint32_t FLASH_TRIMS_2;                 /*!< 0x00000038 CAL_CTL6[19;18] - SA_CTL_TRIM_T6_LP_HV (2b) CAL_CTL6[17;15] -
                                                                SA_CTL_TRIM_T5_LP_HV (3b) CAL_CTL6[14;12] - SA_CTL_TRIM_T4_LP_HV
                                                                (3b) CAL_CTL6[11;10] - SA_CTL_TRIM_T1_LP_HV (2b) CAL_CTL6[9;8] -
                                                                SA_CTL_TRIM_T6_ULP_HV (2b) CAL_CTL6[7;5] - SA_CTL_TRIM_T5_ULP_HV
                                                                (3b) CAL_CTL6[4;2] - SA_CTL_TRIM_T4_ULP_HV (3b) CAL_CTL6[1;0] -
                                                                SA_CTL_TRIM_T1_ULP_HV (2b) CAL_CTL5[12;7] - ITIM_LP_HV (6b)
                                                                CAL_CTL5[6;5] - SDAC_LP_HV (2b) CAL_CTL5[1;0] - VLIM_TRIM_LP_HV
                                                                (2b) */
  __IOM uint32_t FLASH_TRIMS_3;                 /*!< 0x0000003C EFUSE_NUM_ZEROS[6:0], num zeros for FLASH_TRIMS_0 to
                                                                FLASH_TRIM_3 (7b) RED_CTL01[25;24] - Redundancy enable S1 and
                                                                AXA (2b) RED_CTL01[23;16] - Bad row pair address for Sector 1
                                                                (8b) */
  __IOM uint32_t SECURE_HASH[4];                /*!< 0x00000040 16 bytes Hash of OEM_ROT_KEY_1, OEM_ROT_KEY_2, OEM_POLICY */
  __IOM uint32_t PROTECTED_FW_HASH[4];          /*!< 0x00000050 PROTECTED_FW_ROT_KEYs, PROTECTED_FW_DECRYPTION_KEY,
                                                                PROTECTED_FW_POLICY */
  __IOM uint32_t FACTORY_HASH[4];               /*!< 0x00000060 16-byte FACTORY hash of FACTORY_HASH contains: * ASSET_HASH *
                                                                DIE_ID (12 bytes) * DEVICE_ID * FULL_TRIMS * FLASH_TRIMS_ROW0
                                                                (offset +0x80 to 0x1FF) * FLASH_TRIMS_ROW2 * HUK */
  __IOM uint32_t ASSET_HASH[4];                 /*!< 0x00000070 16-byte ASSET hash of * FLASH_BOOT * IFX_POLICIES w/o
                                                                PROTECTED_FW, w/o IFX_KEY_REVOKE, OEM_KEY_REVOKE. * SFLASH row 0
                                                                (offset +0 to +0x7F) */
} EFUSE_DATA_Type;                              /*!< Size = 128 (0x80) */


/* EFUSE_DATA.BOOTROW */
#define EFUSE_DATA_BOOTROW_KEY_Pos              0UL
#define EFUSE_DATA_BOOTROW_KEY_Msk              0x3FUL
#define EFUSE_DATA_BOOTROW_PROVISIONED_Pos      6UL
#define EFUSE_DATA_BOOTROW_PROVISIONED_Msk      0xC0UL
#define EFUSE_DATA_BOOTROW_SECURE_Pos           8UL
#define EFUSE_DATA_BOOTROW_SECURE_Msk           0x300UL
#define EFUSE_DATA_BOOTROW_NORMAL_NO_SECURE_Pos 10UL
#define EFUSE_DATA_BOOTROW_NORMAL_NO_SECURE_Msk 0xC00UL
#define EFUSE_DATA_BOOTROW_RMA_Pos              12UL
#define EFUSE_DATA_BOOTROW_RMA_Msk              0x3000UL
#define EFUSE_DATA_BOOTROW_BURNED_IN_Pos        14UL
#define EFUSE_DATA_BOOTROW_BURNED_IN_Msk        0xC000UL
#define EFUSE_DATA_BOOTROW_ASSET_HASH_ENABLE_Pos 16UL
#define EFUSE_DATA_BOOTROW_ASSET_HASH_ENABLE_Msk 0x30000UL
#define EFUSE_DATA_BOOTROW_NOT_USED_1_Pos       18UL
#define EFUSE_DATA_BOOTROW_NOT_USED_1_Msk       0xFFFC0000UL
/* EFUSE_DATA.NUM_ZEROS */
#define EFUSE_DATA_NUM_ZEROS_SECURE_ZEROS_Pos   0UL
#define EFUSE_DATA_NUM_ZEROS_SECURE_ZEROS_Msk   0xFFUL
#define EFUSE_DATA_NUM_ZEROS_PROTECTED_FW_ZEROS_Pos 8UL
#define EFUSE_DATA_NUM_ZEROS_PROTECTED_FW_ZEROS_Msk 0xFF00UL
#define EFUSE_DATA_NUM_ZEROS_ASSET_ZEROS_Pos    16UL
#define EFUSE_DATA_NUM_ZEROS_ASSET_ZEROS_Msk    0xFF0000UL
#define EFUSE_DATA_NUM_ZEROS_FACTORY_ZEROS_Pos  24UL
#define EFUSE_DATA_NUM_ZEROS_FACTORY_ZEROS_Msk  0xFF000000UL
/* EFUSE_DATA.UNUSED_WORD */
#define EFUSE_DATA_UNUSED_WORD_UNUSED_WORD_Pos  0UL
#define EFUSE_DATA_UNUSED_WORD_UNUSED_WORD_Msk  0xFFFFFFFFUL
/* EFUSE_DATA.BASIC_TRIM_0 */
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_3_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_3_0_Msk 0xFUL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_7_4_Pos 4UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_7_4_Msk 0xF0UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_12_8_Pos 8UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_12_8_Msk 0x1F00UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_14_Pos 13UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_14_Msk 0x2000UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_19_16_Pos 14UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_19_16_Msk 0x3C000UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_24_20_Pos 18UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_24_20_Msk 0x7C0000UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_31_28_Pos 23UL
#define EFUSE_DATA_BASIC_TRIM_0_PWR_TRIM_REF_CTL_BITS_31_28_Msk 0x7800000UL
#define EFUSE_DATA_BASIC_TRIM_0_NOT_USED_4_Pos  27UL
#define EFUSE_DATA_BASIC_TRIM_0_NOT_USED_4_Msk  0xF8000000UL
/* EFUSE_DATA.BASIC_TRIM_1 */
#define EFUSE_DATA_BASIC_TRIM_1_CLK_TRIM_IMO_CTL_BITS_31_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_1_CLK_TRIM_IMO_CTL_BITS_31_0_Msk 0xFFFFFFFFUL
/* EFUSE_DATA.BASIC_TRIM_2 */
#define EFUSE_DATA_BASIC_TRIM_2_CLK_TRIM_IHO_CTL_BITS_31_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_2_CLK_TRIM_IHO_CTL_BITS_31_0_Msk 0xFFFFFFFFUL
/* EFUSE_DATA.BASIC_TRIM_3 */
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL2_BITS_24_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL2_BITS_24_0_Msk 0x1FFFFFFUL
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL_BITS_29_24_Pos 25UL
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL_BITS_29_24_Msk 0x7E000000UL
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL_BITS_30_Pos 31UL
#define EFUSE_DATA_BASIC_TRIM_3_CLK_TRIM_CCO_CTL_BITS_30_Msk 0x80000000UL
/* EFUSE_DATA.BASIC_TRIM_4 */
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_2_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_2_0_Msk 0x7UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_6_4_Pos 3UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_6_4_Msk 0x38UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_9_7_Pos 6UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_9_7_Msk 0x1C0UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_12_10_Pos 9UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_12_10_Msk 0xE00UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_16_14_Pos 12UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_16_14_Msk 0x7000UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_19_17_Pos 15UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_BODOVP_CTL_BITS_19_17_Msk 0x38000UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_SR_CTL3_BITS_3_0_Pos 18UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_SR_CTL3_BITS_3_0_Msk 0x3C0000UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_SR_CTL3_BITS_8_4_Pos 22UL
#define EFUSE_DATA_BASIC_TRIM_4_PWR_TRIM_SR_CTL3_BITS_8_4_Msk 0x7C00000UL
#define EFUSE_DATA_BASIC_TRIM_4_NOT_USED_5_Pos  27UL
#define EFUSE_DATA_BASIC_TRIM_4_NOT_USED_5_Msk  0xF8000000UL
/* EFUSE_DATA.BASIC_TRIM_5 */
#define EFUSE_DATA_BASIC_TRIM_5_CLK_TRIM_CCO_CTL_BITS_5_0_Pos 0UL
#define EFUSE_DATA_BASIC_TRIM_5_CLK_TRIM_CCO_CTL_BITS_5_0_Msk 0x3FUL
#define EFUSE_DATA_BASIC_TRIM_5_NOT_USED_6_Pos  6UL
#define EFUSE_DATA_BASIC_TRIM_5_NOT_USED_6_Msk  0x7FFFC0UL
#define EFUSE_DATA_BASIC_TRIM_5_NUM_ZEROS_0_Pos 23UL
#define EFUSE_DATA_BASIC_TRIM_5_NUM_ZEROS_0_Msk 0xFF800000UL
/* EFUSE_DATA.WOUNDING */
#define EFUSE_DATA_WOUNDING_CAN_WOUND_Pos       0UL
#define EFUSE_DATA_WOUNDING_CAN_WOUND_Msk       0x1UL
#define EFUSE_DATA_WOUNDING_FLASH_WOUND_Pos     1UL
#define EFUSE_DATA_WOUNDING_FLASH_WOUND_Msk     0x6UL
#define EFUSE_DATA_WOUNDING_SRAM_WOUND_Pos      3UL
#define EFUSE_DATA_WOUNDING_SRAM_WOUND_Msk      0x18UL
#define EFUSE_DATA_WOUNDING_TCPWM_Pos           5UL
#define EFUSE_DATA_WOUNDING_TCPWM_Msk           0x60UL
#define EFUSE_DATA_WOUNDING_PASS_Pos            7UL
#define EFUSE_DATA_WOUNDING_PASS_Msk            0x80UL
#define EFUSE_DATA_WOUNDING_CORDIC_Pos          8UL
#define EFUSE_DATA_WOUNDING_CORDIC_Msk          0x100UL
#define EFUSE_DATA_WOUNDING_SRAM_REPAIRED_Pos   9UL
#define EFUSE_DATA_WOUNDING_SRAM_REPAIRED_Msk   0x200UL
#define EFUSE_DATA_WOUNDING_SPEED_WOUND_Pos     10UL
#define EFUSE_DATA_WOUNDING_SPEED_WOUND_Msk     0x400UL
#define EFUSE_DATA_WOUNDING_NUM_ZEROS_1_Pos     11UL
#define EFUSE_DATA_WOUNDING_NUM_ZEROS_1_Msk     0xF800UL
#define EFUSE_DATA_WOUNDING_NOT_USED_7_Pos      16UL
#define EFUSE_DATA_WOUNDING_NOT_USED_7_Msk      0xFFFF0000UL
/* EFUSE_DATA.FLASH_TRIMS_0 */
#define EFUSE_DATA_FLASH_TRIMS_0_VBG_TRIM_HV_Pos 0UL
#define EFUSE_DATA_FLASH_TRIMS_0_VBG_TRIM_HV_Msk 0x3FUL
#define EFUSE_DATA_FLASH_TRIMS_0_VBG_TC_TRIM_HV_Pos 6UL
#define EFUSE_DATA_FLASH_TRIMS_0_VBG_TC_TRIM_HV_Msk 0x3C0UL
#define EFUSE_DATA_FLASH_TRIMS_0_ICREF_TRIM_HV_Pos 10UL
#define EFUSE_DATA_FLASH_TRIMS_0_ICREF_TRIM_HV_Msk 0xFC00UL
#define EFUSE_DATA_FLASH_TRIMS_0_ICREF_TC_TRIM_HV_Pos 16UL
#define EFUSE_DATA_FLASH_TRIMS_0_ICREF_TC_TRIM_HV_Msk 0xF0000UL
#define EFUSE_DATA_FLASH_TRIMS_0_IPREF_TRIM_HV_Pos 20UL
#define EFUSE_DATA_FLASH_TRIMS_0_IPREF_TRIM_HV_Msk 0x1F00000UL
#define EFUSE_DATA_FLASH_TRIMS_0_IPREF_TC_HV_Pos 25UL
#define EFUSE_DATA_FLASH_TRIMS_0_IPREF_TC_HV_Msk 0x1E000000UL
#define EFUSE_DATA_FLASH_TRIMS_0_NOT_USED_8_Pos 29UL
#define EFUSE_DATA_FLASH_TRIMS_0_NOT_USED_8_Msk 0xE0000000UL
/* EFUSE_DATA.FLASH_TRIMS_1 */
#define EFUSE_DATA_FLASH_TRIMS_1_IDAC_ULP_HV_Pos 0UL
#define EFUSE_DATA_FLASH_TRIMS_1_IDAC_ULP_HV_Msk 0xFFUL
#define EFUSE_DATA_FLASH_TRIMS_1_IDAC_LP_HV_Pos 8UL
#define EFUSE_DATA_FLASH_TRIMS_1_IDAC_LP_HV_Msk 0xFF00UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_TRIM_HV_Pos 16UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_TRIM_HV_Msk 0xF0000UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_RANGE_TRIM_HV_Pos 20UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_RANGE_TRIM_HV_Msk 0x100000UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_TEMPCO_HV_Pos 21UL
#define EFUSE_DATA_FLASH_TRIMS_1_OSC_TEMPCO_HV_Msk 0x200000UL
#define EFUSE_DATA_FLASH_TRIMS_1_VLIM_TRIM_ULP_HV_Pos 22UL
#define EFUSE_DATA_FLASH_TRIMS_1_VLIM_TRIM_ULP_HV_Msk 0xC00000UL
#define EFUSE_DATA_FLASH_TRIMS_1_ITIM_ULP_HV_Pos 24UL
#define EFUSE_DATA_FLASH_TRIMS_1_ITIM_ULP_HV_Msk 0x3F000000UL
#define EFUSE_DATA_FLASH_TRIMS_1_NOT_USED_9_Pos 30UL
#define EFUSE_DATA_FLASH_TRIMS_1_NOT_USED_9_Msk 0xC0000000UL
/* EFUSE_DATA.FLASH_TRIMS_2 */
#define EFUSE_DATA_FLASH_TRIMS_2_VLIM_TRIM_LP_HV_Pos 0UL
#define EFUSE_DATA_FLASH_TRIMS_2_VLIM_TRIM_LP_HV_Msk 0x3UL
#define EFUSE_DATA_FLASH_TRIMS_2_SDAC_LP_HV_Pos 2UL
#define EFUSE_DATA_FLASH_TRIMS_2_SDAC_LP_HV_Msk 0xCUL
#define EFUSE_DATA_FLASH_TRIMS_2_ITIM_LP_HV_Pos 4UL
#define EFUSE_DATA_FLASH_TRIMS_2_ITIM_LP_HV_Msk 0x3F0UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T1_ULP_HV_Pos 10UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T1_ULP_HV_Msk 0xC00UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T4_ULP_HV_Pos 12UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T4_ULP_HV_Msk 0x7000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T5_ULP_HV_Pos 15UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T5_ULP_HV_Msk 0x38000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T6_ULP_HV_Pos 18UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T6_ULP_HV_Msk 0xC0000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T1_LP_HV_Pos 20UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T1_LP_HV_Msk 0x300000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T4_LP_HV_Pos 22UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T4_LP_HV_Msk 0x1C00000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T5_LP_HV_Pos 25UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T5_LP_HV_Msk 0xE000000UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T6_LP_HV_Pos 28UL
#define EFUSE_DATA_FLASH_TRIMS_2_SA_CTL_TRIM_T6_LP_HV_Msk 0x30000000UL
#define EFUSE_DATA_FLASH_TRIMS_2_NOT_USED_10_Pos 30UL
#define EFUSE_DATA_FLASH_TRIMS_2_NOT_USED_10_Msk 0xC0000000UL
/* EFUSE_DATA.FLASH_TRIMS_3 */
#define EFUSE_DATA_FLASH_TRIMS_3_RED_CTL01_ROW_PAIR_Pos 0UL
#define EFUSE_DATA_FLASH_TRIMS_3_RED_CTL01_ROW_PAIR_Msk 0xFFUL
#define EFUSE_DATA_FLASH_TRIMS_3_RED_EN_AXA_Pos 8UL
#define EFUSE_DATA_FLASH_TRIMS_3_RED_EN_AXA_Msk 0x300UL
#define EFUSE_DATA_FLASH_TRIMS_3_NUM_ZEROS_2_Pos 10UL
#define EFUSE_DATA_FLASH_TRIMS_3_NUM_ZEROS_2_Msk 0x1FC00UL
#define EFUSE_DATA_FLASH_TRIMS_3_NOT_USED_11_Pos 17UL
#define EFUSE_DATA_FLASH_TRIMS_3_NOT_USED_11_Msk 0xFFFE0000UL
/* EFUSE_DATA.SECURE_HASH */
#define EFUSE_DATA_SECURE_HASH_DATA32_Pos       0UL
#define EFUSE_DATA_SECURE_HASH_DATA32_Msk       0xFFFFFFFFUL
/* EFUSE_DATA.PROTECTED_FW_HASH */
#define EFUSE_DATA_PROTECTED_FW_HASH_DATA32_Pos 0UL
#define EFUSE_DATA_PROTECTED_FW_HASH_DATA32_Msk 0xFFFFFFFFUL
/* EFUSE_DATA.FACTORY_HASH */
#define EFUSE_DATA_FACTORY_HASH_DATA32_Pos      0UL
#define EFUSE_DATA_FACTORY_HASH_DATA32_Msk      0xFFFFFFFFUL
/* EFUSE_DATA.ASSET_HASH */
#define EFUSE_DATA_ASSET_HASH_DATA32_Pos        0UL
#define EFUSE_DATA_ASSET_HASH_DATA32_Msk        0xFFFFFFFFUL


#endif /* _CYIP_EFUSE_DATA_V3_PSC3_H_ */


/* [] END OF FILE */
