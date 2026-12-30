#include "byte_order.h"
#include "canfd_port.h"
#include "canfd_transport.h"
#include "checksum.h"
#include "ethercat_bridge.h"
#include "ethercat_pdo.h"
#include "float16.h"
#include "host.h"
#include "shared_memory_transport.h"
#include <assert.h>
#include <math.h>
#include <string.h>

static CanFdRawFrame incoming;

bool canfd_port_init(uint32_t nominal, uint32_t data) {
    (void)nominal;
    (void)data;
    return true;
}

void canfd_port_service_busoff(uint32_t now_us) {
    (void)now_us;
}

void canfd_port_software_reboot(void) {
    assert(false);
}

uint32_t canfd_port_uid(uint8_t output[16]) {
    memset(output, 0, 16u);
    return 0u;
}

bool canfd_port_poll_rx(CanFdRawFrame *frame) {
    if (!incoming.length)
        return false;
    *frame = incoming;
    incoming.length = 0;
    return true;
}

bool canfd_port_send(uint16_t id, const uint8_t *bytes, uint8_t length, bool brs) {
    (void)id;
    (void)bytes;
    (void)length;
    (void)brs;
    return true;
}

void firmware_build_identity(uint8_t output[32]) {
    memset(output, 0x5a, 32);
}

void sdo_mailbox_init(SdoService *sdo, volatile SdoMailbox *mailbox) {
    (void)sdo;
    (void)mailbox;
}

void host_feedback(HostState *state,
                   volatile HostMailbox *mailbox,
                   const DriveFrame *frame,
                   const DriveConfig *config,
                   const DriveOutput *output) {
    (void)state;
    (void)mailbox;
    (void)frame;
    (void)config;
    (void)output;
}

static DriveConfig sample_config(void) {
    return (DriveConfig){
        .supported_modes = CONTROL_MODE_ALL,
        .pd_enabled = true,
        .pd_kp = 2.0f,
        .pd_kd = 0.2f,
        .velocity = {.kp = 5.0f,
                     .ki = 10.0f,
                     .kd = 0.0f,
                     .output_limit = 20.0f,
                     .velocity_limit_rad_s = 50.0f},
        .position = {.kp = 15.0f, .ki = 0.0f, .kd = 0.0f},
        .torque = {.sensor_enabled = true,
                   .controller = {.configured = true,
                                  .enabled = true,
                                  .kt = 1.0f,
                                  .ks = 0.005f,
                                  .kv = 20.0f,
                                  .limit_nm = 50.0f,
                                  .measurement_cutoff_hz = 200.0f,
                                  .rate_cutoff_hz = 100.0f}},
        .sample_period_us = 50u,
        .current_divider = 1u,
        .current = {.kp_d = 1.0f,
                    .kp_q = 1.0f,
                    .ki = 10.0f,
                    .current_limit_a = 10.0f,
                    .resistance_ohm = 0.5f,
                    .inductance_d_h = 0.0004f,
                    .inductance_q_h = 0.0004f,
                    .flux_wb = 0.01f},
    };
}

static void test_ethercat_bridge_and_mailbox_pdo_tuning(void) {
    DriveConfig limits = sample_config();
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 9, .sequence = 1u};
    ethercat_publish_command(&mailbox, 77u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && host.owner == 77u);

    EthercatCommand tune = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 9,
        .sequence = 2u,
        .kp = 9.5f,
        .kd = 0.45f,
        .velocity_kp = 12.25f,
        .velocity_ki = 24.5f,
        .position_kp = 33.0f,
        .torque_kt = 3.25f,
        .torque_ks = 0.012f,
        .torque_kv = 42.0f,
        .tuning_mask = HOST_TUNING_VELOCITY_KP | HOST_TUNING_VELOCITY_KI | HOST_TUNING_POSITION_KP |
                       HOST_TUNING_TORQUE_KT | HOST_TUNING_TORQUE_KS | HOST_TUNING_TORQUE_KV,
    };
    ethercat_publish_command(&mailbox, 77u, &tune, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &drive.config, &prev);
    assert(cmd.valid && host.pdo_tuning_mask == tune.tuning_mask);
    host_tuning(&host, &drive, &limits);
    assert(host.pdo_tuning_mask == 0u);
    assert(drive.config.pd_kp == 2.0f && drive.config.pd_kd == 0.2f);
    assert(drive.config.velocity.kp == 12.25f && drive.config.velocity.ki == 24.5f);
    assert(drive.config.position.kp == 33.0f);
    assert(drive.config.torque.controller.kt == 3.25f);
    assert(fabsf(drive.config.torque.controller.ks - 0.012f) < 1e-6f);
    assert(drive.config.torque.controller.kv == 42.0f);

    EthercatCommand bad = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 9,
        .sequence = 3u,
        .kp = 88.0f,
        .torque_ks = 150.0f,
        .tuning_mask = HOST_TUNING_PD_KP | HOST_TUNING_TORQUE_KS,
    };
    ethercat_publish_command(&mailbox, 77u, &bad, 1u);
    cmd = host_command(&host, &mailbox, 3000u, &drive.config, &prev);
    assert(cmd.valid);
    host_tuning(&host, &drive, &limits);
    assert(drive.config.pd_kp == 2.0f);
    assert(fabsf(drive.config.torque.controller.ks - 0.012f) < 1e-6f);

    EthercatCommand pd = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = -128,
        .sequence = 4u,
        .kp = 45.0f,
        .kd = 1.5f,
        .tuning_mask = HOST_TUNING_PD_KP | HOST_TUNING_PD_KD,
    };
    ethercat_publish_command(&mailbox, 77u, &pd, 1u);
    cmd = host_command(&host, &mailbox, 4000u, &drive.config, &prev);
    assert(cmd.valid);
    host_tuning(&host, &drive, &limits);
    assert(drive.config.pd_kp == 45.0f && drive.config.pd_kd == 1.5f);

    ethercat_publish_command(&mailbox, 77u, NULL, 0u);
    cmd = host_command(&host, &mailbox, 5000u, &drive.config, &prev);
    assert(!cmd.valid && !host.owner);
    assert(drive.config.velocity.kp == 12.25f && drive.config.pd_kp == 45.0f);
}

static void test_canfd_tuning_frame_updates_ram_directly(void) {
    DriveConfig limits = sample_config();
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    CanFdTransport state;
    canfd_transport_init(&state, NULL, 3, 1000000u, 4000000u);

    incoming = (CanFdRawFrame){.id = 0x203, .length = 24, .data = {1, 0, 0, 0, 0, 0, 9, 0}};
    canfd_transport_poll(&state, NULL, &drive.config, 1000u);
    DriveCommand cmd = host_command(&state.host, &state.mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && state.host.owner == CANFD_SESSION_MAGIC);

    incoming = (CanFdRawFrame){.id = 0x243, .length = 48};
    const uint32_t mask = HOST_TUNING_VELOCITY_KP | HOST_TUNING_TORQUE_KV;
    byte_order_write_u32_le(incoming.data + 0u, mask);
    uint32_t bits = 0u;
    float vkp = 18.75f, tkv = 55.5f;
    memcpy(&bits, &vkp, sizeof(bits));
    byte_order_write_u32_le(incoming.data + 4u + 2u * 4u, bits);
    memcpy(&bits, &tkv, sizeof(bits));
    byte_order_write_u32_le(incoming.data + 4u + 7u * 4u, bits);
    canfd_transport_poll(&state, NULL, &drive.config, 2000u);
    assert(state.host.pdo_tuning_mask == mask);
    host_tuning(&state.host, &drive, &limits);
    assert(state.host.pdo_tuning_mask == 0u);
    assert(drive.config.velocity.kp == 18.75f);
    assert(drive.config.velocity.ki == 10.0f);
    assert(drive.config.torque.controller.kv == 55.5f);
    assert(drive.config.torque.controller.kt == 1.0f);
}

static void test_pdo_torque_loop_bits_rejected(void) {
    DriveConfig limits = sample_config();
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host;
    volatile HostMailbox mailbox;
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 9, .sequence = 1u};
    ethercat_publish_command(&mailbox, 88u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && drive.config.torque.controller.enabled);

    EthercatCommand bad_mask_low = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 9,
        .sequence = 2u,
        .tuning_mask = 1u << 9,
    };
    ethercat_publish_command(&mailbox, 88u, &bad_mask_low, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &drive.config, &prev);
    assert(!cmd.valid && host.command_bad);

    EthercatCommand bad_mask_high = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 9,
        .sequence = 3u,
        .tuning_mask = 1u << 10,
    };
    ethercat_publish_command(&mailbox, 88u, &bad_mask_high, 1u);
    cmd = host_command(&host, &mailbox, 3000u, &drive.config, &prev);
    assert(!cmd.valid && host.command_bad);
}

static void test_pdo_torque_limit_via_ethercat_and_canfd(void) {
    DriveConfig limits = sample_config();
    limits.torque_calibration =
        (TorqueCalibration){.count = 1, .current_a = {1.0f}, .torque_nm = {2.0f}};
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 10, .sequence = 1u};
    ethercat_publish_command(&mailbox, 99u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && host.owner == 99u);

    EthercatCommand set_lim = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 10,
        .sequence = 2u,
        .torque_limit = 12.5f,
        .tuning_mask = HOST_TUNING_TORQUE_LIMIT,
    };
    ethercat_publish_command(&mailbox, 99u, &set_lim, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &drive.config, &prev);
    assert(cmd.valid && host.pdo_tuning_mask == HOST_TUNING_TORQUE_LIMIT);
    host_tuning(&host, &drive, &limits);
    assert(fabsf(drive.config.torque.controller.limit_nm - 12.5f) < 1e-6f);

    EthercatCommand bad_lim = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 10,
        .sequence = 3u,
        .torque_kt = 4.0f,
        .torque_limit = -2.0f,
        .tuning_mask = HOST_TUNING_TORQUE_KT | HOST_TUNING_TORQUE_LIMIT,
    };
    ethercat_publish_command(&mailbox, 99u, &bad_lim, 1u);
    cmd = host_command(&host, &mailbox, 3000u, &drive.config, &prev);
    assert(cmd.valid);
    host_tuning(&host, &drive, &limits);
    assert(drive.config.torque.controller.kt == 1.0f);
    assert(fabsf(drive.config.torque.controller.limit_nm - 12.5f) < 1e-6f);

    EthercatCommand stray_lim = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 10,
        .sequence = 4u,
        .torque_kt = 2.0f,
        .torque_limit = 9.0f,
        .tuning_mask = HOST_TUNING_TORQUE_KT,
    };
    ethercat_publish_command(&mailbox, 99u, &stray_lim, 1u);
    cmd = host_command(&host, &mailbox, 4000u, &drive.config, &prev);
    assert(!cmd.valid && host.command_bad);

    DriveConfig open_limits = limits;
    open_limits.torque.controller.configured = false;
    open_limits.torque.controller.enabled = false;
    DriveState open_drive = {.configured = true, .config = open_limits};
    CanFdTransport canfd;
    canfd_transport_init(&canfd, NULL, 5, 1000000u, 4000000u);
    incoming = (CanFdRawFrame){.id = 0x205, .length = 24, .data = {1, 0, 0, 0, 0, 0, 10, 0}};
    canfd_transport_poll(&canfd, NULL, &open_drive.config, 1000u);
    cmd = host_command(&canfd.host, &canfd.mailbox, 1000u, &open_drive.config, &prev);
    assert(cmd.valid);

    incoming = (CanFdRawFrame){.id = 0x245, .length = 36};
    byte_order_write_u32_le(incoming.data, HOST_TUNING_TORQUE_LIMIT);
    canfd_transport_poll(&canfd, NULL, &open_drive.config, 1500u);
    assert(canfd.host.pdo_tuning_mask == 0u);

    incoming = (CanFdRawFrame){.id = 0x245, .length = 48};
    byte_order_write_u32_le(incoming.data, HOST_TUNING_TORQUE_LIMIT);
    uint32_t bits = 0u;
    float lim = 8.75f;
    memcpy(&bits, &lim, sizeof(bits));
    byte_order_write_u32_le(incoming.data + 36u, bits);
    canfd_transport_poll(&canfd, NULL, &open_drive.config, 2000u);
    assert(canfd.host.pdo_tuning_mask == HOST_TUNING_TORQUE_LIMIT);
    host_tuning(&canfd.host, &open_drive, &open_limits);
    assert(fabsf(open_drive.config.torque.controller.limit_nm - 8.75f) < 1e-6f);
}

static void test_pdo_torque_default_off_allows_runtime_tuning(void) {
    DriveConfig limits = sample_config();
    limits.torque.controller.configured = true;
    limits.torque.controller.enabled = false;
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 10, .sequence = 1u};
    ethercat_publish_command(&mailbox, 66u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && !drive.config.torque.controller.enabled);

    EthercatCommand tune_kt = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 10,
        .sequence = 2u,
        .torque_kt = 2.5f,
        .tuning_mask = HOST_TUNING_TORQUE_KT,
    };
    ethercat_publish_command(&mailbox, 66u, &tune_kt, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &drive.config, &prev);
    assert(cmd.valid);
    host_tuning(&host, &drive, &limits);
    assert(!drive.config.torque.controller.enabled);
    assert(fabsf(drive.config.torque.controller.kt - 2.5f) < 1e-6f);
}

static void test_sdo_sensorless_config_drives_command(void) {
    DriveConfig limits = sample_config();
    limits.sensorless.source = 1u;
    limits.sensorless.startup = 0u;
    limits.fault_enabled_mask = FAULT_SENSORLESS_CONTROL;
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {
        .offset_ready = true, .alignment_ready = false, .faults = FAULT_ELECTRICAL_OFFSET};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 9, .sequence = 1u};
    ethercat_publish_command(&mailbox, 55u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && !cmd.sensorless && !cmd.enable);

    drive.config.angle_source = ANGLE_SENSORLESS;
    const uint16_t enable_seq[] = {6u, 7u, 15u};
    for (unsigned i = 0u; i < 3u; ++i) {
        EthercatCommand step = {.controlword = enable_seq[i], .mode = 9, .sequence = 2u + i};
        ethercat_publish_command(&mailbox, 55u, &step, 1u);
        cmd = host_command(&host, &mailbox, 2000u + i * 1000u, &drive.config, &prev);
    }
    assert(cmd.valid && cmd.sensorless && cmd.enable);

    EthercatCommand en_cst_forced = {.controlword = 15u, .mode = 10, .sequence = 5u};
    ethercat_publish_command(&mailbox, 55u, &en_cst_forced, 1u);
    cmd = host_command(&host, &mailbox, 5000u, &drive.config, &prev);
    assert(cmd.valid && cmd.sensorless && cmd.enable);

    EthercatCommand en_hm = {.controlword = 15u, .mode = 6, .sequence = 6u};
    ethercat_publish_command(&mailbox, 55u, &en_hm, 1u);
    cmd = host_command(&host, &mailbox, 6000u, &drive.config, &prev);
    assert(cmd.valid && !cmd.sensorless);

    drive.config.sensorless.startup = 1u;
    for (unsigned i = 0u; i < 3u; ++i) {
        EthercatCommand step = {.controlword = enable_seq[i], .mode = 10, .sequence = 7u + i};
        ethercat_publish_command(&mailbox, 55u, &step, 1u);
        cmd = host_command(&host, &mailbox, 7000u + i * 1000u, &drive.config, &prev);
    }
    assert(cmd.valid && cmd.sensorless && cmd.enable);
}

static void test_host_idle_vs_active_timeout_and_poll_grace(void) {
    DriveConfig cfg = sample_config();
    cfg.command_timeout_us = 100000u;
    cfg.task_period_us[TASK_COMMUNICATION] = 1000u;
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 9, .sequence = 1u};
    ethercat_publish_command(&mailbox, 42u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &cfg, &prev);
    assert(cmd.valid && host.owner == 42u && !cmd.enable);

    cmd = host_command(&host, &mailbox, 250000u, &cfg, &prev);
    assert(cmd.valid && host.owner == 42u && !host.timed_out);

    cmd = host_command(&host, &mailbox, 1002000u, &cfg, &prev);
    assert(!cmd.valid && !host.owner && host.timed_out && !cmd.enable && !cmd.calibrate);

    ethercat_publish_command(&mailbox, 43u, &claim, 1u);
    cmd = host_command(&host, &mailbox, 1100000u, &cfg, &prev);
    assert(cmd.valid && host.owner == 43u);
    const uint16_t seq[3] = {6u, 7u, 15u};
    for (unsigned i = 0u; i < 3u; ++i) {
        EthercatCommand step = {.controlword = seq[i], .mode = 9, .sequence = 2u + i};
        ethercat_publish_command(&mailbox, 43u, &step, 1u);
        cmd = host_command(&host, &mailbox, 1101000u + i * 1000u, &cfg, &prev);
    }
    assert(cmd.valid && cmd.enable && host.enable_requested);

    EthercatCommand keep = {.controlword = 15u, .mode = 9, .sequence = 10u};
    ethercat_publish_command(&mailbox, 43u, &keep, 1u);
    cmd = host_command(&host, &mailbox, 1203500u, &cfg, &prev);
    assert(cmd.valid && cmd.enable && host.owner == 43u && !host.command_bad);

    ethercat_publish_command(&mailbox, 43u, &keep, 1u);
    mailbox.reserved ^= 1u;
    cmd = host_command(&host, &mailbox, 1304000u, &cfg, &prev);
    assert(!cmd.valid && cmd.enable && !host.owner && host.timed_out);
}

static void test_pdo_velocity_tuning_allowed_during_calibration(void) {
    DriveConfig limits = sample_config();
    DriveState drive = {.configured = true, .calibrating = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true, .calibrating = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 9, .sequence = 1u};
    ethercat_publish_command(&mailbox, 71u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && host.owner == 71u);

    EthercatCommand tune = {
        .controlword = (uint16_t)(6u | HOST_CONTROLWORD_TUNING_WRITE),
        .mode = 9,
        .sequence = 2u,
        .velocity_kp = 8.5f,
        .velocity_ki = 16.25f,
        .tuning_mask = HOST_TUNING_VELOCITY_KP | HOST_TUNING_VELOCITY_KI,
    };
    ethercat_publish_command(&mailbox, 71u, &tune, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &drive.config, &prev);
    assert(cmd.valid && host.pdo_tuning_mask == tune.tuning_mask);
    host_tuning(&host, &drive, &limits);
    assert(host.pdo_tuning_mask == 0u);
    assert(drive.config.velocity.kp == 8.5f && drive.config.velocity.ki == 16.25f);
}

static void test_cst_d_axis_current_command(void) {
    DriveConfig cfg = {0};
    cfg.supported_modes = CONTROL_MODE_BIT(CONTROL_MODE_CST) | CONTROL_MODE_BIT(CONTROL_MODE_CSV) |
                          CONTROL_MODE_BIT(CONTROL_MODE_HM);
    cfg.current.current_limit_a = 10.0f;
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    EthercatCommand claim = {.controlword = 0u, .mode = 10, .sequence = 1u};
    ethercat_publish_command(&mailbox, 88u, &claim, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 1000u, &cfg, &prev);
    assert(cmd.valid && cmd.id_a == 0.0f);

    EthercatCommand d_cmd = {
        .controlword = 15u, .mode = 10, .sequence = 2u, .effort = 0.0f, .reserved_current = 2.5f};
    ethercat_publish_command(&mailbox, 88u, &d_cmd, 1u);
    cmd = host_command(&host, &mailbox, 2000u, &cfg, &prev);
    assert(cmd.valid && cmd.id_a == 2.5f && cmd.iq_a == 0.0f);

    EthercatCommand over_limit = {
        .controlword = 15u, .mode = 10, .sequence = 3u, .effort = 0.0f, .reserved_current = 12.0f};
    ethercat_publish_command(&mailbox, 88u, &over_limit, 1u);
    cmd = host_command(&host, &mailbox, 3000u, &cfg, &prev);
    assert(cmd.valid && !host.command_bad && fabsf(cmd.id_a - 10.0f) < 1e-6f);

    EthercatCommand csv_d_cmd = {
        .controlword = 15u, .mode = 9, .sequence = 4u, .velocity = 1.5f, .reserved_current = -3.5f};
    ethercat_publish_command(&mailbox, 88u, &csv_d_cmd, 1u);
    cmd = host_command(&host, &mailbox, 4000u, &cfg, &prev);
    assert(cmd.valid && !host.command_bad && fabsf(cmd.id_a + 3.5f) < 1e-6f);

    EthercatCommand wrong_mode = {
        .controlword = 15u, .mode = 6, .sequence = 5u, .reserved_current = 1.0f};
    ethercat_publish_command(&mailbox, 88u, &wrong_mode, 1u);
    cmd = host_command(&host, &mailbox, 5000u, &cfg, &prev);
    assert(!cmd.valid);
}

static void test_motion_bounds_clamp_without_command_bad(void) {
    DriveConfig cfg = sample_config();
    cfg.supported_modes = CONTROL_MODE_ALL;
    cfg.torque_calibration =
        (TorqueCalibration){.count = 1, .current_a = {1.0f}, .torque_nm = {2.0f}};
    cfg.open_loop.velocity_limit_rad_s = 30.0f;
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    HostState host = {0};
    volatile HostMailbox mailbox = {0};
    host_init(&host, &mailbox);

    const uint16_t seq_ctrl[4] = {0u, 6u, 7u, 15u};
    for (unsigned i = 0u; i < 4u; ++i) {
        EthercatCommand step = {.controlword = seq_ctrl[i], .mode = 9, .sequence = i + 1u};
        ethercat_publish_command(&mailbox, 77u, &step, 1u);
        DriveCommand cmd = host_command(&host, &mailbox, 1000u + i * 200u, &cfg, &prev);
        assert(cmd.valid && !host.command_bad);
    }

    EthercatCommand over_vel = {
        .controlword = 15u, .mode = 9, .sequence = 5u, .velocity = 120.0f, .effort = 35.0f};
    ethercat_publish_command(&mailbox, 77u, &over_vel, 1u);
    DriveCommand cmd = host_command(&host, &mailbox, 2000u, &cfg, &prev);
    assert(cmd.valid && cmd.enable && !host.command_bad && host.feedback_status == 1u);
    assert(fabsf(cmd.velocity_rad_s - 50.0f) < 1e-6f);
    assert(fabsf(cmd.effort - 20.0f) < 1e-6f);
    assert(fabsf(cmd.iq_a - 10.0f) < 1e-6f);

    EthercatCommand neg_vel = {
        .controlword = 15u, .mode = 9, .sequence = 6u, .velocity = -95.0f, .effort = -28.0f};
    ethercat_publish_command(&mailbox, 77u, &neg_vel, 1u);
    cmd = host_command(&host, &mailbox, 2500u, &cfg, &prev);
    assert(cmd.valid && cmd.enable && !host.command_bad);
    assert(fabsf(cmd.velocity_rad_s + 50.0f) < 1e-6f);
    assert(fabsf(cmd.effort + 20.0f) < 1e-6f);
    assert(fabsf(cmd.iq_a + 10.0f) < 1e-6f);

    EthercatCommand asc_over = {.controlword = 15u, .mode = -124, .sequence = 7u, .effort = 135.0f};
    ethercat_publish_command(&mailbox, 77u, &asc_over, 1u);
    cmd = host_command(&host, &mailbox, 3000u, &cfg, &prev);
    assert(cmd.valid && !host.command_bad && fabsf(cmd.effort - 100.0f) < 1e-6f);

    EthercatCommand nan_vel = {
        .controlword = 15u, .mode = 9, .sequence = 8u, .velocity = NAN, .effort = 0.0f};
    ethercat_publish_command(&mailbox, 77u, &nan_vel, 1u);
    cmd = host_command(&host, &mailbox, 3500u, &cfg, &prev);
    assert(!cmd.valid && host.command_bad && host.feedback_status == 3u);
}

static void test_shared_memory_coe_tuning_sync_and_rejection_snapback(void) {
    static _Alignas(4) uint8_t memory[SHARED_MEMORY_BYTES];
    memset(memory, 0, sizeof(memory));
    const SharedMemoryPort port = {
        .memory = memory, .uid = {1, 2, 3}, .version = 1, .description = "fsaneo"};
    SharedMemoryTransport shm;
    shared_memory_transport_init(&shm, port);

    DriveConfig limits = sample_config();
    limits.torque_calibration =
        (TorqueCalibration){.count = 1, .current_a = {1.0f}, .torque_nm = {2.0f}};
    DriveState drive = {.configured = true, .config = limits};
    DriveOutput prev = {.offset_ready = true, .alignment_ready = true};
    DriveFrame frame = {.now_us = 500u};

    shared_memory_transport_feedback(&shm, &frame, &drive.config, &prev);
    assert(byte_order_read_u16_le(memory + 0x1400) == float16_encode(2.0f));
    assert(byte_order_read_u16_le(memory + 0x1402) == float16_encode(0.2f));
    assert(byte_order_read_u32_le(memory + 0x1410) == 0u);

    uint8_t payload[24] = {0};
    byte_order_write_u32_le(payload, 1u);
    byte_order_write_u16_le(payload + 4, 0u);
    payload[6] = 9u;
    byte_order_write_u32_le(memory + 0x33fc, 1u);
    byte_order_write_u32_le(memory + 0x3100, 0u);
    byte_order_write_u32_le(memory + 0x3180, 9u);
    byte_order_write_u32_le(memory + 0x31e8, checksum_crc32(payload, sizeof(payload)));
    shared_memory_transport_receive(&shm, &drive.config, 1000u);
    DriveCommand cmd = host_command(&shm.host, &shm.mailbox, 1000u, &drive.config, &prev);
    assert(cmd.valid && shm.host.owner == SHARED_MEMORY_PROTOCOL);

    byte_order_write_u16_le(memory + 0x1400, float16_encode(64.0f));
    byte_order_write_u16_le(memory + 0x1402, float16_encode(1.5f));
    uint32_t pos_bits = 0u, vkp_bits = 0u, vki_bits = 0u;
    const float next_pos = 48.0f, next_vkp = 14.5f, next_vki = 28.0f;
    memcpy(&pos_bits, &next_pos, 4u);
    memcpy(&vkp_bits, &next_vkp, 4u);
    memcpy(&vki_bits, &next_vki, 4u);
    byte_order_write_u32_le(memory + 0x1404, pos_bits);
    byte_order_write_u32_le(memory + 0x1408, vkp_bits);
    byte_order_write_u32_le(memory + 0x140c, vki_bits);

    shared_memory_transport_receive(&shm, &drive.config, 1500u);
    host_tuning(&shm.host, &drive, &limits);
    shared_memory_transport_feedback(&shm, &frame, &drive.config, &prev);
    assert(drive.config.pd_kp == 64.0f && drive.config.pd_kd == 1.5f);
    assert(drive.config.position.kp == 48.0f);
    assert(drive.config.velocity.kp == 14.5f && drive.config.velocity.ki == 28.0f);

    const float bad_vkp = 2500.0f, inactive_cur_kp = 99.0f;
    uint32_t bad_bits = 0u, inactive_bits = 0u;
    memcpy(&bad_bits, &bad_vkp, 4u);
    memcpy(&inactive_bits, &inactive_cur_kp, 4u);
    byte_order_write_u32_le(memory + 0x1408, bad_bits);
    byte_order_write_u32_le(memory + 0x1414, inactive_bits);
    shared_memory_transport_receive(&shm, &drive.config, 2000u);
    host_tuning(&shm.host, &drive, &limits);
    shared_memory_transport_feedback(&shm, &frame, &drive.config, &prev);
    assert(drive.config.velocity.kp == 14.5f);
    assert(byte_order_read_u32_le(memory + 0x1408) == vkp_bits);
    assert(byte_order_read_u32_le(memory + 0x1414) == 0u);
}

int main(void) {
    test_ethercat_bridge_and_mailbox_pdo_tuning();
    test_canfd_tuning_frame_updates_ram_directly();
    test_pdo_torque_loop_bits_rejected();
    test_pdo_torque_limit_via_ethercat_and_canfd();
    test_pdo_torque_default_off_allows_runtime_tuning();
    test_sdo_sensorless_config_drives_command();
    test_host_idle_vs_active_timeout_and_poll_grace();
    test_pdo_velocity_tuning_allowed_during_calibration();
    test_cst_d_axis_current_command();
    test_motion_bounds_clamp_without_command_bad();
    test_shared_memory_coe_tuning_sync_and_rejection_snapback();
    return 0;
}
