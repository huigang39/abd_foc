#include "canfd_port.h"
#include "board_peripherals.h"
#include "platform.h"
#include "hpm_clock_drv.h"
#include "hpm_iomux.h"
#include "hpm_mcan_drv.h"
#include "hpm_ppor_drv.h"
#include "hpm_soc.h"
#include <string.h>

__attribute__((section(".ahb_sram"),
               aligned(4))) static uint32_t s_mcan0_message_ram[MCAN_MSG_BUF_SIZE_IN_WORDS];

static bool s_ready;
static uint32_t s_last_busoff_recovery_us;

static uint8_t length_to_dlc(uint8_t length, uint8_t *padded_len) {
    static const uint8_t dlc_sizes[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};
    for (uint8_t dlc = 0; dlc < 16u; ++dlc) {
        if (dlc_sizes[dlc] >= length) {
            if (padded_len)
                *padded_len = dlc_sizes[dlc];
            return dlc;
        }
    }
    if (padded_len)
        *padded_len = 64u;
    return 15u;
}

bool canfd_port_init(uint32_t nominal_bps, uint32_t data_bps) {
    s_ready = false;
    if (nominal_bps == 0u)
        nominal_bps = 1000000u;
    if (data_bps == 0u)
        data_bps = 4000000u;

    HPM_IOC->PAD[IOC_PAD_PB01].FUNC_CTL = IOC_PB01_FUNC_CTL_MCAN0_RXD;
    HPM_IOC->PAD[IOC_PAD_PB00].FUNC_CTL = IOC_PB00_FUNC_CTL_MCAN0_TXD;
    HPM_IOC->PAD[IOC_PAD_PB02].FUNC_CTL = IOC_PB02_FUNC_CTL_MCAN0_STBY;

    clock_set_source_divider(clock_can0, clk_src_pll1_clk0, 5u);
    clock_add_to_group(clock_can0, 0u);
    const uint32_t clock_hz = clock_get_frequency(clock_can0);

    uint16_t base_prescaler = 2u;
    if (clock_hz == 40000000u) {
        base_prescaler = 1u;
    } else if (clock_hz == 80000000u) {
        base_prescaler = 2u;
    } else {
        return false;
    }

    const mcan_msg_buf_attr_t ram = {
        .ram_base = (uint32_t)(uintptr_t)s_mcan0_message_ram,
        .ram_size = sizeof(s_mcan0_message_ram),
    };
    if (mcan_set_msg_buf_attr(HPM_MCAN0, &ram) != status_success)
        return false;

    mcan_config_t cfg;
    mcan_get_default_config(HPM_MCAN0, &cfg);
    mcan_get_default_ram_config(HPM_MCAN0, &cfg.ram_config, true);

    cfg.use_lowlevel_timing_setting = true;
    uint16_t nom_div;
    if (nominal_bps == 500000u)
        nom_div = 2u;
    else if (nominal_bps == 1000000u)
        nom_div = 1u;
    else
        return false;
    cfg.can_timing.prescaler = base_prescaler * nom_div;
    cfg.can_timing.num_seg1 = 29u;
    cfg.can_timing.num_seg2 = 10u;
    cfg.can_timing.num_sjw = 2u;

    cfg.canfd_timing.prescaler = base_prescaler;
    switch (data_bps) {
    case 1000000u:
        cfg.canfd_timing.num_seg1 = 29u;
        cfg.canfd_timing.num_seg2 = 10u;
        break;
    case 2000000u:
        cfg.canfd_timing.num_seg1 = 14u;
        cfg.canfd_timing.num_seg2 = 5u;
        break;
    case 4000000u:
        cfg.canfd_timing.num_seg1 = 7u;
        cfg.canfd_timing.num_seg2 = 2u;
        break;
    case 5000000u:
        cfg.canfd_timing.num_seg1 = 5u;
        cfg.canfd_timing.num_seg2 = 2u;
        break;
    default:
        return false;
    }
    cfg.canfd_timing.num_sjw = 2u;
    cfg.enable_canfd = true;
    cfg.mode = mcan_mode_normal;

    const bool use_tdc = data_bps >= 4000000u;
    cfg.enable_tdc = use_tdc;
    cfg.canfd_timing.enable_tdc = use_tdc;
    if (use_tdc) {
        cfg.tdc_config.ssp_offset =
            (uint8_t)((1u + cfg.canfd_timing.num_seg1) * cfg.canfd_timing.prescaler);
        cfg.tdc_config.filter_window_length = cfg.tdc_config.ssp_offset;
    }

    cfg.all_filters_config.std_id_filter_list.filter_elem_list = NULL;
    cfg.all_filters_config.std_id_filter_list.mcan_filter_elem_count = 0u;
    cfg.all_filters_config.ext_id_filter_list.filter_elem_list = NULL;
    cfg.all_filters_config.ext_id_filter_list.mcan_filter_elem_count = 0u;
    cfg.all_filters_config.global_filter_config.accept_non_matching_std_frame_option =
        MCAN_ACCEPT_NON_MATCHING_FRAME_OPTION_IN_RXFIFO0;
    cfg.all_filters_config.global_filter_config.accept_non_matching_ext_frame_option =
        MCAN_ACCEPT_NON_MATCHING_FRAME_OPTION_REJECT;
    cfg.all_filters_config.global_filter_config.reject_remote_std_frame = true;
    cfg.all_filters_config.global_filter_config.reject_remote_ext_frame = true;
    cfg.interrupt_mask = 0u;
    cfg.txbuf_trans_interrupt_mask = 0u;
    cfg.txbuf_cancel_finish_interrupt_mask = 0u;

    if (mcan_init(HPM_MCAN0, &cfg, clock_hz) != status_success)
        return false;

    s_ready = true;
    return true;
}

bool canfd_port_poll_rx(CanFdRawFrame *out_frame) {
    if (!s_ready || !out_frame)
        return false;
    for (uint32_t fifo = 0u; fifo < 2u; ++fifo) {
        while (mcan_get_rxfifo_fill_level(HPM_MCAN0, fifo) > 0u) {
            mcan_rx_message_t raw;
            if (mcan_read_rxfifo(HPM_MCAN0, fifo, &raw) != status_success)
                break;
            if (raw.use_ext_id || raw.rtr)
                continue;
            memset(out_frame, 0, sizeof(*out_frame));
            out_frame->id = (uint16_t)(raw.std_id & 0x7FFu);
            out_frame->fd = raw.canfd_frame != 0u;
            out_frame->brs = raw.bitrate_switch != 0u;
            uint8_t msg_len = raw.canfd_frame ? mcan_get_message_size_from_dlc(raw.dlc)
                                              : (raw.dlc > 8u ? 8u : raw.dlc);
            if (msg_len > 64u)
                msg_len = 64u;
            out_frame->length = msg_len;
            if (msg_len > 0u)
                memcpy(out_frame->data, raw.data_8, msg_len);
            return true;
        }
    }
    return false;
}

bool canfd_port_send(uint16_t std_id, const uint8_t *data, uint8_t length, bool brs) {
    if (!s_ready || std_id > 0x7FFu || length > 64u)
        return false;
    if (mcan_is_in_busoff_state(HPM_MCAN0))
        return false;

    uint8_t padded_len = 0u;
    const uint8_t dlc = length_to_dlc(length, &padded_len);

    mcan_tx_frame_t tx;
    memset(&tx, 0, sizeof(tx));
    tx.std_id = std_id;
    tx.dlc = dlc;
    tx.canfd_frame = 1u;
    tx.bitrate_switch = brs ? 1u : 0u;
    if (length > 0u && data)
        memcpy(tx.data_8, data, length);

    uint32_t fifo_idx = 0u;
    if (mcan_transmit_via_txfifo_nonblocking(HPM_MCAN0, &tx, &fifo_idx) == status_success)
        return true;

    if (!mcan_is_transmit_request_pending(HPM_MCAN0, 0u)) {
        return mcan_transmit_via_txbuf_nonblocking(HPM_MCAN0, 0u, &tx) == status_success;
    }
    return false;
}

void canfd_port_service_busoff(uint32_t now_us) {
    if (!s_ready)
        return;
    if (mcan_is_in_busoff_state(HPM_MCAN0)) {
        if ((uint32_t)(now_us - s_last_busoff_recovery_us) >= 100000u) {
            s_last_busoff_recovery_us = now_us;
            HPM_MCAN0->TXBCR = 0xFFFFFFFFu;
            mcan_enter_normal_mode(HPM_MCAN0);
        }
    }
}

void canfd_port_software_reboot(void) {
    board_gate_off();
    ppor_reset_mask_set_source_enable(HPM_PPOR, ppor_reset_software);
    ppor_sw_reset(HPM_PPOR, 24u);
    for (;;) {
    }
}

uint32_t canfd_port_uid(uint8_t output[16]) {
    return platform_uid(output);
}
