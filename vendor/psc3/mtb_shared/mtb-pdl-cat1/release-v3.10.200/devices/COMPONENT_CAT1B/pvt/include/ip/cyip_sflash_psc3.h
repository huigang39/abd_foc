/***************************************************************************//**
* \file cyip_sflash_psc3.h
*
* \brief
* SFLASH IP definitions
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

#ifndef _CYIP_SFLASH_PSC3_H_
#define _CYIP_SFLASH_PSC3_H_

#include "cyip_headers.h"

/*******************************************************************************
*                                    SFLASH
*******************************************************************************/

#define SFLASH_SECTION_SIZE                     0x00008000UL

/**
  * \brief FLASH Supervisory Region (SFLASH)
  */
typedef struct {
   __IM uint8_t  RESERVED;
  __IOM uint8_t  SI_REVISION_ID;                /*!< 0x00000001 Indicates Silicon Revision ID of the device */
  __IOM uint16_t SILICON_ID;                    /*!< 0x00000002 Indicates Silicon ID of the device */
  __IOM uint16_t FAMILY_ID;                     /*!< 0x00000004 Indicates Family ID of the device */
   __IM uint16_t RESERVED1[5];
  __IOM uint8_t  S1_TESTPGM_REV;                /*!< 0x00000010 S1_testpgm_rev */
  __IOM uint8_t  S2_TESTPGM_REV;                /*!< 0x00000011 S2_testpgm_rev */
  __IOM uint8_t  S3_TESTPGM_REV;                /*!< 0x00000012 S3_testpgm_rev */
  __IOM uint8_t  CRI_TESTPGM_REV;               /*!< 0x00000013 CRI_testpgm_rev */
  __IOM uint8_t  CRI_AB_REV;                    /*!< 0x00000014 CRI AB Revision */
  __IOM uint8_t  CHI_TESTPGM_REV;               /*!< 0x00000015 CHI_testpgm_rev */
   __IM uint16_t RESERVED2;
  __IOM uint32_t SFLASH_SVN;                    /*!< 0x00000018 SFLASH Subversion */
   __IM uint32_t RESERVED3[25];
  __IOM uint32_t SW_RED_ADDR_S0;                /*!< 0x00000080 SW_RED_ADDR_S0 */
  __IOM uint32_t SW_RED_ADDR_S1;                /*!< 0x00000084 SW_RED_ADDR_S1 */
  __IOM uint32_t SW_RED_ADDR_S2;                /*!< 0x00000088 SW_RED_ADDR_S2 */
  __IOM uint32_t SW_RED_ADDR_S3;                /*!< 0x0000008C SW_RED_ADDR_S3 */
   __IM uint32_t RESERVED4[6];
  __IOM uint32_t SW_RED_EN_S_7_0;               /*!< 0x000000A8 SW_RED_EN_S_7_0 */
   __IM uint32_t RESERVED5;
  __IOM uint32_t SW_VCT_TRIM_HV;                /*!< 0x000000B0 SW_VCT_TRIM_HV */
  __IOM uint32_t SW_CDAC_HV;                    /*!< 0x000000B4 SW_CDAC_HV */
  __IOM uint32_t SW_VBG_TRIM_HV;                /*!< 0x000000B8 SW_VBG_TRIM_HV */
  __IOM uint32_t SW_VBG_TC_TRIM_HV;             /*!< 0x000000BC SW_VBG_TC_TRIM_HV */
  __IOM uint32_t SW_IPREF_TRIMA_HV;             /*!< 0x000000C0 SW_IPREF_TRIMA_HV */
   __IM uint32_t RESERVED6;
  __IOM uint32_t SW_ICREF_TRIM_HV;              /*!< 0x000000C8 SW_ICREF_TRIM_HV */
  __IOM uint32_t SW_ICREF_TC_TRIM_HV;           /*!< 0x000000CC SW_ICREF_TC_TRIM_HV */
  __IOM uint32_t SW_IPREF_TRIM_HV;              /*!< 0x000000D0 SW_IPREF_TRIM_HV */
  __IOM uint32_t SW_IPREF_TC_HV;                /*!< 0x000000D4 SW_IPREF_TC_HV */
   __IM uint32_t RESERVED7;
  __IOM uint32_t SW_IDAC_ULP_HV;                /*!< 0x000000DC SW_IDAC_ULP_HV */
   __IM uint32_t RESERVED8;
  __IOM uint32_t SW_VREF_SEL_ULP_HV;            /*!< 0x000000E4 SW_VREF_SEL_ULP_HV */
  __IOM uint32_t SW_IDAC_LP_HV;                 /*!< 0x000000E8 SW_IDAC_LP_HV */
   __IM uint32_t RESERVED9;
  __IOM uint32_t SW_VREF_SEL_LP_HV;             /*!< 0x000000F0 SW_VREF_SEL_LP_HV */
  __IOM uint32_t SW_OSC_TRIM_HV;                /*!< 0x000000F4 SW_OSC_TRIM_HV */
  __IOM uint32_t SW_OSC_RANGE_TRIM_HV;          /*!< 0x000000F8 SW_OSC_RANGE_TRIM_HV */
  __IOM uint32_t SW_VPROT_ACT_HV;               /*!< 0x000000FC SW_VPROT_ACT_HV */
  __IOM uint32_t SW_OSC_TEMPCO_HV;              /*!< 0x00000100 SW_OSC_TEMPCO_HV */
  __IOM uint32_t SW_LAT_DIS3_HV;                /*!< 0x00000104 SW_LAT_DIS3_HV */
  __IOM uint32_t SW_PM_EN_HV;                   /*!< 0x00000108 SW_PM_EN_HV */
  __IOM uint32_t SW_REG_ACT_HV;                 /*!< 0x0000010C SW_REG_ACT_HV */
  __IOM uint32_t SW_FDIV_TRIM_HV;               /*!< 0x00000110 SW_FDIV_TRIM_HV */
  __IOM uint32_t SW_VDDHI_HV;                   /*!< 0x00000114 SW_VDDHI_HV */
  __IOM uint32_t SW_TURBO_PULSEW_HV;            /*!< 0x00000118 SW_TURBO_PULSEW_HV */
  __IOM uint32_t SW_IOSC_TRIM_HV;               /*!< 0x0000011C SW_IOSC_TRIM_HV */
  __IOM uint32_t SW_CL_ISO_DIS_HV;              /*!< 0x00000120 SW_CL_ISO_DIS_HV */
  __IOM uint32_t SW_R_GRANT_EN_HV;              /*!< 0x00000124 SW_R_GRANT_EN_HV */
  __IOM uint32_t SW_LP_ULP_SW_HV;               /*!< 0x00000128 SW_LP_ULP_SW_HV */
  __IOM uint32_t SW_VLIM_TRIM_ULP_HV;           /*!< 0x0000012C SW_VLIM_TRIM_ULP_HV */
   __IM uint32_t RESERVED10;
  __IOM uint32_t SW_SDAC_ULP_HV;                /*!< 0x00000134 SW_SDAC_ULP_HV */
  __IOM uint32_t SW_ITIM_ULP_HV;                /*!< 0x00000138 SW_ITIM_ULP_HV */
  __IOM uint32_t SW_FM_READY_DEL_ULP_HV;        /*!< 0x0000013C SW_FM_READY_DEL_ULP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T8_ULP_HV;      /*!< 0x00000140 SW_SA_CTL_TRIM_T8_ULP_HV */
  __IOM uint32_t SW_READY_RESTART_N_HV;         /*!< 0x00000144 SW_READY_RESTART_N_HV */
  __IOM uint32_t SW_VBST_S_DIS_HV;              /*!< 0x00000148 SW_VBST_S_DIS_HV */
  __IOM uint32_t SW_AUTO_PULSE_HV;              /*!< 0x0000014C SW_AUTO_PULSE_HV */
  __IOM uint32_t SW_UGB_EN_HV;                  /*!< 0x00000150 SW_UGB_EN_HV */
  __IOM uint32_t SW_VLIM_TRIM_LP_HV;            /*!< 0x00000154 SW_VLIM_TRIM_LP_HV */
   __IM uint32_t RESERVED11;
  __IOM uint32_t SW_SDAC_LP_HV;                 /*!< 0x0000015C SW_SDAC_LP_HV */
  __IOM uint32_t SW_ITIM_LP_HV;                 /*!< 0x00000160 SW_ITIM_LP_HV */
  __IOM uint32_t SW_FM_READY_DEL_LP_HV;         /*!< 0x00000164 SW_FM_READY_DEL_LP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T8_LP_HV;       /*!< 0x00000168 SW_SA_CTL_TRIM_T8_LP_HV */
   __IM uint32_t RESERVED12;
  __IOM uint32_t SW_AMUX_SEL_HV;                /*!< 0x00000170 SW_AMUX_SEL_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T1_ULP_HV;      /*!< 0x00000174 SW_SA_CTL_TRIM_T1_ULP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T4_ULP_HV;      /*!< 0x00000178 SW_SA_CTL_TRIM_T4_ULP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T5_ULP_HV;      /*!< 0x0000017C SW_SA_CTL_TRIM_T5_ULP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T6_ULP_HV;      /*!< 0x00000180 SW_SA_CTL_TRIM_T6_ULP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T1_LP_HV;       /*!< 0x00000184 SW_SA_CTL_TRIM_T1_LP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T4_LP_HV;       /*!< 0x00000188 SW_SA_CTL_TRIM_T4_LP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T5_LP_HV;       /*!< 0x0000018C SW_SA_CTL_TRIM_T5_LP_HV */
  __IOM uint32_t SW_SA_CTL_TRIM_T6_LP_HV;       /*!< 0x00000190 SW_SA_CTL_TRIM_T6_LP_HV */
  __IOM uint32_t SW_ERSX8_CLK_SEL_HV;           /*!< 0x00000194 SW_ERSX8_CLK_SEL_HV */
  __IOM uint32_t SW_FM_ACTIVE_HV;               /*!< 0x00000198 SW_FM_ACTIVE_HV */
  __IOM uint32_t SW_TURBO_EXT_HV;               /*!< 0x0000019C SW_TURBO_EXT_HV */
  __IOM uint32_t SW_NPDAC_HWCTL_DIS_HV;         /*!< 0x000001A0 SW_NPDAC_HWCTL_DIS_HV */
  __IOM uint32_t SW_FM_READY_DIS_HV;            /*!< 0x000001A4 SW_FM_READY_DIS_HV */
  __IOM uint32_t SW_ERSX8_EN_ALL_HV;            /*!< 0x000001A8 SW_ERSX8_EN_ALL_HV */
  __IOM uint32_t SW_READY_DEL_HV;               /*!< 0x000001AC SW_READY_DEL_HV */
   __IM uint32_t RESERVED13;
  __IOM uint32_t SW_PTRIM_ULP_HV;               /*!< 0x000001B4 SW_PTRIM_ULP_HV */
   __IM uint32_t RESERVED14;
  __IOM uint32_t SW_PTRIM_LP_HV;                /*!< 0x000001BC SW_PTRIM_LP_HV */
   __IM uint32_t RESERVED15[8];
  __IOM uint32_t VIRGIN_KEY_VAL_LO0;            /*!< 0x000001E0 VIRGIN_KEY_VAL_LO0 */
  __IOM uint32_t VIRGIN_KEY_VAL_LO1;            /*!< 0x000001E4 VIRGIN_KEY_VAL_LO1 */
  __IOM uint32_t VIRGIN_KEY_VAL_LO2;            /*!< 0x000001E8 VIRGIN_KEY_VAL_LO2 */
  __IOM uint32_t VIRGIN_KEY_VAL_LO3;            /*!< 0x000001EC VIRGIN_KEY_VAL_LO3 */
  __IOM uint32_t VIRGIN_KEY_VAL_HI0;            /*!< 0x000001F0 VIRGIN_KEY_VAL_HI0 */
  __IOM uint32_t VIRGIN_KEY_VAL_HI1;            /*!< 0x000001F4 VIRGIN_KEY_VAL_HI1 */
  __IOM uint32_t VIRGIN_KEY_VAL_HI2;            /*!< 0x000001F8 VIRGIN_KEY_VAL_HI2 */
  __IOM uint32_t VIRGIN_KEY_VAL_HI3;            /*!< 0x000001FC VIRGIN_KEY_VAL_HI3 */
  __IOM uint8_t  GENERAL_TRIM_TABLE[512];       /*!< 0x00000200 Loads IP trim registers with stored values if hash is good */
  __IOM uint8_t  SW_PGPREPGMPW_LO;              /*!< 0x00000400 SW_PgPrePgmPW_Lo */
  __IOM uint8_t  SW_PGPREPGMPW_HI;              /*!< 0x00000401 SW_PgPrePgmPW_Hi */
  __IOM uint8_t  SW_PGPREPGM_NDAC;              /*!< 0x00000402 SW_PgPrePgm_NDAC */
  __IOM uint8_t  SW_PGPREPGM_PDAC;              /*!< 0x00000403 SW_PgPrePgm_PDAC */
  __IOM uint8_t  SW_PGPREPGM_CDAC;              /*!< 0x00000404 SW_PgPrePgm_CDAC */
  __IOM uint8_t  SW_PGPREPGM_MDAC;              /*!< 0x00000405 SW_PgPrePgm_MDAC */
   __IM uint16_t RESERVED16;
  __IOM uint8_t  SW_SUBSECTPREPGMPW_LO;         /*!< 0x00000408 SW_SubSectPrePgmPW_Lo */
  __IOM uint8_t  SW_SUBSECTPREPGMPW_HI;         /*!< 0x00000409 SW_SubSectPrePgmPW_Hi */
  __IOM uint8_t  SW_SUBSECTPREPGM_NDAC;         /*!< 0x0000040A SW_SubSectPrePgm_NDAC */
  __IOM uint8_t  SW_SUBSECTPREPGM_PDAC;         /*!< 0x0000040B SW_SubSectPrePgm_PDAC */
  __IOM uint8_t  SW_SUBSECTPREPGM_CDAC;         /*!< 0x0000040C SW_SubSectPrePgm_CDAC */
  __IOM uint8_t  SW_SUBSECTPREPGM_MDAC;         /*!< 0x0000040D SW_SubSectPrePgm_MDAC */
   __IM uint16_t RESERVED17;
  __IOM uint8_t  SW_SECTPREPGMPW_LO;            /*!< 0x00000410 SW_SectPrePgmPW_Lo */
  __IOM uint8_t  SW_SECTPREPGMPW_HI;            /*!< 0x00000411 SW_SectPrePgmPW_Hi */
  __IOM uint8_t  SW_SECTPREPGM_NDAC;            /*!< 0x00000412 SW_SectPrePgm_NDAC */
  __IOM uint8_t  SW_SECTPREPGM_PDAC;            /*!< 0x00000413 SW_SectPrePgm_PDAC */
  __IOM uint8_t  SW_SECTPREPGM_CDAC;            /*!< 0x00000414 SW_SectPrePgm_CDAC */
  __IOM uint8_t  SW_SECTPREPGM_MDAC;            /*!< 0x00000415 SW_SectPrePgm_MDAC */
   __IM uint16_t RESERVED18;
  __IOM uint8_t  SW_BULKPREPGMPW_LO;            /*!< 0x00000418 SW_BulkPrePgmPW_Lo */
  __IOM uint8_t  SW_BULKPREPGMPW_HI;            /*!< 0x00000419 SW_BulkPrePgmPW_Hi */
  __IOM uint8_t  SW_BULKPREPGM_NDAC;            /*!< 0x0000041A SW_BulkPrePgm_NDAC */
  __IOM uint8_t  SW_BULKPREPGM_PDAC;            /*!< 0x0000041B SW_BulkPrePgm_PDAC */
  __IOM uint8_t  SW_BULKPREPGM_CDAC;            /*!< 0x0000041C SW_BulkPrePgm_CDAC */
  __IOM uint8_t  SW_BULKPREPGM_MDAC;            /*!< 0x0000041D SW_BulkPrePgm_MDAC */
   __IM uint16_t RESERVED19;
  __IOM uint8_t  SW_PGPGMPW_LO;                 /*!< 0x00000420 SW_PgPgmPW_Lo */
  __IOM uint8_t  SW_PGPGMPW_HI;                 /*!< 0x00000421 SW_PgPgmPW_Hi */
  __IOM uint8_t  SW_PGPGM_NDAC;                 /*!< 0x00000422 SW_PgPgm_NDAC */
  __IOM uint8_t  SW_PGPGM_PDAC;                 /*!< 0x00000423 SW_PgPgm_PDAC */
  __IOM uint8_t  SW_PGPGM_CDAC;                 /*!< 0x00000424 SW_PgPgm_CDAC */
  __IOM uint8_t  SW_PGPGM_MDAC;                 /*!< 0x00000425 SW_PgPgm_MDAC */
   __IM uint16_t RESERVED20;
  __IOM uint8_t  SW_SECTPGMPW_LO;               /*!< 0x00000428 SW_SectPgmPW_Lo */
  __IOM uint8_t  SW_SECTPGMPW_HI;               /*!< 0x00000429 SW_SectPgmPW_Hi */
  __IOM uint8_t  SW_SECTPGM_NDAC;               /*!< 0x0000042A SW_SectPgm_NDAC */
  __IOM uint8_t  SW_SECTPGM_PDAC;               /*!< 0x0000042B SW_SectPgm_PDAC */
  __IOM uint8_t  SW_SECTPGM_CDAC;               /*!< 0x0000042C SW_SectPgm_CDAC */
  __IOM uint8_t  SW_SECTPGM_MDAC;               /*!< 0x0000042D SW_SectPgm_MDAC */
   __IM uint16_t RESERVED21;
  __IOM uint8_t  SW_BULKPGMPW_LO;               /*!< 0x00000430 SW_BulkPgmPW_Lo */
  __IOM uint8_t  SW_BULKPGMPW_HI;               /*!< 0x00000431 SW_BulkPgmPW_Hi */
  __IOM uint8_t  SW_BULKPGM_NDAC;               /*!< 0x00000432 SW_BulkPgm_NDAC */
  __IOM uint8_t  SW_BULKPGM_PDAC;               /*!< 0x00000433 SW_BulkPgm_PDAC */
  __IOM uint8_t  SW_BULKPGM_CDAC;               /*!< 0x00000434 SW_BulkPgm_CDAC */
  __IOM uint8_t  SW_BULKPGM_MDAC;               /*!< 0x00000435 SW_BulkPgm_MDAC */
   __IM uint16_t RESERVED22;
  __IOM uint8_t  SW_PGERSPW_LO;                 /*!< 0x00000438 SW_PgErsPW_Lo */
  __IOM uint8_t  SW_PGERSPW_HI;                 /*!< 0x00000439 SW_PgErsPW_Hi */
  __IOM uint8_t  SW_PGERS_NDAC;                 /*!< 0x0000043A SW_PgErs_NDAC */
  __IOM uint8_t  SW_PGERS_PDAC;                 /*!< 0x0000043B SW_PgErs_PDAC */
  __IOM uint8_t  SW_PGERS_CDAC;                 /*!< 0x0000043C SW_PgErs_CDAC */
   __IM uint8_t  RESERVED23[3];
  __IOM uint8_t  SW_SUBSECTERSPW_LO;            /*!< 0x00000440 SW_SubSectErsPW_Lo */
  __IOM uint8_t  SW_SUBSECTERSPW_HI;            /*!< 0x00000441 SW_SubSectErsPW_Hi */
  __IOM uint8_t  SW_SUBSECTERS_NDAC;            /*!< 0x00000442 SW_SubSectErs_NDAC */
  __IOM uint8_t  SW_SUBSECTERS_PDAC;            /*!< 0x00000443 SW_SubSectErs_PDAC */
  __IOM uint8_t  SW_SUBSECTERS_CDAC;            /*!< 0x00000444 SW_SubSectErs_CDAC */
   __IM uint8_t  RESERVED24[3];
  __IOM uint8_t  SW_SECTERSPW_LO;               /*!< 0x00000448 SW_SectErsPW_Lo */
  __IOM uint8_t  SW_SECTERSPW_HI;               /*!< 0x00000449 SW_SectErsPW_Hi */
  __IOM uint8_t  SW_SECTERS_NDAC;               /*!< 0x0000044A SW_SectErs_NDAC */
  __IOM uint8_t  SW_SECTERS_PDAC;               /*!< 0x0000044B SW_SectErs_PDAC */
  __IOM uint8_t  SW_SECTERS_CDAC;               /*!< 0x0000044C SW_SectErs_CDAC */
   __IM uint8_t  RESERVED25[3];
  __IOM uint8_t  SW_BULKERSPW_LO;               /*!< 0x00000450 SW_BulkErsPW_Lo */
  __IOM uint8_t  SW_BULKERSPW_HI;               /*!< 0x00000451 SW_BulkErsPW_Hi */
  __IOM uint8_t  SW_BULKERS_NDAC;               /*!< 0x00000452 SW_BulkErs_NDAC */
  __IOM uint8_t  SW_BULKERS_PDAC;               /*!< 0x00000453 SW_BulkErs_PDAC */
  __IOM uint8_t  SW_BULKERS_CDAC;               /*!< 0x00000454 SW_BulkErs_CDAC */
   __IM uint8_t  RESERVED26[3];
  __IOM uint8_t  SW_SEQ1PW_LO;                  /*!< 0x00000458 SW_Seq1PW_Lo */
  __IOM uint8_t  SW_SEQ1PW_HI;                  /*!< 0x00000459 SW_Seq1PW_Hi */
  __IOM uint8_t  SW_SEQ2PREPW_LO;               /*!< 0x0000045A SW_Seq2PrePW_Lo */
  __IOM uint8_t  SW_SEQ2PREPW_HI;               /*!< 0x0000045B SW_Seq2PrePW_Hi */
  __IOM uint8_t  SW_SEQ2POSTPW_LO;              /*!< 0x0000045C SW_Seq2PostPW_Lo */
  __IOM uint8_t  SW_SEQ2POSTPW_HI;              /*!< 0x0000045D SW_Seq2PostPW_Hi */
  __IOM uint8_t  SW_SEQ3PW_LO;                  /*!< 0x0000045E SW_Seq3PW_Lo */
  __IOM uint8_t  SW_SEQ3PW_HI;                  /*!< 0x0000045F SW_Seq3PW_Hi */
  __IOM uint8_t  SW_NPDAC_STEP_TIME;            /*!< 0x00000460 SW_NPDAC_STEP_TIME */
  __IOM uint8_t  SW_NPDAC_ZERO_TIME;            /*!< 0x00000461 SW_NPDAC_ZERO_TIME */
   __IM uint16_t RESERVED27;
  __IOM uint8_t  SW_NDAC_MIN;                   /*!< 0x00000464 SW_NDAC_MIN */
  __IOM uint8_t  SW_PDAC_MIN;                   /*!< 0x00000465 SW_PDAC_MIN */
  __IOM uint8_t  SW_SCALE_SEQ01;                /*!< 0x00000466 SW_SCALE_SEQ01 */
  __IOM uint8_t  SW_SCALE_SEQ12;                /*!< 0x00000467 SW_SCALE_SEQ12 */
  __IOM uint8_t  SW_SCALE_SEQ23;                /*!< 0x00000468 SW_SCALE_SEQ23 */
  __IOM uint8_t  SW_SCALE_SEQ30;                /*!< 0x00000469 SW_SCALE_SEQ30 */
  __IOM uint8_t  SW_SCALE_PE_ON;                /*!< 0x0000046A SW_SCALE_PE_ON */
  __IOM uint8_t  SW_SCALE_PE_OFF;               /*!< 0x0000046B SW_SCALE_PE_OFF */
  __IOM uint8_t  SW_TIMER_CLOCK_FRQ;            /*!< 0x0000046C SW_TIMER_CLOCK_FRQ */
  __IOM uint8_t  SW_RGRANT_DELAY_PEON;          /*!< 0x0000046D SW_RGRANT_DELAY_PEON */
  __IOM uint8_t  SW_RGRANT_DELAY_PEOFF;         /*!< 0x0000046E SW_RGRANT_DELAY_PEOFF */
  __IOM uint8_t  SW_RGRANT_DELAY_SEQ01;         /*!< 0x0000046F SW_RGRANT_DELAY_SEQ01 */
  __IOM uint8_t  SW_RGRANT_DELAY_SEQ12;         /*!< 0x00000470 SW_RGRANT_DELAY_SEQ12 */
  __IOM uint8_t  SW_RGRANT_DELAY_SEQ23;         /*!< 0x00000471 SW_RGRANT_DELAY_SEQ23 */
  __IOM uint8_t  SW_RGRANT_DELAY_SEQ30;         /*!< 0x00000472 SW_RGRANT_DELAY_SEQ30 */
  __IOM uint8_t  SW_RGRANT_DELAY_CLK;           /*!< 0x00000473 SW_RGRANT_DELAY_CLK */
  __IOM uint8_t  SW_PREPROG_CSL;                /*!< 0x00000474 SW_PREPROG_CSL */
   __IM uint8_t  RESERVED28[3];
  __IOM uint8_t  SW_NEGMM_NDAC;                 /*!< 0x00000478 SW_NegMM_NDAC */
  __IOM uint8_t  SW_NEGMM_PDAC;                 /*!< 0x00000479 SW_NegMM_PDAC */
  __IOM uint8_t  SW_NEGMM_CDAC;                 /*!< 0x0000047A SW_NegMM_CDAC */
  __IOM uint8_t  SW_POSMM_NDAC;                 /*!< 0x0000047B SW_PosMM_NDAC */
  __IOM uint8_t  SW_POSMM_PDAC;                 /*!< 0x0000047C SW_PosMM_PDAC */
  __IOM uint8_t  SW_POSMM_CDAC;                 /*!< 0x0000047D SW_PosMM_CDAC */
  __IOM uint8_t  SW_TTMDDELAY_LO;               /*!< 0x0000047E SW_TtmdDelay_Lo */
  __IOM uint8_t  SW_TTMDDELAY_HI;               /*!< 0x0000047F SW_TtmdDelay_Hi */
  __IOM uint8_t  SW_PUMP_OFF_DELAY_HV;          /*!< 0x00000480 SW_PUMP_OFF_DELAY_HV */
  __IOM uint8_t  SW_MDAC_OFF_DELAY_HV;          /*!< 0x00000481 SW_MDAC_OFF_DELAY_HV */
   __IM uint16_t RESERVED29;
  __IOM uint8_t  SW_SCALE_ERS_SEQ01;            /*!< 0x00000484 SW_SCALE_ERS_SEQ01 */
  __IOM uint8_t  SW_SCALE_ERS_SEQ12;            /*!< 0x00000485 SW_SCALE_ERS_SEQ12 */
  __IOM uint8_t  SW_SCALE_ERS_SEQ23;            /*!< 0x00000486 SW_SCALE_ERS_SEQ23 */
  __IOM uint8_t  SW_SCALE_ERS_PEON;             /*!< 0x00000487 SW_SCALE_ERS_PEON */
  __IOM uint8_t  SW_SCALE_ERS_PEOFF;            /*!< 0x00000488 SW_SCALE_ERS_PEOFF */
  __IOM uint8_t  SW_RGRANT_DELAY_ERS_PEON;      /*!< 0x00000489 SW_RGRANT_DELAY_ERS_PEON */
  __IOM uint8_t  SW_RGRANT_DELAY_ERS_PEOFF;     /*!< 0x0000048A SW_RGRANT_DELAY_ERS_PEOFF */
   __IM uint8_t  RESERVED30;
  __IOM uint8_t  SW_RGRANT_DELAY_ERS_SEQ01;     /*!< 0x0000048C SW_RGRANT_DELAY_ERS_SEQ01 */
  __IOM uint8_t  SW_RGRANT_DELAY_ERS_SEQ12;     /*!< 0x0000048D SW_SCALE_ERS_SEQ23 */
  __IOM uint8_t  SW_RGRANT_DELAY_ERS_SEQ23;     /*!< 0x0000048E SW_RGRANT_DELAY_ERS_SEQ23 */
   __IM uint8_t  RESERVED31;
  __IOM uint8_t  SW_PL_SOFT_SET_EN;             /*!< 0x00000490 SW_PL_SOFT_SET_EN */
   __IM uint8_t  RESERVED32[367];
  __IOM uint8_t  DIE_LOT[3];                    /*!< 0x00000600 Lot Number (3 bytes) */
  __IOM uint8_t  DIE_WAFER;                     /*!< 0x00000603 Wafer Number */
  __IOM uint8_t  DIE_X;                         /*!< 0x00000604 X Position on Wafer, CRI Pass/Fail Bin */
  __IOM uint8_t  DIE_Y;                         /*!< 0x00000605 Y Position on Wafer, CHI Pass/Fail Bin */
  __IOM uint8_t  DIE_SORT;                      /*!< 0x00000606 Sort1/2/3 Pass/Fail Bin */
  __IOM uint8_t  DIE_MINOR;                     /*!< 0x00000607 Minor Revision Number */
  __IOM uint8_t  DIE_DAY;                       /*!< 0x00000608 Day number */
  __IOM uint8_t  DIE_MONTH;                     /*!< 0x00000609 Month number */
  __IOM uint8_t  DIE_YEAR;                      /*!< 0x0000060A Year number */
   __IM uint8_t  RESERVED33;
  __IOM uint32_t CSP_PANEL_ID;                  /*!< 0x0000060C CSP Panel Id to record panel ID of CSP die */
  __IOM uint32_t SAR_CALOFFST_0_N40C;           /*!< 0x00000610 SAR calibration offset at -40C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_1_N40C;           /*!< 0x00000614 SAR calibration offset at -40C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_2_N40C;           /*!< 0x00000618 SAR calibration offset at -40C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_3_N40C;           /*!< 0x0000061C SAR calibration offset at -40C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_0_125C;           /*!< 0x00000620 SAR calibration offset at 125C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_1_125C;           /*!< 0x00000624 SAR calibration offset at 125C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_2_125C;           /*!< 0x00000628 SAR calibration offset at 125C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_3_125C;           /*!< 0x0000062C SAR calibration offset at 125C. Each of these 4 registers
                                                                contains the offset cal for 4 succesive samplers, where N is the
                                                                iteration of each of the 4 registers. For example CALOFFST_0
                                                                contains the offset cal for samplers 0-3, CAOFFST_1 contains the
                                                                offset cal for samplers 4-7, etc. */
  __IOM uint32_t SAR_CALOFFST_0_25C;            /*!< 0x00000630 SAR Calibration Offset for sampler 0 at 25C measured after
                                                                packaging. Each of these 4 registers contains the offset cal for
                                                                4 succesive samplers, where N is the iteration of each of the 4
                                                                registers. For example CALOFFST_0 contains the offset cal for
                                                                samplers 0-3, CAOFFST_1 contains the offset cal for samplers
                                                                4-7, etc */
  __IOM uint32_t SAR_CALOFFST_1_25C;            /*!< 0x00000634 SAR Calibration Offset for sampler 0 at 25C measured after
                                                                packaging. Each of these 4 registers contains the offset cal for
                                                                4 succesive samplers, where N is the iteration of each of the 4
                                                                registers. For example CALOFFST_0 contains the offset cal for
                                                                samplers 0-3, CAOFFST_1 contains the offset cal for samplers
                                                                4-7, etc */
  __IOM uint32_t SAR_CALOFFST_2_25C;            /*!< 0x00000638 SAR Calibration Offset for sampler 0 at 25C measured after
                                                                packaging. Each of these 4 registers contains the offset cal for
                                                                4 succesive samplers, where N is the iteration of each of the 4
                                                                registers. For example CALOFFST_0 contains the offset cal for
                                                                samplers 0-3, CAOFFST_1 contains the offset cal for samplers
                                                                4-7, etc */
  __IOM uint32_t SAR_CALOFFST_3_25C;            /*!< 0x0000063C SAR Calibration Offset for sampler 0 at 25C measured after
                                                                packaging. Each of these 4 registers contains the offset cal for
                                                                4 succesive samplers, where N is the iteration of each of the 4
                                                                registers. For example CALOFFST_0 contains the offset cal for
                                                                samplers 0-3, CAOFFST_1 contains the offset cal for samplers
                                                                4-7, etc */
  __IOM uint32_t SAR_CALREFPT;                  /*!< 0x00000640 SAR Calibration Reference Point (Voltage) AKA VAREF_PROD */
  __IOM uint32_t SAR_TEMP_COEF_A;               /*!< 0x00000644 Factors used in temperature calculation formula Temperature = a
                                                                * ratio^3 + b * ratio^2 + c * ratio^1 + d */
  __IOM uint32_t SAR_TEMP_COEF_B;               /*!< 0x00000648 Factors used in temperature calculation formula Temperature = a
                                                                * ratio^3 + b * ratio^2 + c * ratio^1 + d */
  __IOM uint32_t SAR_TEMP_COEF_C;               /*!< 0x0000064C Factors used in temperature calculation formula Temperature = a
                                                                * ratio^3 + b * ratio^2 + c * ratio^1 + d */
  __IOM uint32_t SAR_TEMP_COEF_D;               /*!< 0x00000650 Factors used in temperature calculation formula Temperature = a
                                                                * ratio^3 + b * ratio^2 + c * ratio^1 + d */
  __IOM uint32_t SAR_CAL_LIN_TABLE[16];         /*!< 0x00000654 Table of values to be loaded in the CALLIN registers. Each
                                                                value contains 4x 7 bit calibration values. See MXS40-IP-MCPASS
                                                                for details */
  __IOM uint32_t SAR_CALGAINC;                  /*!< 0x00000694 SARADC Coarse-grained Gain Calibration Values - Load to
                                                                CALGAINC register */
  __IOM uint32_t SAR_CALGAINF;                  /*!< 0x00000698 SARADC Fine-grained Gain Calibration Values - Load to CALGAINF
                                                                register */
  __IOM uint32_t SAR_INFRA_TRIM_TABLE[16];      /*!< 0x0000069C [32-bits] n_trim_pairs [32-bits list] (mmio_addr, mmio_value) x
                                                                (n_trim_pairs) */
  __IOM uint32_t LDO_0P9V_TRIM;                 /*!< 0x000006DC LDO_0P9V_TRIM */
  __IOM uint32_t LDO_1P0V_TRIM;                 /*!< 0x000006E0 LDO_1P0V_TRIM */
  __IOM uint32_t LDO_1P1V_TRIM;                 /*!< 0x000006E4 LDO_1P1V_TRIM */
  __IOM uint32_t LDO_1P2V_TRIM;                 /*!< 0x000006E8 LDO_1P2V_TRIM */
   __IM uint32_t RESERVED34[4];
  __IOM uint32_t PWR_TRIM_WAKE_CTL;             /*!< 0x000006FC Wakeup delay values for ULP, LP, MF and OD modes (4 values)
                                                                loaded to the PWR_TRIM_WAKE_CTL register */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_ULP;        /*!< 0x00000700 CPUSS TRIM ROM CTL ULP value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_LP;         /*!< 0x00000704 CPUSS TRIM ROM CTL LP  value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_MF;         /*!< 0x00000708 CPUSS TRIM ROM CTL MF  value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_OD;         /*!< 0x0000070C CPUSS TRIM ROM CTL OD  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_ULP;        /*!< 0x00000710 CPUSS TRIM RAM CTL ULP value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_LP;         /*!< 0x00000714 CPUSS TRIM RAM CTL LP  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_MF;         /*!< 0x00000718 CPUSS TRIM RAM CTL MF  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_OD;         /*!< 0x0000071C CPUSS TRIM RAM CTL OD  value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_HALF_ULP;   /*!< 0x00000720 CPUSS TRIM ROM CTL HALF ULP value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_HALF_LP;    /*!< 0x00000724 CPUSS TRIM ROM CTL HALF LP  value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_HALF_MF;    /*!< 0x00000728 CPUSS TRIM ROM CTL HALF MF  value */
  __IOM uint32_t CPUSS_TRIM_ROM_CTL_HALF_OD;    /*!< 0x0000072C CPUSS TRIM ROM CTL HALF OD  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_HALF_ULP;   /*!< 0x00000730 CPUSS TRIM RAM CTL HALF ULP value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_HALF_LP;    /*!< 0x00000734 CPUSS TRIM RAM CTL HALF LP  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_HALF_MF;    /*!< 0x00000738 CPUSS TRIM RAM CTL HALF MF  value */
  __IOM uint32_t CPUSS_TRIM_RAM_CTL_HALF_OD;    /*!< 0x0000073C CPUSS TRIM RAM CTL HALF OD  value */
  __IOM uint32_t BASIC_TRIMS_SORT_FLAG;         /*!< 0x00000740 Signature that indicates that the sort trims are valid =
                                                                0x631A_1FAC */
  __IOM uint32_t BASIC_TRIMS_SORT[6];           /*!< 0x00000744 Copy of the BASIC_TRIM values from EFUSE. Used in SORT and
                                                                PROVISIONED life cycles before BASIC_TRIM values are written to
                                                                the efuses */
   __IM uint32_t RESERVED35[41];
  __IOM uint32_t SFLASH_ROW_COUNTER_IFX;        /*!< 0x00000800 Write counter for working copy of counter page */
  __IOM uint32_t BOOTROW_CRC;                   /*!< 0x00000804 CRC of the BOOTROW -- See Boot SAS 12.1 'Security Requirements'
                                                                item #5 */
  __IOM uint8_t  ICV_ROT_KEY_REVOCATION;        /*!< 0x00000808 IFX Root Of Trust Key Revocation to allow for using the second
                                                                key if the first key is revoked due to compromised. The pattern
                                                                of 1-byte state that indicate the key has been revoked can be
                                                                any numbers but not all zeros or all ones */
  __IOM uint8_t  MPN_ROT_KEY_REVOCATION;        /*!< 0x00000809 MPN Key Revocation for Protected FW to allow for using the
                                                                second key if the first key is revoked due to compromised. The
                                                                pattern of 1-byte state that indicate the key has been revoked
                                                                can be any numbers but not all zeros or all ones */
  __IOM uint8_t  PROT_FW_ROT_KEY_REVOCATION;    /*!< 0x0000080A Protected FW Root Of Trust Key Revocation to allow for using
                                                                the second key if the first key is revoked due to compromised.
                                                                The pattern of 1-byte state that indicate the key has been
                                                                revoked can be any numbers but not all zeros or all ones */
  __IOM uint8_t  OEM_ROT_KEY_REVOCATION;        /*!< 0x0000080B OEM Root Of Trust Key Revocation to allow for using the second
                                                                key if the first key is revoked due to compromised. The pattern
                                                                of 1-byte state that indicate the key has been revoked can be
                                                                any numbers but not all zeros or all ones */
  __IOM uint8_t  NV_COUNTER_RAMAPP;             /*!< 0x0000080C 8-bit ANTI_ROLLBACK_COUNTER for RAM Apps */
  __IOM uint8_t  NV_COUNTER_L1;                 /*!< 0x0000080D 8-bit ANTI_ROLLBACK_COUNTER is used to prevent rollback of OEM
                                                                application update. */
  __IOM uint8_t  NV_COUNTER_L2;                 /*!< 0x0000080E 8-bit ANTI_ROLLBACK_COUNTER is used to prevent rollback of OEM
                                                                application update. */
  __IOM uint8_t  NV_COUNTER_PROT_FW;            /*!< 0x0000080F 8-bit ANTI_ROLLBACK_COUNTER is used to prevent rollback of
                                                                Protected FW */
  __IOM uint8_t  RMA_ATTEMPT_COUNTER;           /*!< 0x00000810 8-bit COUNTER Limits unsuccessful RMA attempts */
   __IM uint8_t  RESERVED36[3];
  __IOM uint32_t PROV_OEM_COMPLETE;             /*!< 0x00000814 OEM assets are finalized in SFLASH, no further update is
                                                                allowed vs. further updates are allowed */
  __IOM uint8_t  FB_FLAGS[4];                   /*!< 0x00000818 For internal use only, a default value of 0 should be used at
                                                                production. Allows togging GPIO pin at the start and end of
                                                                Flash boot to perform the boot time measurements. */
  __IOM uint8_t  L1_HASH[16];                   /*!< 0x0000081C SHA-256 hash of L1 image. Updated after signature check
                                                                succeeds. */
  __IOM uint8_t  L2_HASH[16];                   /*!< 0x0000082C SHA-256 hash of L2 image. Updated after signature check
                                                                succeeds. */
  __IOM uint8_t  PROT_FW_HASH[16];              /*!< 0x0000083C SHA-256 hash of protected FW image. Updated after signature
                                                                check succeeds. */
   __IM uint32_t RESERVED37[2];
  __IOM uint32_t PROT_FW_ENABLED;               /*!< 0x00000854 When enabled, BootFW launches PROTECTED_FW and uses PROT_FW
                                                                policy to configure PROTECTED_FW. 0xC39D_5455 (SEC_TRUE) -
                                                                Protected FW is enabled. 0x151D_D9BB (SEC_FALSE) - Protected FW
                                                                is disabled. Other - Invalid value. */
  __IOM uint32_t PROT_FW_AUTH_CTL;              /*!< 0x00000858 An authentication control for PROT_FW: 0xXXXX_5A3C - Use
                                                                SHA-256 comparison against PROT_FW_HASH instead of ECDSA as a
                                                                signature authentication of PROT_FW app image. 0xXXXX_0F96 - Use
                                                                ECDSA as a signature authentication of PROT_FW app image.
                                                                0x5A3C_XXXX - BootFW to skip an authentication for the next
                                                                application. 0x0F96_XXXX - BootFW to authenticate a next
                                                                application after PROT_FW app. */
  __IOM uint8_t  PROT_FW_ROT_KEY_0_HASH[16];    /*!< 0x0000085C Truncated SHA-256 for a public key which authenticates this
                                                                application. May be revoked by PROT_FW_ROT_KEY_REVOCATION (which
                                                                belongs to IFX policy) */
  __IOM uint8_t  PROT_FW_ROT_KEY_1_HASH[16];    /*!< 0x0000086C Truncated SHA-256 for a public key which authenticates this
                                                                application. Used if first key has been revoked. */
  __IOM uint8_t  PROT_FW_ENCRYPTION_KEY[16];    /*!< 0x0000087C AES-128 encryption key for protected FW */
  __IOM uint32_t PROT_FW_ADDR;                  /*!< 0x0000088C Start address of protected FW */
  __IOM uint32_t PROT_FW_SIZE;                  /*!< 0x00000890 Size of protected FW */
  __IOM uint32_t PROT_FW_RW_ADDR;               /*!< 0x00000894 Start of protected FW RW area in flash */
  __IOM uint32_t PROT_FW_RW_SIZE;               /*!< 0x00000898 Size of protected FW RW area in flash */
  __IOM uint32_t PROT_FW_RAM_ADDR;              /*!< 0x0000089C Start of protected FW RAM */
  __IOM uint32_t PROT_FW_RAM_SIZE;              /*!< 0x000008A0 Size of protected FW RAM */
  __IOM uint32_t PROT_FW_PC_CTL_VALID;          /*!< 0x000008A4 1 = PC1 can only be entered via PC1 interrupt handler (Sets
                                                                CM33_PC_CTL.VALID[bit 1] = 1) 0 = PC1 is not 'special'.
                                                                Protected FW may be called without CM33_PC1_HANDLER interrupt
                                                                vector */
  __IOM uint32_t PROT_FW_PC1_HANDLER;           /*!< 0x000008A8 PC1_HANDLER is used to switch to PC1 when it is a 'Special' PC */
  __IOM uint32_t PROT_FW_COMPLETE;              /*!< 0x000008AC 0xC39D_5455 (SEC_TRUE), the assets are finalized in SFLASH, no
                                                                further update is allowed. 0x151D_D9BB (SEC_FALSE),
                                                                cyapp_prot_fw_policy may be called multiple times to rewrite the
                                                                PROT_FW assets in SFLASH. Other, the same as SEC_TRUE. */
  __IOM uint8_t  IFX_REVOCATION_KEY_HASH[16];   /*!< 0x000008B0 Hash of IFX revocation key */
  __IOM uint8_t  IFX_ROT_KEY_0_HASH[16];        /*!< 0x000008C0 Hash of Infineon Root of Trust Key 0 */
  __IOM uint8_t  IFX_ROT_KEY_1_HASH[16];        /*!< 0x000008D0 Hash of Infineon Root of Trust Key 1 */
   __IM uint32_t RESERVED38[72];
  __IOM uint32_t ACCESS_RESTRICT;               /*!< 0x00000A00 A debug policy, bits are the same as CPUSS.AP_CTL register */
  __IOM uint32_t ACCESS_RESTRICT_2;             /*!< 0x00000A04 Bits 1-0- 0 - No additional MMIO restrictions for SYS_AP. 1 -
                                                                SYS_AP may access only SRSS_GENERAL2 peripherals. It includes
                                                                BOOT_STATUS, BOOT_DLM_CTL, RES_SOFT_CTL, etc. 2 - SYS_AP cannot
                                                                access any peripherals. Bits 31-24 -- Flag = 0xa3 */
  __IOM uint32_t LISTEN_WINDOW;                 /*!< 0x00000A08 A debug policy, bits are the same as CPUSS.AP_CTL register */
  __IOM uint32_t BOOT_CFG_ID;                   /*!< 0x00000A0C See the Confluence page MXSV2BOOT/BOY2+Provisioning */
  __IOM uint32_t BOOT_BANK_CTR_ADDR;            /*!< 0x00000A10 Pointer to a 32-bit counter that indicates the valid bank. If
                                                                the pointer is 0, bank switching is disabled. When the pointer
                                                                is non-zero, it refers to a pair of counters at the same offset
                                                                in flash, one in bank 0, the other in bank 1. This counter is
                                                                updated during the live update DFU procedure after the signature
                                                                check has been performed. If the counter in bank 0 is larger,
                                                                bank 0 is selected as the lower address range. If the counter in
                                                                bank 1 is larger, bank 1 is selected as the lower address range.
                                                                After the bank has been selected, the boot flow is the same as
                                                                the non-banked flow. */
  __IOM uint32_t BOOT_FAST_AUTH;                /*!< 0x00000A14 0xXXXX_5A3C - Fast authentication for L1 application (also for
                                                                Protected FW). 0x5A3C_XXXX - Fast authentication for L2
                                                                application. 0xXXXX_0000 - no Fast authentication for L1 app.
                                                                0x0000_XXXX - no Fast authentication for L2 app. Other - Invalid
                                                                data. */
  __IOM uint32_t BOOT_AUTH_L2;                  /*!< 0x00000A18 0xC39D_5455 (SEC_TRUE) - Authenticate L2 slot. 0x151D_D9BB
                                                                (SEC_FALSE) - Skip L2 slot authentication. Other - invalid. */
  __IOM uint32_t BOOT_MOVE_APP;                 /*!< 0x00000A1C 0xC39D_5455 (SEC_TRUE) - Enable a feature. 0x151D_D9BB
                                                                (SEC_FALSE) - Disable a feature. Other - Invalid value. */
  __IOM uint32_t BOOT_APP_LAYOUT_0_ADDR;        /*!< 0x00000A20 A layout of the applications in FLASH. Note PROT_FW app and IFX
                                                                RAM applications do are not using this layout. Consists of
                                                                (addr, size)*3 which may define a layout up to three
                                                                applications. */
  __IOM uint32_t BOOT_APP_LAYOUT_0_SIZE;        /*!< 0x00000A24 0 */
  __IOM uint32_t BOOT_APP_LAYOUT_1_ADDR;        /*!< 0x00000A28 0 */
  __IOM uint32_t BOOT_APP_LAYOUT_1_SIZE;        /*!< 0x00000A2C 0 */
  __IOM uint32_t BOOT_APP_LAYOUT_2_ADDR;        /*!< 0x00000A30 0 */
  __IOM uint32_t BOOT_APP_LAYOUT_2_SIZE;        /*!< 0x00000A34 0 */
  __IOM uint8_t  OEM_ROT_KEY_0_HASH[16];        /*!< 0x00000A38 Hash of primary OEM_ROT_KEY */
  __IOM uint8_t  OEM_ROT_KEY_1_HASH[16];        /*!< 0x00000A48 Hash of secondary OEM_ROT_KEY */
  __IOM uint8_t  BOOT_OD_CLK;                   /*!< 0x00000A58 See Boy2-198 for details 0 - 50MHz@1.2V 0x55 - 100MHz@1.2V 0xaa
                                                                - 180MHz@1.2V */
  __IOM uint8_t  PC_CTL_VALID;                  /*!< 0x00000A59 4-bit Bitfield - Bit 0 is unused, Bits 1-3 control PC1-3
                                                                handlers 1 = PCx can only be entered via PCx interrupt handler
                                                                (Sets CM33_PC_CTL.VALID[bit x] = 1) 0 = PCx is not 'special'. PC
                                                                may be switched to this value without CM33_PCx_HANDLER interrupt
                                                                vector When Protected FW is active, bit 1 cannot be set from OEM
                                                                policy */
   __IM uint16_t RESERVED39;
  __IOM uint32_t PC1_HANDLER;                   /*!< 0x00000A5C PC1_HANDLER is used to switch to PC1 when it is a 'Special' PC */
  __IOM uint32_t PC2_HANDLER;                   /*!< 0x00000A60 PC2_HANDLER is used to switch to PC1 when it is a 'Special' PC */
  __IOM uint32_t PC3_HANDLER;                   /*!< 0x00000A64 PC3_HANDLER is used to switch to PC1 when it is a 'Special' PC */
  __IOM uint32_t DFU_ENABLE;                    /*!< 0x00000A68 DFU is enabled when (GPIO_DFU_PINS != 0) and (DFU_ENABLE ==
                                                                SEC_TRUE). 0xC39D_5455 (SEC_TRUE) - DFU policy is enabled.
                                                                0x151D_D9BB (SEC_FALSE) - DFU policy is disabled. Other -
                                                                Invalid values. */
  __IOM uint32_t DFU_L1_UPDATE;                 /*!< 0x00000A6C Allow L1 update for (BOOT_CFG_ID == THREE_SLOTS). 0xC39D_5455
                                                                (SEC_TRUE) - L1 may be updated many times. 0x151D_D9BB
                                                                (SEC_FALSE) - Do not allow L1 update with DFU. Other - invalid
                                                                values. */
  __IOM uint8_t  N_RAM_MPC;                     /*!< 0x00000A70 Number of RAM MPC structs in the following table */
  __IOM uint8_t  N_FLASH_MPC;                   /*!< 0x00000A71 Number of flash MPC structs in the following table */
   __IM uint16_t RESERVED40;
  __IOM uint32_t MPC_STRUCT[2];                 /*!< 0x00000A74 RAM MPC structs followed by Flash MPC structs */
   __IM uint32_t RESERVED41[609];
  __IOM uint32_t FLASH_BOOT_OBJECT_SIZE;        /*!< 0x00001400 Flash Boot - Object Size */
  __IOM uint32_t FLASH_BOOT_VERSION_HIGH;       /*!< 0x00001404 Flash Boot - Major Version */
  __IOM uint32_t FLASH_BOOT_VERSION_LOW;        /*!< 0x00001408 Flash Boot - Minor version */
  __IOM uint32_t FB_RESET_HANDLER_ADDR;         /*!< 0x0000140C Flash Boot - Reset vector */
  __IOM uint32_t FB_FUNC_LIST[8];               /*!< 0x00001410 Flash Boot - Function pointer table */
  __IOM uint8_t  FLASH_BOOT_CODE[25040];        /*!< 0x00001430 Flash Boot - Code and Data */
  __IOM uint32_t SFLASH_ROW_COUNTER_HUK;        /*!< 0x00007600 Write counter for HUK flash row + tag indicating HUK flash row */
  __IOM uint8_t  HUK[32];                       /*!< 0x00007604 Hardware Unique Key */
  __IOM uint8_t  INITIAL_ATTESTATION_KEY[32];   /*!< 0x00007624 Initial attestation Key */
  __IOM uint8_t  OEM_RAW_DATA[256];             /*!< 0x00007644 OEM defined data block accessible to SPE only */
   __IM uint32_t RESERVED42[303];
  __IOM uint32_t SFLASH_ROW_COUNTER_MPN;        /*!< 0x00007C00 Write counter for MPN flash row + tag indicating MPN flash row */
  __IOM uint8_t  MPN_KEY[16];                   /*!< 0x00007C04 Unused for BOY2. */
  __IOM uint8_t  MPN_ROT_KEY_0_HASH[16];        /*!< 0x00007C14 Unused for BOY2. */
  __IOM uint8_t  MPN_ROT_KEY_1_HASH[16];        /*!< 0x00007C24 Unused for BOY2. */
   __IM uint32_t RESERVED43[115];
  __IOM uint32_t SFLASH_ROW_COUNTER_BACKUP;     /*!< 0x00007E00 Counter for tearing-safe backup region used for all
                                                                field-updatable pages */
} SFLASH_Type;                                  /*!< Size = 32260 (0x7E04) */


/* SFLASH.SI_REVISION_ID */
#define SFLASH_SI_REVISION_ID_SI_REVISION_ID_Pos 0UL
#define SFLASH_SI_REVISION_ID_SI_REVISION_ID_Msk 0xFFUL
/* SFLASH.SILICON_ID */
#define SFLASH_SILICON_ID_ID_Pos                0UL
#define SFLASH_SILICON_ID_ID_Msk                0xFFFFUL
/* SFLASH.FAMILY_ID */
#define SFLASH_FAMILY_ID_FAMILY_ID_Pos          0UL
#define SFLASH_FAMILY_ID_FAMILY_ID_Msk          0xFFFFUL
/* SFLASH.S1_TESTPGM_REV */
#define SFLASH_S1_TESTPGM_REV_DATA_Pos          0UL
#define SFLASH_S1_TESTPGM_REV_DATA_Msk          0xFFUL
/* SFLASH.S2_TESTPGM_REV */
#define SFLASH_S2_TESTPGM_REV_DATA_Pos          0UL
#define SFLASH_S2_TESTPGM_REV_DATA_Msk          0xFFUL
/* SFLASH.S3_TESTPGM_REV */
#define SFLASH_S3_TESTPGM_REV_DATA_Pos          0UL
#define SFLASH_S3_TESTPGM_REV_DATA_Msk          0xFFUL
/* SFLASH.CRI_TESTPGM_REV */
#define SFLASH_CRI_TESTPGM_REV_DATA_Pos         0UL
#define SFLASH_CRI_TESTPGM_REV_DATA_Msk         0xFFUL
/* SFLASH.CRI_AB_REV */
#define SFLASH_CRI_AB_REV_DATA_Pos              0UL
#define SFLASH_CRI_AB_REV_DATA_Msk              0xFFUL
/* SFLASH.CHI_TESTPGM_REV */
#define SFLASH_CHI_TESTPGM_REV_DATA_Pos         0UL
#define SFLASH_CHI_TESTPGM_REV_DATA_Msk         0xFFUL
/* SFLASH.SFLASH_SVN */
#define SFLASH_SFLASH_SVN_DATA32_Pos            0UL
#define SFLASH_SFLASH_SVN_DATA32_Msk            0xFFFFFFFFUL
/* SFLASH.SW_RED_ADDR_S0 */
#define SFLASH_SW_RED_ADDR_S0_DATA_Pos          0UL
#define SFLASH_SW_RED_ADDR_S0_DATA_Msk          0xFFUL
/* SFLASH.SW_RED_ADDR_S1 */
#define SFLASH_SW_RED_ADDR_S1_DATA_Pos          0UL
#define SFLASH_SW_RED_ADDR_S1_DATA_Msk          0xFFUL
/* SFLASH.SW_RED_ADDR_S2 */
#define SFLASH_SW_RED_ADDR_S2_DATA_Pos          0UL
#define SFLASH_SW_RED_ADDR_S2_DATA_Msk          0xFFUL
/* SFLASH.SW_RED_ADDR_S3 */
#define SFLASH_SW_RED_ADDR_S3_DATA_Pos          0UL
#define SFLASH_SW_RED_ADDR_S3_DATA_Msk          0xFFUL
/* SFLASH.SW_RED_EN_S_7_0 */
#define SFLASH_SW_RED_EN_S_7_0_DATA_Pos         0UL
#define SFLASH_SW_RED_EN_S_7_0_DATA_Msk         0xFFUL
/* SFLASH.SW_VCT_TRIM_HV */
#define SFLASH_SW_VCT_TRIM_HV_DATA_Pos          0UL
#define SFLASH_SW_VCT_TRIM_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_CDAC_HV */
#define SFLASH_SW_CDAC_HV_DATA_Pos              0UL
#define SFLASH_SW_CDAC_HV_DATA_Msk              0xFFUL
/* SFLASH.SW_VBG_TRIM_HV */
#define SFLASH_SW_VBG_TRIM_HV_DATA_Pos          0UL
#define SFLASH_SW_VBG_TRIM_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_VBG_TC_TRIM_HV */
#define SFLASH_SW_VBG_TC_TRIM_HV_DATA_Pos       0UL
#define SFLASH_SW_VBG_TC_TRIM_HV_DATA_Msk       0xFFUL
/* SFLASH.SW_IPREF_TRIMA_HV */
#define SFLASH_SW_IPREF_TRIMA_HV_DATA_Pos       0UL
#define SFLASH_SW_IPREF_TRIMA_HV_DATA_Msk       0xFFUL
/* SFLASH.SW_ICREF_TRIM_HV */
#define SFLASH_SW_ICREF_TRIM_HV_DATA_Pos        0UL
#define SFLASH_SW_ICREF_TRIM_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_ICREF_TC_TRIM_HV */
#define SFLASH_SW_ICREF_TC_TRIM_HV_DATA_Pos     0UL
#define SFLASH_SW_ICREF_TC_TRIM_HV_DATA_Msk     0xFFUL
/* SFLASH.SW_IPREF_TRIM_HV */
#define SFLASH_SW_IPREF_TRIM_HV_DATA_Pos        0UL
#define SFLASH_SW_IPREF_TRIM_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_IPREF_TC_HV */
#define SFLASH_SW_IPREF_TC_HV_DATA_Pos          0UL
#define SFLASH_SW_IPREF_TC_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_IDAC_ULP_HV */
#define SFLASH_SW_IDAC_ULP_HV_DATA_Pos          0UL
#define SFLASH_SW_IDAC_ULP_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_VREF_SEL_ULP_HV */
#define SFLASH_SW_VREF_SEL_ULP_HV_DATA_Pos      0UL
#define SFLASH_SW_VREF_SEL_ULP_HV_DATA_Msk      0xFFUL
/* SFLASH.SW_IDAC_LP_HV */
#define SFLASH_SW_IDAC_LP_HV_DATA_Pos           0UL
#define SFLASH_SW_IDAC_LP_HV_DATA_Msk           0xFFUL
/* SFLASH.SW_VREF_SEL_LP_HV */
#define SFLASH_SW_VREF_SEL_LP_HV_DATA_Pos       0UL
#define SFLASH_SW_VREF_SEL_LP_HV_DATA_Msk       0xFFUL
/* SFLASH.SW_OSC_TRIM_HV */
#define SFLASH_SW_OSC_TRIM_HV_DATA_Pos          0UL
#define SFLASH_SW_OSC_TRIM_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_OSC_RANGE_TRIM_HV */
#define SFLASH_SW_OSC_RANGE_TRIM_HV_DATA_Pos    0UL
#define SFLASH_SW_OSC_RANGE_TRIM_HV_DATA_Msk    0xFFUL
/* SFLASH.SW_VPROT_ACT_HV */
#define SFLASH_SW_VPROT_ACT_HV_DATA_Pos         0UL
#define SFLASH_SW_VPROT_ACT_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_OSC_TEMPCO_HV */
#define SFLASH_SW_OSC_TEMPCO_HV_DATA_Pos        0UL
#define SFLASH_SW_OSC_TEMPCO_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_LAT_DIS3_HV */
#define SFLASH_SW_LAT_DIS3_HV_DATA_Pos          0UL
#define SFLASH_SW_LAT_DIS3_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_PM_EN_HV */
#define SFLASH_SW_PM_EN_HV_DATA_Pos             0UL
#define SFLASH_SW_PM_EN_HV_DATA_Msk             0xFFUL
/* SFLASH.SW_REG_ACT_HV */
#define SFLASH_SW_REG_ACT_HV_DATA_Pos           0UL
#define SFLASH_SW_REG_ACT_HV_DATA_Msk           0xFFUL
/* SFLASH.SW_FDIV_TRIM_HV */
#define SFLASH_SW_FDIV_TRIM_HV_DATA_Pos         0UL
#define SFLASH_SW_FDIV_TRIM_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_VDDHI_HV */
#define SFLASH_SW_VDDHI_HV_DATA_Pos             0UL
#define SFLASH_SW_VDDHI_HV_DATA_Msk             0xFFUL
/* SFLASH.SW_TURBO_PULSEW_HV */
#define SFLASH_SW_TURBO_PULSEW_HV_DATA_Pos      0UL
#define SFLASH_SW_TURBO_PULSEW_HV_DATA_Msk      0xFFUL
/* SFLASH.SW_IOSC_TRIM_HV */
#define SFLASH_SW_IOSC_TRIM_HV_DATA_Pos         0UL
#define SFLASH_SW_IOSC_TRIM_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_CL_ISO_DIS_HV */
#define SFLASH_SW_CL_ISO_DIS_HV_DATA_Pos        0UL
#define SFLASH_SW_CL_ISO_DIS_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_R_GRANT_EN_HV */
#define SFLASH_SW_R_GRANT_EN_HV_DATA_Pos        0UL
#define SFLASH_SW_R_GRANT_EN_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_LP_ULP_SW_HV */
#define SFLASH_SW_LP_ULP_SW_HV_DATA_Pos         0UL
#define SFLASH_SW_LP_ULP_SW_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_VLIM_TRIM_ULP_HV */
#define SFLASH_SW_VLIM_TRIM_ULP_HV_DATA_Pos     0UL
#define SFLASH_SW_VLIM_TRIM_ULP_HV_DATA_Msk     0xFFUL
/* SFLASH.SW_SDAC_ULP_HV */
#define SFLASH_SW_SDAC_ULP_HV_DATA_Pos          0UL
#define SFLASH_SW_SDAC_ULP_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_ITIM_ULP_HV */
#define SFLASH_SW_ITIM_ULP_HV_DATA_Pos          0UL
#define SFLASH_SW_ITIM_ULP_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_FM_READY_DEL_ULP_HV */
#define SFLASH_SW_FM_READY_DEL_ULP_HV_DATA_Pos  0UL
#define SFLASH_SW_FM_READY_DEL_ULP_HV_DATA_Msk  0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T8_ULP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T8_ULP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T8_ULP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_READY_RESTART_N_HV */
#define SFLASH_SW_READY_RESTART_N_HV_DATA_Pos   0UL
#define SFLASH_SW_READY_RESTART_N_HV_DATA_Msk   0xFFUL
/* SFLASH.SW_VBST_S_DIS_HV */
#define SFLASH_SW_VBST_S_DIS_HV_DATA_Pos        0UL
#define SFLASH_SW_VBST_S_DIS_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_AUTO_PULSE_HV */
#define SFLASH_SW_AUTO_PULSE_HV_DATA_Pos        0UL
#define SFLASH_SW_AUTO_PULSE_HV_DATA_Msk        0xFFUL
/* SFLASH.SW_UGB_EN_HV */
#define SFLASH_SW_UGB_EN_HV_DATA_Pos            0UL
#define SFLASH_SW_UGB_EN_HV_DATA_Msk            0xFFUL
/* SFLASH.SW_VLIM_TRIM_LP_HV */
#define SFLASH_SW_VLIM_TRIM_LP_HV_DATA_Pos      0UL
#define SFLASH_SW_VLIM_TRIM_LP_HV_DATA_Msk      0xFFUL
/* SFLASH.SW_SDAC_LP_HV */
#define SFLASH_SW_SDAC_LP_HV_DATA_Pos           0UL
#define SFLASH_SW_SDAC_LP_HV_DATA_Msk           0xFFUL
/* SFLASH.SW_ITIM_LP_HV */
#define SFLASH_SW_ITIM_LP_HV_DATA_Pos           0UL
#define SFLASH_SW_ITIM_LP_HV_DATA_Msk           0xFFUL
/* SFLASH.SW_FM_READY_DEL_LP_HV */
#define SFLASH_SW_FM_READY_DEL_LP_HV_DATA_Pos   0UL
#define SFLASH_SW_FM_READY_DEL_LP_HV_DATA_Msk   0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T8_LP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T8_LP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T8_LP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_AMUX_SEL_HV */
#define SFLASH_SW_AMUX_SEL_HV_DATA_Pos          0UL
#define SFLASH_SW_AMUX_SEL_HV_DATA_Msk          0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T1_ULP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T1_ULP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T1_ULP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T4_ULP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T4_ULP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T4_ULP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T5_ULP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T5_ULP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T5_ULP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T6_ULP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T6_ULP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T6_ULP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T1_LP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T1_LP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T1_LP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T4_LP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T4_LP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T4_LP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T5_LP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T5_LP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T5_LP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_SA_CTL_TRIM_T6_LP_HV */
#define SFLASH_SW_SA_CTL_TRIM_T6_LP_HV_DATA_Pos 0UL
#define SFLASH_SW_SA_CTL_TRIM_T6_LP_HV_DATA_Msk 0xFFUL
/* SFLASH.SW_ERSX8_CLK_SEL_HV */
#define SFLASH_SW_ERSX8_CLK_SEL_HV_DATA_Pos     0UL
#define SFLASH_SW_ERSX8_CLK_SEL_HV_DATA_Msk     0xFFUL
/* SFLASH.SW_FM_ACTIVE_HV */
#define SFLASH_SW_FM_ACTIVE_HV_DATA_Pos         0UL
#define SFLASH_SW_FM_ACTIVE_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_TURBO_EXT_HV */
#define SFLASH_SW_TURBO_EXT_HV_DATA_Pos         0UL
#define SFLASH_SW_TURBO_EXT_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_NPDAC_HWCTL_DIS_HV */
#define SFLASH_SW_NPDAC_HWCTL_DIS_HV_DATA_Pos   0UL
#define SFLASH_SW_NPDAC_HWCTL_DIS_HV_DATA_Msk   0xFFUL
/* SFLASH.SW_FM_READY_DIS_HV */
#define SFLASH_SW_FM_READY_DIS_HV_DATA_Pos      0UL
#define SFLASH_SW_FM_READY_DIS_HV_DATA_Msk      0xFFUL
/* SFLASH.SW_ERSX8_EN_ALL_HV */
#define SFLASH_SW_ERSX8_EN_ALL_HV_DATA_Pos      0UL
#define SFLASH_SW_ERSX8_EN_ALL_HV_DATA_Msk      0xFFUL
/* SFLASH.SW_READY_DEL_HV */
#define SFLASH_SW_READY_DEL_HV_DATA_Pos         0UL
#define SFLASH_SW_READY_DEL_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_PTRIM_ULP_HV */
#define SFLASH_SW_PTRIM_ULP_HV_DATA_Pos         0UL
#define SFLASH_SW_PTRIM_ULP_HV_DATA_Msk         0xFFUL
/* SFLASH.SW_PTRIM_LP_HV */
#define SFLASH_SW_PTRIM_LP_HV_DATA_Pos          0UL
#define SFLASH_SW_PTRIM_LP_HV_DATA_Msk          0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_LO0 */
#define SFLASH_VIRGIN_KEY_VAL_LO0_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_LO0_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_LO1 */
#define SFLASH_VIRGIN_KEY_VAL_LO1_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_LO1_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_LO2 */
#define SFLASH_VIRGIN_KEY_VAL_LO2_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_LO2_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_LO3 */
#define SFLASH_VIRGIN_KEY_VAL_LO3_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_LO3_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_HI0 */
#define SFLASH_VIRGIN_KEY_VAL_HI0_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_HI0_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_HI1 */
#define SFLASH_VIRGIN_KEY_VAL_HI1_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_HI1_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_HI2 */
#define SFLASH_VIRGIN_KEY_VAL_HI2_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_HI2_DATA_Msk      0xFFUL
/* SFLASH.VIRGIN_KEY_VAL_HI3 */
#define SFLASH_VIRGIN_KEY_VAL_HI3_DATA_Pos      0UL
#define SFLASH_VIRGIN_KEY_VAL_HI3_DATA_Msk      0xFFUL
/* SFLASH.GENERAL_TRIM_TABLE */
#define SFLASH_GENERAL_TRIM_TABLE_DATA_Pos      0UL
#define SFLASH_GENERAL_TRIM_TABLE_DATA_Msk      0xFFUL
/* SFLASH.SW_PGPREPGMPW_LO */
#define SFLASH_SW_PGPREPGMPW_LO_DATA_Pos        0UL
#define SFLASH_SW_PGPREPGMPW_LO_DATA_Msk        0xFFUL
/* SFLASH.SW_PGPREPGMPW_HI */
#define SFLASH_SW_PGPREPGMPW_HI_DATA_Pos        0UL
#define SFLASH_SW_PGPREPGMPW_HI_DATA_Msk        0xFFUL
/* SFLASH.SW_PGPREPGM_NDAC */
#define SFLASH_SW_PGPREPGM_NDAC_DATA8_Pos       0UL
#define SFLASH_SW_PGPREPGM_NDAC_DATA8_Msk       0xFFUL
/* SFLASH.SW_PGPREPGM_PDAC */
#define SFLASH_SW_PGPREPGM_PDAC_DATA8_Pos       0UL
#define SFLASH_SW_PGPREPGM_PDAC_DATA8_Msk       0xFFUL
/* SFLASH.SW_PGPREPGM_CDAC */
#define SFLASH_SW_PGPREPGM_CDAC_DATA8_Pos       0UL
#define SFLASH_SW_PGPREPGM_CDAC_DATA8_Msk       0xFFUL
/* SFLASH.SW_PGPREPGM_MDAC */
#define SFLASH_SW_PGPREPGM_MDAC_DATA8_Pos       0UL
#define SFLASH_SW_PGPREPGM_MDAC_DATA8_Msk       0xFFUL
/* SFLASH.SW_SUBSECTPREPGMPW_LO */
#define SFLASH_SW_SUBSECTPREPGMPW_LO_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGMPW_LO_DATA8_Msk  0xFFUL
/* SFLASH.SW_SUBSECTPREPGMPW_HI */
#define SFLASH_SW_SUBSECTPREPGMPW_HI_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGMPW_HI_DATA8_Msk  0xFFUL
/* SFLASH.SW_SUBSECTPREPGM_NDAC */
#define SFLASH_SW_SUBSECTPREPGM_NDAC_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGM_NDAC_DATA8_Msk  0xFFUL
/* SFLASH.SW_SUBSECTPREPGM_PDAC */
#define SFLASH_SW_SUBSECTPREPGM_PDAC_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGM_PDAC_DATA8_Msk  0xFFUL
/* SFLASH.SW_SUBSECTPREPGM_CDAC */
#define SFLASH_SW_SUBSECTPREPGM_CDAC_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGM_CDAC_DATA8_Msk  0xFFUL
/* SFLASH.SW_SUBSECTPREPGM_MDAC */
#define SFLASH_SW_SUBSECTPREPGM_MDAC_DATA8_Pos  0UL
#define SFLASH_SW_SUBSECTPREPGM_MDAC_DATA8_Msk  0xFFUL
/* SFLASH.SW_SECTPREPGMPW_LO */
#define SFLASH_SW_SECTPREPGMPW_LO_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGMPW_LO_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTPREPGMPW_HI */
#define SFLASH_SW_SECTPREPGMPW_HI_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGMPW_HI_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTPREPGM_NDAC */
#define SFLASH_SW_SECTPREPGM_NDAC_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGM_NDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTPREPGM_PDAC */
#define SFLASH_SW_SECTPREPGM_PDAC_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGM_PDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTPREPGM_CDAC */
#define SFLASH_SW_SECTPREPGM_CDAC_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGM_CDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTPREPGM_MDAC */
#define SFLASH_SW_SECTPREPGM_MDAC_DATA8_Pos     0UL
#define SFLASH_SW_SECTPREPGM_MDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGMPW_LO */
#define SFLASH_SW_BULKPREPGMPW_LO_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGMPW_LO_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGMPW_HI */
#define SFLASH_SW_BULKPREPGMPW_HI_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGMPW_HI_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGM_NDAC */
#define SFLASH_SW_BULKPREPGM_NDAC_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGM_NDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGM_PDAC */
#define SFLASH_SW_BULKPREPGM_PDAC_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGM_PDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGM_CDAC */
#define SFLASH_SW_BULKPREPGM_CDAC_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGM_CDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_BULKPREPGM_MDAC */
#define SFLASH_SW_BULKPREPGM_MDAC_DATA8_Pos     0UL
#define SFLASH_SW_BULKPREPGM_MDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_PGPGMPW_LO */
#define SFLASH_SW_PGPGMPW_LO_DATA8_Pos          0UL
#define SFLASH_SW_PGPGMPW_LO_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGPGMPW_HI */
#define SFLASH_SW_PGPGMPW_HI_DATA8_Pos          0UL
#define SFLASH_SW_PGPGMPW_HI_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGPGM_NDAC */
#define SFLASH_SW_PGPGM_NDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGPGM_NDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGPGM_PDAC */
#define SFLASH_SW_PGPGM_PDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGPGM_PDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGPGM_CDAC */
#define SFLASH_SW_PGPGM_CDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGPGM_CDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGPGM_MDAC */
#define SFLASH_SW_PGPGM_MDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGPGM_MDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_SECTPGMPW_LO */
#define SFLASH_SW_SECTPGMPW_LO_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGMPW_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTPGMPW_HI */
#define SFLASH_SW_SECTPGMPW_HI_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGMPW_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTPGM_NDAC */
#define SFLASH_SW_SECTPGM_NDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGM_NDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTPGM_PDAC */
#define SFLASH_SW_SECTPGM_PDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGM_PDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTPGM_CDAC */
#define SFLASH_SW_SECTPGM_CDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGM_CDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTPGM_MDAC */
#define SFLASH_SW_SECTPGM_MDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTPGM_MDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGMPW_LO */
#define SFLASH_SW_BULKPGMPW_LO_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGMPW_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGMPW_HI */
#define SFLASH_SW_BULKPGMPW_HI_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGMPW_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGM_NDAC */
#define SFLASH_SW_BULKPGM_NDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGM_NDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGM_PDAC */
#define SFLASH_SW_BULKPGM_PDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGM_PDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGM_CDAC */
#define SFLASH_SW_BULKPGM_CDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGM_CDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKPGM_MDAC */
#define SFLASH_SW_BULKPGM_MDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKPGM_MDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_PGERSPW_LO */
#define SFLASH_SW_PGERSPW_LO_DATA8_Pos          0UL
#define SFLASH_SW_PGERSPW_LO_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGERSPW_HI */
#define SFLASH_SW_PGERSPW_HI_DATA8_Pos          0UL
#define SFLASH_SW_PGERSPW_HI_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGERS_NDAC */
#define SFLASH_SW_PGERS_NDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGERS_NDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGERS_PDAC */
#define SFLASH_SW_PGERS_PDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGERS_PDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_PGERS_CDAC */
#define SFLASH_SW_PGERS_CDAC_DATA8_Pos          0UL
#define SFLASH_SW_PGERS_CDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_SUBSECTERSPW_LO */
#define SFLASH_SW_SUBSECTERSPW_LO_DATA8_Pos     0UL
#define SFLASH_SW_SUBSECTERSPW_LO_DATA8_Msk     0xFFUL
/* SFLASH.SW_SUBSECTERSPW_HI */
#define SFLASH_SW_SUBSECTERSPW_HI_DATA8_Pos     0UL
#define SFLASH_SW_SUBSECTERSPW_HI_DATA8_Msk     0xFFUL
/* SFLASH.SW_SUBSECTERS_NDAC */
#define SFLASH_SW_SUBSECTERS_NDAC_DATA8_Pos     0UL
#define SFLASH_SW_SUBSECTERS_NDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SUBSECTERS_PDAC */
#define SFLASH_SW_SUBSECTERS_PDAC_DATA8_Pos     0UL
#define SFLASH_SW_SUBSECTERS_PDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SUBSECTERS_CDAC */
#define SFLASH_SW_SUBSECTERS_CDAC_DATA8_Pos     0UL
#define SFLASH_SW_SUBSECTERS_CDAC_DATA8_Msk     0xFFUL
/* SFLASH.SW_SECTERSPW_LO */
#define SFLASH_SW_SECTERSPW_LO_DATA8_Pos        0UL
#define SFLASH_SW_SECTERSPW_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTERSPW_HI */
#define SFLASH_SW_SECTERSPW_HI_DATA8_Pos        0UL
#define SFLASH_SW_SECTERSPW_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTERS_NDAC */
#define SFLASH_SW_SECTERS_NDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTERS_NDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTERS_PDAC */
#define SFLASH_SW_SECTERS_PDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTERS_PDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SECTERS_CDAC */
#define SFLASH_SW_SECTERS_CDAC_DATA8_Pos        0UL
#define SFLASH_SW_SECTERS_CDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKERSPW_LO */
#define SFLASH_SW_BULKERSPW_LO_DATA8_Pos        0UL
#define SFLASH_SW_BULKERSPW_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKERSPW_HI */
#define SFLASH_SW_BULKERSPW_HI_DATA8_Pos        0UL
#define SFLASH_SW_BULKERSPW_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKERS_NDAC */
#define SFLASH_SW_BULKERS_NDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKERS_NDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKERS_PDAC */
#define SFLASH_SW_BULKERS_PDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKERS_PDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_BULKERS_CDAC */
#define SFLASH_SW_BULKERS_CDAC_DATA8_Pos        0UL
#define SFLASH_SW_BULKERS_CDAC_DATA8_Msk        0xFFUL
/* SFLASH.SW_SEQ1PW_LO */
#define SFLASH_SW_SEQ1PW_LO_DATA8_Pos           0UL
#define SFLASH_SW_SEQ1PW_LO_DATA8_Msk           0xFFUL
/* SFLASH.SW_SEQ1PW_HI */
#define SFLASH_SW_SEQ1PW_HI_DATA8_Pos           0UL
#define SFLASH_SW_SEQ1PW_HI_DATA8_Msk           0xFFUL
/* SFLASH.SW_SEQ2PREPW_LO */
#define SFLASH_SW_SEQ2PREPW_LO_DATA8_Pos        0UL
#define SFLASH_SW_SEQ2PREPW_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_SEQ2PREPW_HI */
#define SFLASH_SW_SEQ2PREPW_HI_DATA8_Pos        0UL
#define SFLASH_SW_SEQ2PREPW_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_SEQ2POSTPW_LO */
#define SFLASH_SW_SEQ2POSTPW_LO_DATA8_Pos       0UL
#define SFLASH_SW_SEQ2POSTPW_LO_DATA8_Msk       0xFFUL
/* SFLASH.SW_SEQ2POSTPW_HI */
#define SFLASH_SW_SEQ2POSTPW_HI_DATA8_Pos       0UL
#define SFLASH_SW_SEQ2POSTPW_HI_DATA8_Msk       0xFFUL
/* SFLASH.SW_SEQ3PW_LO */
#define SFLASH_SW_SEQ3PW_LO_DATA8_Pos           0UL
#define SFLASH_SW_SEQ3PW_LO_DATA8_Msk           0xFFUL
/* SFLASH.SW_SEQ3PW_HI */
#define SFLASH_SW_SEQ3PW_HI_DATA8_Pos           0UL
#define SFLASH_SW_SEQ3PW_HI_DATA8_Msk           0xFFUL
/* SFLASH.SW_NPDAC_STEP_TIME */
#define SFLASH_SW_NPDAC_STEP_TIME_DATA8_Pos     0UL
#define SFLASH_SW_NPDAC_STEP_TIME_DATA8_Msk     0xFFUL
/* SFLASH.SW_NPDAC_ZERO_TIME */
#define SFLASH_SW_NPDAC_ZERO_TIME_DATA8_Pos     0UL
#define SFLASH_SW_NPDAC_ZERO_TIME_DATA8_Msk     0xFFUL
/* SFLASH.SW_NDAC_MIN */
#define SFLASH_SW_NDAC_MIN_DATA8_Pos            0UL
#define SFLASH_SW_NDAC_MIN_DATA8_Msk            0xFFUL
/* SFLASH.SW_PDAC_MIN */
#define SFLASH_SW_PDAC_MIN_DATA8_Pos            0UL
#define SFLASH_SW_PDAC_MIN_DATA8_Msk            0xFFUL
/* SFLASH.SW_SCALE_SEQ01 */
#define SFLASH_SW_SCALE_SEQ01_DATA8_Pos         0UL
#define SFLASH_SW_SCALE_SEQ01_DATA8_Msk         0xFFUL
/* SFLASH.SW_SCALE_SEQ12 */
#define SFLASH_SW_SCALE_SEQ12_DATA8_Pos         0UL
#define SFLASH_SW_SCALE_SEQ12_DATA8_Msk         0xFFUL
/* SFLASH.SW_SCALE_SEQ23 */
#define SFLASH_SW_SCALE_SEQ23_DATA8_Pos         0UL
#define SFLASH_SW_SCALE_SEQ23_DATA8_Msk         0xFFUL
/* SFLASH.SW_SCALE_SEQ30 */
#define SFLASH_SW_SCALE_SEQ30_DATA8_Pos         0UL
#define SFLASH_SW_SCALE_SEQ30_DATA8_Msk         0xFFUL
/* SFLASH.SW_SCALE_PE_ON */
#define SFLASH_SW_SCALE_PE_ON_DATA8_Pos         0UL
#define SFLASH_SW_SCALE_PE_ON_DATA8_Msk         0xFFUL
/* SFLASH.SW_SCALE_PE_OFF */
#define SFLASH_SW_SCALE_PE_OFF_DATA8_Pos        0UL
#define SFLASH_SW_SCALE_PE_OFF_DATA8_Msk        0xFFUL
/* SFLASH.SW_TIMER_CLOCK_FRQ */
#define SFLASH_SW_TIMER_CLOCK_FRQ_DATA8_Pos     0UL
#define SFLASH_SW_TIMER_CLOCK_FRQ_DATA8_Msk     0xFFUL
/* SFLASH.SW_RGRANT_DELAY_PEON */
#define SFLASH_SW_RGRANT_DELAY_PEON_DATA8_Pos   0UL
#define SFLASH_SW_RGRANT_DELAY_PEON_DATA8_Msk   0xFFUL
/* SFLASH.SW_RGRANT_DELAY_PEOFF */
#define SFLASH_SW_RGRANT_DELAY_PEOFF_DATA8_Pos  0UL
#define SFLASH_SW_RGRANT_DELAY_PEOFF_DATA8_Msk  0xFFUL
/* SFLASH.SW_RGRANT_DELAY_SEQ01 */
#define SFLASH_SW_RGRANT_DELAY_SEQ01_DATA8_Pos  0UL
#define SFLASH_SW_RGRANT_DELAY_SEQ01_DATA8_Msk  0xFFUL
/* SFLASH.SW_RGRANT_DELAY_SEQ12 */
#define SFLASH_SW_RGRANT_DELAY_SEQ12_DATA8_Pos  0UL
#define SFLASH_SW_RGRANT_DELAY_SEQ12_DATA8_Msk  0xFFUL
/* SFLASH.SW_RGRANT_DELAY_SEQ23 */
#define SFLASH_SW_RGRANT_DELAY_SEQ23_DATA8_Pos  0UL
#define SFLASH_SW_RGRANT_DELAY_SEQ23_DATA8_Msk  0xFFUL
/* SFLASH.SW_RGRANT_DELAY_SEQ30 */
#define SFLASH_SW_RGRANT_DELAY_SEQ30_DATA8_Pos  0UL
#define SFLASH_SW_RGRANT_DELAY_SEQ30_DATA8_Msk  0xFFUL
/* SFLASH.SW_RGRANT_DELAY_CLK */
#define SFLASH_SW_RGRANT_DELAY_CLK_DATA8_Pos    0UL
#define SFLASH_SW_RGRANT_DELAY_CLK_DATA8_Msk    0xFFUL
/* SFLASH.SW_PREPROG_CSL */
#define SFLASH_SW_PREPROG_CSL_DATA8_Pos         0UL
#define SFLASH_SW_PREPROG_CSL_DATA8_Msk         0xFFUL
/* SFLASH.SW_NEGMM_NDAC */
#define SFLASH_SW_NEGMM_NDAC_DATA8_Pos          0UL
#define SFLASH_SW_NEGMM_NDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_NEGMM_PDAC */
#define SFLASH_SW_NEGMM_PDAC_DATA8_Pos          0UL
#define SFLASH_SW_NEGMM_PDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_NEGMM_CDAC */
#define SFLASH_SW_NEGMM_CDAC_DATA8_Pos          0UL
#define SFLASH_SW_NEGMM_CDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_POSMM_NDAC */
#define SFLASH_SW_POSMM_NDAC_DATA8_Pos          0UL
#define SFLASH_SW_POSMM_NDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_POSMM_PDAC */
#define SFLASH_SW_POSMM_PDAC_DATA8_Pos          0UL
#define SFLASH_SW_POSMM_PDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_POSMM_CDAC */
#define SFLASH_SW_POSMM_CDAC_DATA8_Pos          0UL
#define SFLASH_SW_POSMM_CDAC_DATA8_Msk          0xFFUL
/* SFLASH.SW_TTMDDELAY_LO */
#define SFLASH_SW_TTMDDELAY_LO_DATA8_Pos        0UL
#define SFLASH_SW_TTMDDELAY_LO_DATA8_Msk        0xFFUL
/* SFLASH.SW_TTMDDELAY_HI */
#define SFLASH_SW_TTMDDELAY_HI_DATA8_Pos        0UL
#define SFLASH_SW_TTMDDELAY_HI_DATA8_Msk        0xFFUL
/* SFLASH.SW_PUMP_OFF_DELAY_HV */
#define SFLASH_SW_PUMP_OFF_DELAY_HV_DATA8_Pos   0UL
#define SFLASH_SW_PUMP_OFF_DELAY_HV_DATA8_Msk   0xFFUL
/* SFLASH.SW_MDAC_OFF_DELAY_HV */
#define SFLASH_SW_MDAC_OFF_DELAY_HV_DATA8_Pos   0UL
#define SFLASH_SW_MDAC_OFF_DELAY_HV_DATA8_Msk   0xFFUL
/* SFLASH.SW_SCALE_ERS_SEQ01 */
#define SFLASH_SW_SCALE_ERS_SEQ01_DATA8_Pos     0UL
#define SFLASH_SW_SCALE_ERS_SEQ01_DATA8_Msk     0xFFUL
/* SFLASH.SW_SCALE_ERS_SEQ12 */
#define SFLASH_SW_SCALE_ERS_SEQ12_DATA8_Pos     0UL
#define SFLASH_SW_SCALE_ERS_SEQ12_DATA8_Msk     0xFFUL
/* SFLASH.SW_SCALE_ERS_SEQ23 */
#define SFLASH_SW_SCALE_ERS_SEQ23_DATA8_Pos     0UL
#define SFLASH_SW_SCALE_ERS_SEQ23_DATA8_Msk     0xFFUL
/* SFLASH.SW_SCALE_ERS_PEON */
#define SFLASH_SW_SCALE_ERS_PEON_DATA8_Pos      0UL
#define SFLASH_SW_SCALE_ERS_PEON_DATA8_Msk      0xFFUL
/* SFLASH.SW_SCALE_ERS_PEOFF */
#define SFLASH_SW_SCALE_ERS_PEOFF_DATA8_Pos     0UL
#define SFLASH_SW_SCALE_ERS_PEOFF_DATA8_Msk     0xFFUL
/* SFLASH.SW_RGRANT_DELAY_ERS_PEON */
#define SFLASH_SW_RGRANT_DELAY_ERS_PEON_DATA8_Pos 0UL
#define SFLASH_SW_RGRANT_DELAY_ERS_PEON_DATA8_Msk 0xFFUL
/* SFLASH.SW_RGRANT_DELAY_ERS_PEOFF */
#define SFLASH_SW_RGRANT_DELAY_ERS_PEOFF_DATA8_Pos 0UL
#define SFLASH_SW_RGRANT_DELAY_ERS_PEOFF_DATA8_Msk 0xFFUL
/* SFLASH.SW_RGRANT_DELAY_ERS_SEQ01 */
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ01_DATA8_Pos 0UL
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ01_DATA8_Msk 0xFFUL
/* SFLASH.SW_RGRANT_DELAY_ERS_SEQ12 */
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ12_DATA8_Pos 0UL
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ12_DATA8_Msk 0xFFUL
/* SFLASH.SW_RGRANT_DELAY_ERS_SEQ23 */
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ23_DATA8_Pos 0UL
#define SFLASH_SW_RGRANT_DELAY_ERS_SEQ23_DATA8_Msk 0xFFUL
/* SFLASH.SW_PL_SOFT_SET_EN */
#define SFLASH_SW_PL_SOFT_SET_EN_DATA8_Pos      0UL
#define SFLASH_SW_PL_SOFT_SET_EN_DATA8_Msk      0xFFUL
/* SFLASH.DIE_LOT */
#define SFLASH_DIE_LOT_LOT_Pos                  0UL
#define SFLASH_DIE_LOT_LOT_Msk                  0xFFUL
/* SFLASH.DIE_WAFER */
#define SFLASH_DIE_WAFER_WAFER_Pos              0UL
#define SFLASH_DIE_WAFER_WAFER_Msk              0xFFUL
/* SFLASH.DIE_X */
#define SFLASH_DIE_X_X_Pos                      0UL
#define SFLASH_DIE_X_X_Msk                      0xFFUL
/* SFLASH.DIE_Y */
#define SFLASH_DIE_Y_Y_Pos                      0UL
#define SFLASH_DIE_Y_Y_Msk                      0xFFUL
/* SFLASH.DIE_SORT */
#define SFLASH_DIE_SORT_S1_PASS_Pos             0UL
#define SFLASH_DIE_SORT_S1_PASS_Msk             0x1UL
#define SFLASH_DIE_SORT_S2_PASS_Pos             1UL
#define SFLASH_DIE_SORT_S2_PASS_Msk             0x2UL
#define SFLASH_DIE_SORT_S3_PASS_Pos             2UL
#define SFLASH_DIE_SORT_S3_PASS_Msk             0x4UL
#define SFLASH_DIE_SORT_CRI_PASS_Pos            3UL
#define SFLASH_DIE_SORT_CRI_PASS_Msk            0x8UL
#define SFLASH_DIE_SORT_CHI_PASS_Pos            4UL
#define SFLASH_DIE_SORT_CHI_PASS_Msk            0x10UL
#define SFLASH_DIE_SORT_ENG_PASS_Pos            5UL
#define SFLASH_DIE_SORT_ENG_PASS_Msk            0x20UL
/* SFLASH.DIE_MINOR */
#define SFLASH_DIE_MINOR_MINOR_Pos              0UL
#define SFLASH_DIE_MINOR_MINOR_Msk              0xFFUL
/* SFLASH.DIE_DAY */
#define SFLASH_DIE_DAY_MINOR_Pos                0UL
#define SFLASH_DIE_DAY_MINOR_Msk                0xFFUL
/* SFLASH.DIE_MONTH */
#define SFLASH_DIE_MONTH_MINOR_Pos              0UL
#define SFLASH_DIE_MONTH_MINOR_Msk              0xFFUL
/* SFLASH.DIE_YEAR */
#define SFLASH_DIE_YEAR_MINOR_Pos               0UL
#define SFLASH_DIE_YEAR_MINOR_Msk               0xFFUL
/* SFLASH.CSP_PANEL_ID */
#define SFLASH_CSP_PANEL_ID_DATA32_Pos          0UL
#define SFLASH_CSP_PANEL_ID_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.SAR_CALOFFST_0_N40C */
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_0_N40C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_1_N40C */
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_1_N40C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_2_N40C */
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_2_N40C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_3_N40C */
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_3_N40C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_0_125C */
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_0_125C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_1_125C */
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_1_125C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_2_125C */
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_2_125C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_3_125C */
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_3_125C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_0_25C */
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_0_25C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_1_25C */
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_1_25C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_2_25C */
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_2_25C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALOFFST_3_25C */
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_0_Pos 0UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_0_Msk 0x7FUL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_1_Pos 8UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_1_Msk 0x7F00UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_2_Pos 16UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_2_Msk 0x7F0000UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_3_Pos 24UL
#define SFLASH_SAR_CALOFFST_3_25C_OFFSET_4N_3_Msk 0x7F000000UL
/* SFLASH.SAR_CALREFPT */
#define SFLASH_SAR_CALREFPT_DATA32_Pos          0UL
#define SFLASH_SAR_CALREFPT_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.SAR_TEMP_COEF_A */
#define SFLASH_SAR_TEMP_COEF_A_DATA32_Pos       0UL
#define SFLASH_SAR_TEMP_COEF_A_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.SAR_TEMP_COEF_B */
#define SFLASH_SAR_TEMP_COEF_B_DATA32_Pos       0UL
#define SFLASH_SAR_TEMP_COEF_B_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.SAR_TEMP_COEF_C */
#define SFLASH_SAR_TEMP_COEF_C_DATA32_Pos       0UL
#define SFLASH_SAR_TEMP_COEF_C_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.SAR_TEMP_COEF_D */
#define SFLASH_SAR_TEMP_COEF_D_DATA32_Pos       0UL
#define SFLASH_SAR_TEMP_COEF_D_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.SAR_CAL_LIN_TABLE */
#define SFLASH_SAR_CAL_LIN_TABLE_DATA32_Pos     0UL
#define SFLASH_SAR_CAL_LIN_TABLE_DATA32_Msk     0xFFFFFFFFUL
/* SFLASH.SAR_CALGAINC */
#define SFLASH_SAR_CALGAINC_DATA32_Pos          0UL
#define SFLASH_SAR_CALGAINC_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.SAR_CALGAINF */
#define SFLASH_SAR_CALGAINF_DATA32_Pos          0UL
#define SFLASH_SAR_CALGAINF_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.SAR_INFRA_TRIM_TABLE */
#define SFLASH_SAR_INFRA_TRIM_TABLE_DATA32_Pos  0UL
#define SFLASH_SAR_INFRA_TRIM_TABLE_DATA32_Msk  0xFFFFFFFFUL
/* SFLASH.LDO_0P9V_TRIM */
#define SFLASH_LDO_0P9V_TRIM_DATA32_Pos         0UL
#define SFLASH_LDO_0P9V_TRIM_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.LDO_1P0V_TRIM */
#define SFLASH_LDO_1P0V_TRIM_DATA32_Pos         0UL
#define SFLASH_LDO_1P0V_TRIM_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.LDO_1P1V_TRIM */
#define SFLASH_LDO_1P1V_TRIM_DATA32_Pos         0UL
#define SFLASH_LDO_1P1V_TRIM_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.LDO_1P2V_TRIM */
#define SFLASH_LDO_1P2V_TRIM_DATA32_Pos         0UL
#define SFLASH_LDO_1P2V_TRIM_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.PWR_TRIM_WAKE_CTL */
#define SFLASH_PWR_TRIM_WAKE_CTL_WAKE_DELAY_Pos 0UL
#define SFLASH_PWR_TRIM_WAKE_CTL_WAKE_DELAY_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_ULP */
#define SFLASH_CPUSS_TRIM_ROM_CTL_ULP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_ULP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_LP */
#define SFLASH_CPUSS_TRIM_ROM_CTL_LP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_LP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_MF */
#define SFLASH_CPUSS_TRIM_ROM_CTL_MF_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_MF_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_OD */
#define SFLASH_CPUSS_TRIM_ROM_CTL_OD_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_OD_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_ULP */
#define SFLASH_CPUSS_TRIM_RAM_CTL_ULP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_ULP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_LP */
#define SFLASH_CPUSS_TRIM_RAM_CTL_LP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_LP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_MF */
#define SFLASH_CPUSS_TRIM_RAM_CTL_MF_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_MF_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_OD */
#define SFLASH_CPUSS_TRIM_RAM_CTL_OD_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_OD_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_HALF_ULP */
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_ULP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_ULP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_HALF_LP */
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_LP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_LP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_HALF_MF */
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_MF_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_MF_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_ROM_CTL_HALF_OD */
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_OD_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_ROM_CTL_HALF_OD_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_HALF_ULP */
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_ULP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_ULP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_HALF_LP */
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_LP_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_LP_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_HALF_MF */
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_MF_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_MF_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.CPUSS_TRIM_RAM_CTL_HALF_OD */
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_OD_DATA32_Pos 0UL
#define SFLASH_CPUSS_TRIM_RAM_CTL_HALF_OD_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BASIC_TRIMS_SORT_FLAG */
#define SFLASH_BASIC_TRIMS_SORT_FLAG_DATA32_Pos 0UL
#define SFLASH_BASIC_TRIMS_SORT_FLAG_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BASIC_TRIMS_SORT */
#define SFLASH_BASIC_TRIMS_SORT_DATA32_Pos      0UL
#define SFLASH_BASIC_TRIMS_SORT_DATA32_Msk      0xFFFFFFFFUL
/* SFLASH.SFLASH_ROW_COUNTER_IFX */
#define SFLASH_SFLASH_ROW_COUNTER_IFX_DATA32_Pos 0UL
#define SFLASH_SFLASH_ROW_COUNTER_IFX_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BOOTROW_CRC */
#define SFLASH_BOOTROW_CRC_DATA32_Pos           0UL
#define SFLASH_BOOTROW_CRC_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.ICV_ROT_KEY_REVOCATION */
#define SFLASH_ICV_ROT_KEY_REVOCATION_DATA32_Pos 0UL
#define SFLASH_ICV_ROT_KEY_REVOCATION_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.MPN_ROT_KEY_REVOCATION */
#define SFLASH_MPN_ROT_KEY_REVOCATION_DATA32_Pos 0UL
#define SFLASH_MPN_ROT_KEY_REVOCATION_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.PROT_FW_ROT_KEY_REVOCATION */
#define SFLASH_PROT_FW_ROT_KEY_REVOCATION_DATA32_Pos 0UL
#define SFLASH_PROT_FW_ROT_KEY_REVOCATION_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.OEM_ROT_KEY_REVOCATION */
#define SFLASH_OEM_ROT_KEY_REVOCATION_DATA8_Pos 0UL
#define SFLASH_OEM_ROT_KEY_REVOCATION_DATA8_Msk 0xFFUL
/* SFLASH.NV_COUNTER_RAMAPP */
#define SFLASH_NV_COUNTER_RAMAPP_DATA8_Pos      0UL
#define SFLASH_NV_COUNTER_RAMAPP_DATA8_Msk      0xFFUL
/* SFLASH.NV_COUNTER_L1 */
#define SFLASH_NV_COUNTER_L1_DATA8_Pos          0UL
#define SFLASH_NV_COUNTER_L1_DATA8_Msk          0xFFUL
/* SFLASH.NV_COUNTER_L2 */
#define SFLASH_NV_COUNTER_L2_DATA8_Pos          0UL
#define SFLASH_NV_COUNTER_L2_DATA8_Msk          0xFFUL
/* SFLASH.NV_COUNTER_PROT_FW */
#define SFLASH_NV_COUNTER_PROT_FW_DATA32_Pos    0UL
#define SFLASH_NV_COUNTER_PROT_FW_DATA32_Msk    0xFFFFFFFFUL
/* SFLASH.RMA_ATTEMPT_COUNTER */
#define SFLASH_RMA_ATTEMPT_COUNTER_DATA32_Pos   0UL
#define SFLASH_RMA_ATTEMPT_COUNTER_DATA32_Msk   0xFFFFFFFFUL
/* SFLASH.PROV_OEM_COMPLETE */
#define SFLASH_PROV_OEM_COMPLETE_DATA32_Pos     0UL
#define SFLASH_PROV_OEM_COMPLETE_DATA32_Msk     0xFFFFFFFFUL
/* SFLASH.FB_FLAGS */
#define SFLASH_FB_FLAGS_DATA32_Pos              0UL
#define SFLASH_FB_FLAGS_DATA32_Msk              0xFFFFFFFFUL
/* SFLASH.L1_HASH */
#define SFLASH_L1_HASH_DATA8_Pos                0UL
#define SFLASH_L1_HASH_DATA8_Msk                0xFFUL
/* SFLASH.L2_HASH */
#define SFLASH_L2_HASH_DATA8_Pos                0UL
#define SFLASH_L2_HASH_DATA8_Msk                0xFFUL
/* SFLASH.PROT_FW_HASH */
#define SFLASH_PROT_FW_HASH_DATA8_Pos           0UL
#define SFLASH_PROT_FW_HASH_DATA8_Msk           0xFFUL
/* SFLASH.PROT_FW_ENABLED */
#define SFLASH_PROT_FW_ENABLED_DATA8_Pos        0UL
#define SFLASH_PROT_FW_ENABLED_DATA8_Msk        0xFFUL
/* SFLASH.PROT_FW_AUTH_CTL */
#define SFLASH_PROT_FW_AUTH_CTL_DATA8_Pos       0UL
#define SFLASH_PROT_FW_AUTH_CTL_DATA8_Msk       0xFFUL
/* SFLASH.PROT_FW_ROT_KEY_0_HASH */
#define SFLASH_PROT_FW_ROT_KEY_0_HASH_DATA32_Pos 0UL
#define SFLASH_PROT_FW_ROT_KEY_0_HASH_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.PROT_FW_ROT_KEY_1_HASH */
#define SFLASH_PROT_FW_ROT_KEY_1_HASH_DATA32_Pos 0UL
#define SFLASH_PROT_FW_ROT_KEY_1_HASH_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.PROT_FW_ENCRYPTION_KEY */
#define SFLASH_PROT_FW_ENCRYPTION_KEY_DATA32_Pos 0UL
#define SFLASH_PROT_FW_ENCRYPTION_KEY_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.PROT_FW_ADDR */
#define SFLASH_PROT_FW_ADDR_DATA32_Pos          0UL
#define SFLASH_PROT_FW_ADDR_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.PROT_FW_SIZE */
#define SFLASH_PROT_FW_SIZE_DATA32_Pos          0UL
#define SFLASH_PROT_FW_SIZE_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.PROT_FW_RW_ADDR */
#define SFLASH_PROT_FW_RW_ADDR_DATA32_Pos       0UL
#define SFLASH_PROT_FW_RW_ADDR_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.PROT_FW_RW_SIZE */
#define SFLASH_PROT_FW_RW_SIZE_DATA32_Pos       0UL
#define SFLASH_PROT_FW_RW_SIZE_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.PROT_FW_RAM_ADDR */
#define SFLASH_PROT_FW_RAM_ADDR_DATA32_Pos      0UL
#define SFLASH_PROT_FW_RAM_ADDR_DATA32_Msk      0xFFFFFFFFUL
/* SFLASH.PROT_FW_RAM_SIZE */
#define SFLASH_PROT_FW_RAM_SIZE_DATA32_Pos      0UL
#define SFLASH_PROT_FW_RAM_SIZE_DATA32_Msk      0xFFFFFFFFUL
/* SFLASH.PROT_FW_PC_CTL_VALID */
#define SFLASH_PROT_FW_PC_CTL_VALID_DATA32_Pos  0UL
#define SFLASH_PROT_FW_PC_CTL_VALID_DATA32_Msk  0xFFFFFFFFUL
/* SFLASH.PROT_FW_PC1_HANDLER */
#define SFLASH_PROT_FW_PC1_HANDLER_DATA32_Pos   0UL
#define SFLASH_PROT_FW_PC1_HANDLER_DATA32_Msk   0xFFFFFFFFUL
/* SFLASH.PROT_FW_COMPLETE */
#define SFLASH_PROT_FW_COMPLETE_DATA32_Pos      0UL
#define SFLASH_PROT_FW_COMPLETE_DATA32_Msk      0xFFFFFFFFUL
/* SFLASH.IFX_REVOCATION_KEY_HASH */
#define SFLASH_IFX_REVOCATION_KEY_HASH_DATA32_Pos 0UL
#define SFLASH_IFX_REVOCATION_KEY_HASH_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.IFX_ROT_KEY_0_HASH */
#define SFLASH_IFX_ROT_KEY_0_HASH_DATA8_Pos     0UL
#define SFLASH_IFX_ROT_KEY_0_HASH_DATA8_Msk     0xFFUL
/* SFLASH.IFX_ROT_KEY_1_HASH */
#define SFLASH_IFX_ROT_KEY_1_HASH_DATA8_Pos     0UL
#define SFLASH_IFX_ROT_KEY_1_HASH_DATA8_Msk     0xFFUL
/* SFLASH.ACCESS_RESTRICT */
#define SFLASH_ACCESS_RESTRICT_DATA32_Pos       0UL
#define SFLASH_ACCESS_RESTRICT_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.ACCESS_RESTRICT_2 */
#define SFLASH_ACCESS_RESTRICT_2_DATA32_Pos     0UL
#define SFLASH_ACCESS_RESTRICT_2_DATA32_Msk     0xFFFFFFFFUL
/* SFLASH.LISTEN_WINDOW */
#define SFLASH_LISTEN_WINDOW_DATA32_Pos         0UL
#define SFLASH_LISTEN_WINDOW_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.BOOT_CFG_ID */
#define SFLASH_BOOT_CFG_ID_DATA32_Pos           0UL
#define SFLASH_BOOT_CFG_ID_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.BOOT_BANK_CTR_ADDR */
#define SFLASH_BOOT_BANK_CTR_ADDR_DATA8_Pos     0UL
#define SFLASH_BOOT_BANK_CTR_ADDR_DATA8_Msk     0xFFUL
/* SFLASH.BOOT_FAST_AUTH */
#define SFLASH_BOOT_FAST_AUTH_DATA8_Pos         0UL
#define SFLASH_BOOT_FAST_AUTH_DATA8_Msk         0xFFUL
/* SFLASH.BOOT_AUTH_L2 */
#define SFLASH_BOOT_AUTH_L2_DATA8_Pos           0UL
#define SFLASH_BOOT_AUTH_L2_DATA8_Msk           0xFFUL
/* SFLASH.BOOT_MOVE_APP */
#define SFLASH_BOOT_MOVE_APP_DATA8_Pos          0UL
#define SFLASH_BOOT_MOVE_APP_DATA8_Msk          0xFFUL
/* SFLASH.BOOT_APP_LAYOUT_0_ADDR */
#define SFLASH_BOOT_APP_LAYOUT_0_ADDR_DATA32_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_0_ADDR_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BOOT_APP_LAYOUT_0_SIZE */
#define SFLASH_BOOT_APP_LAYOUT_0_SIZE_DATA32_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_0_SIZE_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BOOT_APP_LAYOUT_1_ADDR */
#define SFLASH_BOOT_APP_LAYOUT_1_ADDR_DATA32_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_1_ADDR_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BOOT_APP_LAYOUT_1_SIZE */
#define SFLASH_BOOT_APP_LAYOUT_1_SIZE_DATA8_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_1_SIZE_DATA8_Msk 0xFFUL
/* SFLASH.BOOT_APP_LAYOUT_2_ADDR */
#define SFLASH_BOOT_APP_LAYOUT_2_ADDR_DATA32_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_2_ADDR_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.BOOT_APP_LAYOUT_2_SIZE */
#define SFLASH_BOOT_APP_LAYOUT_2_SIZE_DATA8_Pos 0UL
#define SFLASH_BOOT_APP_LAYOUT_2_SIZE_DATA8_Msk 0xFFUL
/* SFLASH.OEM_ROT_KEY_0_HASH */
#define SFLASH_OEM_ROT_KEY_0_HASH_DATA8_Pos     0UL
#define SFLASH_OEM_ROT_KEY_0_HASH_DATA8_Msk     0xFFUL
/* SFLASH.OEM_ROT_KEY_1_HASH */
#define SFLASH_OEM_ROT_KEY_1_HASH_DATA8_Pos     0UL
#define SFLASH_OEM_ROT_KEY_1_HASH_DATA8_Msk     0xFFUL
/* SFLASH.BOOT_OD_CLK */
#define SFLASH_BOOT_OD_CLK_DATA32_Pos           0UL
#define SFLASH_BOOT_OD_CLK_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.PC_CTL_VALID */
#define SFLASH_PC_CTL_VALID_DATA32_Pos          0UL
#define SFLASH_PC_CTL_VALID_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.PC1_HANDLER */
#define SFLASH_PC1_HANDLER_DATA32_Pos           0UL
#define SFLASH_PC1_HANDLER_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.PC2_HANDLER */
#define SFLASH_PC2_HANDLER_DATA32_Pos           0UL
#define SFLASH_PC2_HANDLER_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.PC3_HANDLER */
#define SFLASH_PC3_HANDLER_DATA32_Pos           0UL
#define SFLASH_PC3_HANDLER_DATA32_Msk           0xFFFFFFFFUL
/* SFLASH.DFU_ENABLE */
#define SFLASH_DFU_ENABLE_DATA32_Pos            0UL
#define SFLASH_DFU_ENABLE_DATA32_Msk            0xFFFFFFFFUL
/* SFLASH.DFU_L1_UPDATE */
#define SFLASH_DFU_L1_UPDATE_DATA32_Pos         0UL
#define SFLASH_DFU_L1_UPDATE_DATA32_Msk         0xFFFFFFFFUL
/* SFLASH.N_RAM_MPC */
#define SFLASH_N_RAM_MPC_DATA8_Pos              0UL
#define SFLASH_N_RAM_MPC_DATA8_Msk              0xFFUL
/* SFLASH.N_FLASH_MPC */
#define SFLASH_N_FLASH_MPC_DATA8_Pos            0UL
#define SFLASH_N_FLASH_MPC_DATA8_Msk            0xFFUL
/* SFLASH.MPC_STRUCT */
#define SFLASH_MPC_STRUCT_DATA32_Pos            0UL
#define SFLASH_MPC_STRUCT_DATA32_Msk            0xFFFFFFFFUL
/* SFLASH.FLASH_BOOT_OBJECT_SIZE */
#define SFLASH_FLASH_BOOT_OBJECT_SIZE_DATA32_Pos 0UL
#define SFLASH_FLASH_BOOT_OBJECT_SIZE_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.FLASH_BOOT_VERSION_HIGH */
#define SFLASH_FLASH_BOOT_VERSION_HIGH_DATA32_Pos 0UL
#define SFLASH_FLASH_BOOT_VERSION_HIGH_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.FLASH_BOOT_VERSION_LOW */
#define SFLASH_FLASH_BOOT_VERSION_LOW_DATA32_Pos 0UL
#define SFLASH_FLASH_BOOT_VERSION_LOW_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.FB_RESET_HANDLER_ADDR */
#define SFLASH_FB_RESET_HANDLER_ADDR_DATA32_Pos 0UL
#define SFLASH_FB_RESET_HANDLER_ADDR_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.FB_FUNC_LIST */
#define SFLASH_FB_FUNC_LIST_DATA32_Pos          0UL
#define SFLASH_FB_FUNC_LIST_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.FLASH_BOOT_CODE */
#define SFLASH_FLASH_BOOT_CODE_DATA32_Pos       0UL
#define SFLASH_FLASH_BOOT_CODE_DATA32_Msk       0xFFFFFFFFUL
/* SFLASH.SFLASH_ROW_COUNTER_HUK */
#define SFLASH_SFLASH_ROW_COUNTER_HUK_DATA32_Pos 0UL
#define SFLASH_SFLASH_ROW_COUNTER_HUK_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.HUK */
#define SFLASH_HUK_DATA32_Pos                   0UL
#define SFLASH_HUK_DATA32_Msk                   0xFFFFFFFFUL
/* SFLASH.INITIAL_ATTESTATION_KEY */
#define SFLASH_INITIAL_ATTESTATION_KEY_DATA32_Pos 0UL
#define SFLASH_INITIAL_ATTESTATION_KEY_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.OEM_RAW_DATA */
#define SFLASH_OEM_RAW_DATA_DATA32_Pos          0UL
#define SFLASH_OEM_RAW_DATA_DATA32_Msk          0xFFFFFFFFUL
/* SFLASH.SFLASH_ROW_COUNTER_MPN */
#define SFLASH_SFLASH_ROW_COUNTER_MPN_DATA32_Pos 0UL
#define SFLASH_SFLASH_ROW_COUNTER_MPN_DATA32_Msk 0xFFFFFFFFUL
/* SFLASH.MPN_KEY */
#define SFLASH_MPN_KEY_DATA8_Pos                0UL
#define SFLASH_MPN_KEY_DATA8_Msk                0xFFUL
/* SFLASH.MPN_ROT_KEY_0_HASH */
#define SFLASH_MPN_ROT_KEY_0_HASH_DATA8_Pos     0UL
#define SFLASH_MPN_ROT_KEY_0_HASH_DATA8_Msk     0xFFUL
/* SFLASH.MPN_ROT_KEY_1_HASH */
#define SFLASH_MPN_ROT_KEY_1_HASH_DATA8_Pos     0UL
#define SFLASH_MPN_ROT_KEY_1_HASH_DATA8_Msk     0xFFUL
/* SFLASH.SFLASH_ROW_COUNTER_BACKUP */
#define SFLASH_SFLASH_ROW_COUNTER_BACKUP_DATA32_Pos 0UL
#define SFLASH_SFLASH_ROW_COUNTER_BACKUP_DATA32_Msk 0xFFFFFFFFUL


#endif /* _CYIP_SFLASH_PSC3_H_ */


/* [] END OF FILE */
