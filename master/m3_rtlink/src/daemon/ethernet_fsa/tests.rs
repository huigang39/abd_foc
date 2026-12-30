use super::*;
use crate::transport::ethernet::{
    EthernetProtocol, FsaEndpoint, build_fsa_v3_ota_image, encode_rmaio_frame_head_for_test,
    fsa_v2::{
        FAST_ACK_CLEAR_FAULT, FAST_ACK_CURRENT_CONTROL, FAST_ACK_CURRENT_MODE, FAST_ACK_PD_CONTROL,
        FAST_ACK_PD_MODE, FAST_ACK_PD_PARAM_IMM, FAST_ACK_PID_PARAM_IMM, FAST_ACK_POSITION_CONTROL,
        FAST_ACK_POSITION_MODE, FAST_ACK_SERVO_OFF, FAST_ACK_SERVO_ON, FAST_ACK_VELOCITY_CONTROL,
        FAST_ACK_VELOCITY_MODE, FAST_GET_ERROR, FAST_GET_NTC_TEMP, FAST_GET_PD_PARAM,
        FAST_GET_PID_PARAM, FAST_GET_PVCT, FAST_GET_VBUS, FAST_SET_POSITION_CONTROL, SUBS_TAG_CNT,
        SUBS_TAG_CURRENT, SUBS_TAG_POSITION, SUBS_TAG_TORQUE, SUBS_TAG_VELOCITY,
    },
    fsa_v3::{
        ADDR_ACTUATOR_TYPE, ADDR_BASE_MAX_CUR_A, ADDR_BASE_MAX_TORQUE_NM, ADDR_BASE_MAX_VEL_RAD_S,
        ADDR_BASE_OUTPUT_RATIO, ADDR_PARAM_SAVE, ADDR_RT_CONTROL_WORD, ADDR_RT_GET_C,
        ADDR_RT_GET_P, ADDR_RT_GET_T, ADDR_RT_GET_TE, ADDR_RT_GET_V, ADDR_RT_PID_P_KP,
        ADDR_RT_SET_P, ADDR_RT_TEMP_COIL, ADDR_RT_TEMP_MOS, ADDR_RT_VBUS, ADDR_SUBS_ITEM_NUM,
        ADDR_SUBS_REMOTE_PORT, CTRL_WORD_CLEAR_FAULT, CTRL_WORD_SERVO_ON, RMA_SAVE_MAGIC,
        encode_rmaio_item_head,
    },
    ota::{
        FsaV2OtaTarget, execute_fsa_v2_ota, execute_fsa_v3_ota, http_get_bytes,
        parse_cloud_version_catalog, validate_v2_upgrade_order,
    },
    probe_fsa_device, trim_c_json_bytes, verify_fsa_v3_ota_image,
};
use serde_json::json;
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

fn reserve_port_block() -> u16 {
    for attempt in 0..80u16 {
        let probe = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
        let candidate = probe.local_addr().unwrap().port();
        drop(probe);
        let base = if candidate < 55_000 {
            candidate + attempt * 13
        } else {
            24_000 + attempt * 17
        };
        let mut sockets = Vec::new();
        let mut ok = true;
        for off in [0u16, 1, 2, 3, 7, 8, 9] {
            match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + off)) {
                Ok(s) => sockets.push(s),
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        drop(sockets);
        if ok {
            return base;
        }
    }
    panic!("unable to reserve local UDP port block");
}

#[test]
fn cloud_catalog_separates_v2_dual_chips_and_v3_single_mcu() {
    let assistant = json!({
        "FSA_version": [
            { "comm_version": "0.3.12.39", "drv_version": "0.2.10.38" },
            { "comm_version": "0.3.12.42", "drv_version": "0.2.10.40" },
            { "comm_version": "0.2.15.10", "drv_version": "0.1.10.17" }
        ],
        "V3_FSA_version": ["3.104.225.222", "3.106.227.224"]
    });
    let tool2 = json!({
        "V3_FSA_version": ["3.106.227.224", "3.108.230.229"]
    });
    let ota_cfg = json!({
        "factory": {
            "fsa_comm": { "version": "v0.3.12.42" },
            "fsa_driver": { "version": "v0.2.10.40" }
        },
        "devel": {
            "fsa_comm": { "version": "v0.3.13.1" },
            "fsa_driver": { "version": "v0.2.11.1" }
        }
    });

    let cat = parse_cloud_version_catalog(
        "http://example.invalid",
        Some(&assistant),
        Some(&tool2),
        Some(&ota_cfg),
    );
    assert_eq!(cat.v3_versions.len(), 3);
    assert_eq!(cat.v3_versions[0].value, "3.108.230.229");
    assert_eq!(cat.v3_versions[1].value, "3.106.227.224");
    assert_eq!(cat.v3_versions[2].value, "3.104.225.222");

    assert_eq!(cat.v2_comm_versions[0].value, "0.3.13.1");
    assert_eq!(cat.v2_comm_versions[1].value, "0.3.12.42");
    assert_eq!(cat.v2_comm_versions[1].companion_version, "0.2.10.40");
    assert!(
        cat.v2_comm_versions[1]
            .label
            .contains("配套驱动 v0.2.10.40")
    );

    assert_eq!(cat.v2_driver_versions[0].value, "0.2.11.1");
    assert_eq!(cat.v2_driver_versions[1].value, "0.2.10.40");
    assert_eq!(cat.v2_driver_versions[1].companion_version, "0.3.12.42");
    assert!(
        cat.v2_driver_versions[1]
            .label
            .contains("配套通信 v0.3.12.42")
    );

    assert!(
        validate_v2_upgrade_order(
            FsaV2OtaTarget::Driver,
            "0.2.15.10",
            "0.1.10.17",
            "0.2.10.40"
        )
        .is_err()
    );
    assert!(
        validate_v2_upgrade_order(FsaV2OtaTarget::Comm, "0.2.15.10", "0.1.10.17", "0.3.12.42")
            .is_ok()
    );
    assert!(
        validate_v2_upgrade_order(FsaV2OtaTarget::Comm, "0.3.12.42", "0.2.10.40", "0.2.15.10")
            .is_err()
    );
}

#[test]
fn fsa_v2_communication_and_independent_dual_chip_ota() {
    let base = reserve_port_block();
    let host = format!("127.0.0.1:{base}");
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new((
        "0.3.12.39".to_owned(),
        "0.2.10.38".to_owned(),
        "HTTP_UPDATE_IDLE".to_owned(),
        "HTTP_UPDATE_DRIVER_IDLE".to_owned(),
        0.0f32,
        25.0f32,
        0u32,
        None::<u16>,
    )));

    let ctrl_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base)).unwrap();
    let comm_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 1)).unwrap();
    let fast_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 2)).unwrap();
    let subs_tx = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
    let _ = ctrl_sock.set_nonblocking(true);
    let _ = comm_sock.set_nonblocking(true);
    let _ = fast_sock.set_nonblocking(true);

    let stop_bg = Arc::clone(&stop);
    let st_bg = Arc::clone(&state);
    let server = thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let mut subs_cnt = 1u32;
        while !stop_bg.load(Ordering::Acquire) {
            if let Ok((n, src)) = comm_sock.recv_from(&mut buf) {
                if let Ok(req) = serde_json::from_slice::<Value>(trim_c_json_bytes(&buf[..n])) {
                    let target = req["reqTarget"].as_str().unwrap_or("");
                    let method = req["method"].as_str().unwrap_or("");
                    let prop = req["property"].as_str().unwrap_or("").to_owned();
                    let mut guard = st_bg.lock().unwrap();
                    let reply = match (method, target) {
                        ("GET", "/" | "/broadcast") => {
                            if guard.2 == "HTTP_UPDATING" {
                                guard.2 = "HTTP_UPDATE_OK".into();
                            }
                            if guard.3 == "HTTP_DRIVER_UPDATING" {
                                guard.3 = "HTTP_DRIVER_DOWNLOAD_OK".into();
                            } else if guard.3 == "HTTP_DRIVER_DOWNLOAD_OK" {
                                guard.3 = "HTTP_UPDATE_DRIVER_IDLE".into();
                            }
                            json!({
                                "property": "COMM_GET_ROOT",
                                "type": "Actuator",
                                "model": "FSA80-V2",
                                "name": "fsa_v2_joint",
                                "uid": "UIDV2001",
                                "sn": "SNV2001",
                                "firmware_version": guard.0,
                                "driver_version": guard.1,
                                "connect_mode": "ETH",
                                "mac_address": "11:22:33:44:55:66",
                                "ip_address": "127.0.0.1",
                                "IP": "127.0.0.1",
                                "DHCP_enable": false,
                                "SSID": "",
                                "password": "",
                                "OTAstatus": guard.2,
                                "OTADriverstatus": guard.3
                            })
                        }
                        ("SET", "/subscribe") => {
                            let en = req["enable"].as_u64().unwrap_or(0);
                            let port = req["port"].as_u64().unwrap_or(0) as u16;
                            guard.7 = (en != 0 && port > 0).then_some(port);
                            json!({ "property": "COMM_SET_SUBSCRIBE", "status": "OK" })
                        }
                        ("SET", "/ota_custom") => {
                            guard.0 = prop;
                            guard.2 = "HTTP_UPDATING".into();
                            json!({ "property": "COMM_OTA_CUSTOM", "status": "OK" })
                        }
                        ("SET", "/ota_driver_custom") => {
                            guard.1 = prop;
                            guard.3 = "HTTP_DRIVER_UPDATING".into();
                            json!({ "property": "COMM_OTA_DRIVER_CUSTOM", "status": "OK" })
                        }
                        _ => json!({ "status": "OK" }),
                    };
                    let _ = comm_sock.send_to(&serde_json::to_vec(&reply).unwrap(), src);
                }
            }

            if let Ok((n, src)) = ctrl_sock.recv_from(&mut buf) {
                if let Ok(req) = serde_json::from_slice::<Value>(trim_c_json_bytes(&buf[..n])) {
                    let target = req["reqTarget"].as_str().unwrap_or("");
                    let guard = st_bg.lock().unwrap();
                    let reply = match target {
                        "/config" if req["method"] == "GET" => json!({
                            "property": "CTRL_GET_CONFIG",
                            "actuator_type": "FSA80-10",
                            "sub_version": "B1",
                            "actuator_direction": 1,
                            "motor_type": 11,
                            "motor_hardware_type": 2,
                            "actuator_comm_hardware_type": 2,
                            "actuator_reduction_ratio": 36.0,
                            "motor_direction": 1,
                            "motor_max_speed": 3000.0,
                            "motor_max_acceleration": 60000.0,
                            "motor_max_current": 30.0
                        }),
                        "/pid_param_imm" if req["method"] == "GET" => json!({
                            "property": "CTRL_GET_PID_PARAM_IMM",
                            "control_position_kp_imm": guard.5,
                            "control_velocity_kp_imm": 0.6,
                            "control_velocity_ki_imm": 0.02,
                            "control_PD_kp_imm": 20.0,
                            "control_PD_kd_imm": 0.5
                        }),
                        _ => json!({ "property": req["property"], "status": "OK" }),
                    };
                    let _ = ctrl_sock.send_to(&serde_json::to_vec(&reply).unwrap(), src);
                }
            }

            if let Ok((n, src)) = fast_sock.recv_from(&mut buf)
                && n >= 1
            {
                let cmd = buf[0];
                let mut guard = st_bg.lock().unwrap();
                match cmd {
                    FAST_GET_PVCT => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&guard.4.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&18.0f32.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&1.5f32.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&5.2f32.to_bits().to_be_bytes());
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_GET_PID_PARAM => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&guard.5.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&0.6f32.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&0.02f32.to_bits().to_be_bytes());
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_GET_PD_PARAM => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&20.0f32.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&0.5f32.to_bits().to_be_bytes());
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_GET_NTC_TEMP => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&36.5f32.to_bits().to_be_bytes());
                        pkt.extend_from_slice(&41.0f32.to_bits().to_be_bytes());
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_GET_VBUS => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&48.2f32.to_bits().to_be_bytes());
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_GET_ERROR => {
                        let mut pkt = vec![cmd];
                        pkt.extend_from_slice(&guard.6.to_be_bytes());
                        for _ in 1..8 {
                            pkt.extend_from_slice(&0u32.to_be_bytes());
                        }
                        let _ = fast_sock.send_to(&pkt, src);
                    }
                    FAST_SET_POSITION_CONTROL if n >= 13 => {
                        let deg =
                            f32::from_bits(u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]));
                        guard.4 = deg;
                        if let Some(port) = guard.7 {
                            subs_cnt = subs_cnt.wrapping_add(1);
                            let mut spkt = Vec::with_capacity(25);
                            for (tag, word) in [
                                (SUBS_TAG_POSITION, guard.4.to_bits()),
                                (SUBS_TAG_VELOCITY, 90.0f32.to_bits()),
                                (SUBS_TAG_CURRENT, 2.0f32.to_bits()),
                                (SUBS_TAG_TORQUE, 6.5f32.to_bits()),
                                (SUBS_TAG_CNT, subs_cnt),
                            ] {
                                spkt.push(tag);
                                spkt.extend_from_slice(&word.to_be_bytes());
                            }
                            let _ = subs_tx.send_to(
                                &spkt,
                                SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
                            );
                        }
                    }
                    FAST_ACK_SERVO_ON
                    | FAST_ACK_SERVO_OFF
                    | FAST_ACK_CLEAR_FAULT
                    | FAST_ACK_POSITION_MODE
                    | FAST_ACK_VELOCITY_MODE
                    | FAST_ACK_CURRENT_MODE
                    | FAST_ACK_PD_MODE
                    | FAST_ACK_POSITION_CONTROL
                    | FAST_ACK_VELOCITY_CONTROL
                    | FAST_ACK_CURRENT_CONTROL
                    | FAST_ACK_PD_CONTROL
                    | FAST_ACK_PID_PARAM_IMM
                    | FAST_ACK_PD_PARAM_IMM
                        if n >= 5 =>
                    {
                        if cmd == FAST_ACK_PID_PARAM_IMM && n >= 17 {
                            guard.5 = f32::from_bits(u32::from_be_bytes([
                                buf[5], buf[6], buf[7], buf[8],
                            ]));
                        }
                        if cmd == FAST_ACK_CLEAR_FAULT {
                            guard.6 = 0;
                        }
                        let mut ack = vec![cmd, buf[1], buf[2], buf[3], buf[4]];
                        ack.extend_from_slice(&0u32.to_be_bytes());
                        let _ = fast_sock.send_to(&ack, src);
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
    });

    let dev = probe_fsa_device(
        FsaEndpoint::parse(&host).unwrap(),
        Duration::from_millis(400),
    )
    .unwrap();
    assert_eq!(dev.protocol, "fsa_v2");
    assert_eq!(dev.firmware_version, "0.3.12.39");
    assert_eq!(dev.driver_version, "0.2.10.38");

    let mut rt = FsaRuntimeState::connect(EthernetProtocol::FsaV2, &host, 500.0).unwrap();
    let (tx0, _, _) = rt.step_cycle(15, 8, 1.0, 0.0, 0.0).unwrap();
    assert!(rt.enabled);
    assert_eq!(tx0["statusword"] as u16, 0x0027);

    thread::sleep(Duration::from_millis(15));
    let (tx1, _, _) = rt
        .step_cycle(15, 8, std::f64::consts::FRAC_PI_2, 0.0, 0.0)
        .unwrap();
    thread::sleep(Duration::from_millis(15));
    let (tx2, _, _) = rt
        .step_cycle(15, 8, std::f64::consts::FRAC_PI_2, 0.0, 0.0)
        .unwrap();
    let pos_err = (tx2["output_position_rad"] - std::f64::consts::FRAC_PI_2).abs();
    assert!(
        pos_err < 0.02,
        "expected ~pi/2 rad, got {} (prev {})",
        tx2["output_position_rad"],
        tx1["output_position_rad"]
    );

    rt.write_sdo("fsa2.pos_kp", 42.5).unwrap();
    assert!((rt.sdo.value_of("fsa2.pos_kp").unwrap() - 42.5).abs() < 1e-3);
    let _ = rt.step_cycle(6, 8, 0.0, 0.0, 0.0).unwrap();
    rt.save_sdo().unwrap();
    rt.close();
    drop(rt);

    let mut events_comm = Vec::new();
    let after_comm = execute_fsa_v2_ota(
        &host,
        FsaV2OtaTarget::Comm,
        "0.3.12.42",
        Duration::from_secs(6),
        &mut |stage, done, total, detail| {
            events_comm.push((stage.to_owned(), done, total, detail.to_owned()));
        },
    )
    .unwrap();
    assert_eq!(after_comm.firmware_version, "0.3.12.42");
    assert_eq!(after_comm.driver_version, "0.2.10.38");
    assert!(!events_comm.is_empty());

    let after_drv = execute_fsa_v2_ota(
        &host,
        FsaV2OtaTarget::Driver,
        "0.2.10.40",
        Duration::from_secs(6),
        &mut |_stage, _done, _total, _detail| {},
    )
    .unwrap();
    assert_eq!(after_drv.firmware_version, "0.3.12.42");
    assert_eq!(after_drv.driver_version, "0.2.10.40");

    stop.store(true, Ordering::Release);
    let _ = server.join();
}

#[test]
fn fsa_v3_linear_hall_type_bits_do_not_false_fault_and_mode_switch_is_idempotent() {
    use crate::daemon::{RtlinkDaemonState, actions::execute_state_action};
    use crate::profile::ObjectEntry;
    use crate::transport::ethernet::fsa_v3::{
        ADDR_RT_CONTROL_MODE, ADDR_RT_CUR_VEL_KI, ADDR_RT_CUR_VEL_KP, ADDR_RT_ERROR_BASE,
        ADDR_RT_SET_C_FF, ADDR_RT_SET_V, CTRL_WORD_SERVO_OFF, FsaV3Telemetry, V3_MODE_CURRENT,
        V3_MODE_NONE, V3_MODE_PD, V3_MODE_POSITION, V3_MODE_TORQUE, V3_MODE_VELOCITY,
    };

    let healthy_hall = FsaV3Telemetry {
        work_mode: 0,
        errors: [0, 0x0000_0002, 0, 0xDEAD_BEEF, 0, 0, 0, 0x0000_0085],
        ..FsaV3Telemetry::default()
    };
    assert_eq!(healthy_hall.sensor_type(), 2);
    assert!(!healthy_hall.any_fault());
    assert!(!healthy_hall.any_warning());
    assert_eq!(healthy_hall.primary_error(), 0);
    assert_eq!(healthy_hall.fault_and_warning_words(), ([0; 6], [0; 6]));

    let hall_warn = FsaV3Telemetry {
        work_mode: 2,
        errors: [0, 0x0000_0002, 0x0000_0001, 0, 0, 0, 0, 0x0000_0100],
        ..FsaV3Telemetry::default()
    };
    assert!(!hall_warn.any_fault());
    assert!(hall_warn.any_warning());
    let (fw, ww) = hall_warn.fault_and_warning_words();
    assert_eq!(fw, [0; 6]);
    assert_eq!(ww[2], 0x01);
    assert_eq!(ww[3], 0x0100);
    let diag_prof = catalog::build_diagnostic_profile(true, 2);
    let warn_desc = rt_shared::drive_error::describe_with_diagnostics(&diag_prof, 0, &fw, &ww);
    assert!(warn_desc.contains("驱动板 MOS 高温警告"), "{warn_desc}");
    assert!(warn_desc.contains("SPI Flash 警告"), "{warn_desc}");

    let hall_fault = FsaV3Telemetry {
        work_mode: 3,
        errors: [0, 0x0000_0006, 0, 0, 0, 0, 0, 0],
        ..FsaV3Telemetry::default()
    };
    assert!(hall_fault.any_fault());
    let (ffw, fww) = hall_fault.fault_and_warning_words();
    assert_eq!(ffw[1], 0x0000_0004);
    let fault_desc = rt_shared::drive_error::describe_with_diagnostics(&diag_prof, 0, &ffw, &fww);
    assert!(fault_desc.contains("线性霍尔未校准"), "{fault_desc}");

    let v2_healthy = crate::transport::ethernet::fsa_v2::FsaV2Telemetry {
        errors: [0, 0x0000_0002, 0, 0, 0, 0, 0, 0],
        ..Default::default()
    };
    assert!(!v2_healthy.any_fault());
    assert_eq!(v2_healthy.fault_and_warning_words(), ([0; 6], [0; 6]));

    let base = reserve_port_block();
    let host = format!("127.0.0.1:{base}");
    let stop = Arc::new(AtomicBool::new(false));
    let mut init_mem = Box::new([0u32; 2048]);
    init_mem[ADDR_BASE_OUTPUT_RATIO as usize] = 36.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_VEL_RAD_S as usize] = 30.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_CUR_A as usize] = 30.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_TORQUE_NM as usize] = 60.0f32.to_bits();
    init_mem[ADDR_RT_GET_P as usize] = 0.42f32.to_bits();
    init_mem[ADDR_RT_VBUS as usize] = 48.0f32.to_bits();
    init_mem[ADDR_RT_ERROR_BASE as usize + 1] = 0x0000_0002;
    init_mem[ADDR_RT_ERROR_BASE as usize + 7] = 0x0000_0081;
    let model_bytes = b"FSA_45_30E_BH\0\0\0";
    for i in 0..4 {
        init_mem[ADDR_ACTUATOR_TYPE as usize + i] = u32::from_le_bytes([
            model_bytes[i * 4],
            model_bytes[i * 4 + 1],
            model_bytes[i * 4 + 2],
            model_bytes[i * 4 + 3],
        ]);
    }
    let state = Arc::new(Mutex::new(init_mem));

    let comm_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 1)).unwrap();
    let rmaio_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 7)).unwrap();
    let _ = comm_sock.set_nonblocking(true);
    let _ = rmaio_sock.set_nonblocking(true);
    let stop_bg = Arc::clone(&stop);
    let st_bg = Arc::clone(&state);
    let server = thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while !stop_bg.load(Ordering::Acquire) {
            if let Ok((n, src)) = comm_sock.recv_from(&mut buf)
                && let Ok(req) = serde_json::from_slice::<Value>(trim_c_json_bytes(&buf[..n]))
            {
                let target = req["reqTarget"].as_str().unwrap_or("");
                let cnt = req["cnt"].as_str().unwrap_or("    0");
                let reply = if target == "/custom" {
                    json!({
                        "method": "GET",
                        "reqTarget": "/custom",
                        "cnt": cnt,
                        "name": "Actuator",
                        "type": "Actuator",
                        "mcu_fw_version": "3.106.227.224",
                        "uid": "0102030405060708090A0B0C",
                        "sn": "FSA45001"
                    })
                } else {
                    json!({
                        "protocol_version": 3,
                        "type": "Actuator",
                        "name": "Actuator",
                        "uid": "0102030405060708090A0B0C",
                        "sn": "FSA45001",
                        "firmware_version": "3.106.227.224"
                    })
                };
                let _ = comm_sock.send_to(&serde_json::to_vec(&reply).unwrap(), src);
            }
            if let Ok((n, src)) = rmaio_sock.recv_from(&mut buf)
                && n >= 4
            {
                let head = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                let no_resp = ((head >> 15) & 1) != 0;
                let cnt = (head >> 16) as u16;
                let mut resp = Vec::with_capacity(256);
                resp.extend_from_slice(&encode_rmaio_frame_head_for_test(0, cnt));
                let mut idx = 4usize;
                let mut guard = st_bg.lock().unwrap();
                while idx + 2 <= n {
                    let dhead = u16::from_le_bytes([buf[idx], buf[idx + 1]]);
                    idx += 2;
                    let cmd = dhead & 0x3;
                    let len = (((dhead >> 2) & 0x7) + 1) as usize;
                    let addr = ((dhead >> 5) & 0x7FF) as usize;
                    if cmd == 0 {
                        resp.extend_from_slice(&encode_rmaio_item_head(0, addr as u16, len));
                        for i in 0..len {
                            resp.extend_from_slice(&guard[addr + i].to_le_bytes());
                        }
                    } else {
                        for i in 0..len {
                            if idx + 4 <= n {
                                let w = u32::from_le_bytes([
                                    buf[idx],
                                    buf[idx + 1],
                                    buf[idx + 2],
                                    buf[idx + 3],
                                ]);
                                idx += 4;
                                guard[addr + i] = w;
                            }
                        }
                        if cmd == 2 {
                            resp.extend_from_slice(&encode_rmaio_item_head(2, addr as u16, len));
                            resp.extend_from_slice(&0u32.to_le_bytes());
                        }
                    }
                }
                if !no_resp {
                    let _ = rmaio_sock.send_to(&resp, src);
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
    });

    let tmp_dir = tempfile::tempdir().unwrap();
    let mut daemon = RtlinkDaemonState::new(None, None);
    daemon.profile.name = "NEO_80E_GaN_FLYROUN_5010".into();
    daemon.profile.data_dir = Some(tmp_dir.path().join("data"));
    daemon.profile.devices_dir = Some(tmp_dir.path().join("devices"));
    daemon.profile.pdo.rxpdo = serde_json::from_value::<Vec<ObjectEntry>>(json!([
        {"id": "controlword", "name": "controlword", "type": "u16", "writable": true, "index": "0x6040"},
        {"id": "mode", "name": "mode", "type": "i8", "writable": true, "index": "0x6060"},
        {"id": "target", "name": "target", "type": "f32", "writable": true, "index": "0x60FF"},
        {"id": "velocity_ff", "name": "velocity_ff", "type": "f32", "writable": true, "index": "0x60B1"},
        {"id": "torque_ff", "name": "torque_ff", "type": "f32", "writable": true, "index": "0x60B2"}
    ]))
    .unwrap();
    execute_state_action(
        &mut daemon,
        "device.configure",
        &json!({
            "transport": "ethernet",
            "ethernetProtocol": "fsa_v3",
            "ethernetHost": host
        }),
    )
    .unwrap();

    let id_resp = execute_state_action(&mut daemon, "device.identify", &json!({})).unwrap();
    assert_eq!(id_resp["modelIdentified"], true);
    assert_eq!(id_resp["model"], "FSA_45_30E_BH");
    assert_eq!(id_resp["targetName"], "FSA_45_30E_BH");
    assert_eq!(id_resp["mcuUid"], "0102030405060708090A0B0C");

    let conn = execute_state_action(
        &mut daemon,
        "device.connect",
        &json!({
            "deviceSn": "0102030405060708090A0B0C",
            "deviceModel": "Actuator",
            "useUid": true
        }),
    )
    .unwrap();
    assert_eq!(conn["connected"], true);
    let full = &conn["state"];
    assert_eq!(full["deviceTargetName"], "FSA_45_30E_BH");
    assert_eq!(full["deviceModel"], "FSA_45_30E_BH");
    assert_eq!(full["statusSummary"]["state"], "disabled");
    assert_eq!(
        full["statusSummary"]["faultWords"],
        json!([0, 0, 0, 0, 0, 0])
    );
    let session_id = full["deviceSessionId"].as_i64().unwrap();

    execute_state_action(
        &mut daemon,
        "pdo.zero",
        &json!({"deviceSessionId": session_id, "expectedMode": 8, "mode": 9}),
    )
    .unwrap();
    execute_state_action(
        &mut daemon,
        "pdo.zero",
        &json!({"deviceSessionId": session_id, "expectedMode": 8, "mode": 9}),
    )
    .unwrap();
    assert_eq!(daemon.motion_mode(), 9);

    for (from, to, expected_v3) in [
        (9, 10, V3_MODE_TORQUE),
        (10, -1, V3_MODE_CURRENT),
        (-1, -128, V3_MODE_PD),
        (-128, 8, V3_MODE_POSITION),
        (8, 9, V3_MODE_VELOCITY),
    ] {
        let t0 = std::time::Instant::now();
        let switched = execute_state_action(
            &mut daemon,
            "pdo.zero",
            &json!({"deviceSessionId": session_id, "expectedMode": from, "mode": to}),
        )
        .unwrap();
        assert!(
            t0.elapsed() < Duration::from_millis(150),
            "mode switch {from}->{to} took {:?}",
            t0.elapsed()
        );
        assert_eq!(switched["effectiveMode"], to);
        assert!(switched.get("sdoEntries").is_none());
        assert_eq!(
            state.lock().unwrap()[ADDR_RT_CONTROL_MODE as usize],
            expected_v3
        );
    }

    let t_en = std::time::Instant::now();
    let enabled = execute_state_action(&mut daemon, "device.enable", &json!({})).unwrap();
    assert!(
        t_en.elapsed() < Duration::from_millis(150),
        "enable took {:?}",
        t_en.elapsed()
    );
    assert_eq!(enabled["rxpdoValues"]["controlword"], 15);
    assert_eq!(enabled["enabled"], true);
    assert_eq!(enabled["disableAvailable"], true);
    assert_eq!(
        enabled["txpdoValues"]["statusword"]
            .as_f64()
            .map(|v| v as u16),
        Some(0x0027)
    );
    assert!(enabled.get("sdoEntries").is_none());
    assert_eq!(
        state.lock().unwrap()[ADDR_RT_CONTROL_WORD as usize],
        CTRL_WORD_SERVO_ON
    );

    let t_wr = std::time::Instant::now();
    let written = execute_state_action(
        &mut daemon,
        "pdo.write",
        &json!({
            "writes": {
                "rxpdo.target": 2.5,
                "rxpdo.velocity_ff": 0.0,
                "rxpdo.torque_ff": 0.75
            }
        }),
    )
    .unwrap();
    assert!(
        t_wr.elapsed() < Duration::from_millis(150),
        "pdo.write took {:?}",
        t_wr.elapsed()
    );
    assert_eq!(written["rxpdoValues"]["target"], 2.5);
    thread::sleep(Duration::from_millis(10));
    {
        let mem = state.lock().unwrap();
        assert!((f32::from_bits(mem[ADDR_RT_SET_V as usize]) - 2.5).abs() < 1e-4);
        assert!((f32::from_bits(mem[ADDR_RT_SET_C_FF as usize]) - 0.75).abs() < 1e-4);
    }

    {
        let fsa = daemon.fsa_active.as_mut().unwrap();
        assert!(fsa.enabled);
        let mut tune = serde_json::Map::new();
        tune.insert("velocity_kp".into(), json!(0.08));
        tune.insert("velocity_ki".into(), json!(1.25));
        fsa.apply_live_tuning(&tune).unwrap();
        let mem = state.lock().unwrap();
        assert!((f32::from_bits(mem[ADDR_RT_CUR_VEL_KP as usize]) - 0.08).abs() < 1e-4);
        assert!((f32::from_bits(mem[ADDR_RT_CUR_VEL_KI as usize]) - 1.25).abs() < 1e-4);
    }

    let t_dis = std::time::Instant::now();
    let disabled = execute_state_action(&mut daemon, "device.disable", &json!({})).unwrap();
    assert!(
        t_dis.elapsed() < Duration::from_millis(150),
        "disable took {:?}",
        t_dis.elapsed()
    );
    assert_eq!(disabled["rxpdoValues"]["controlword"], 6);
    assert_eq!(disabled["enabled"], false);
    assert_eq!(disabled["disableAvailable"], false);
    assert_eq!(
        disabled["txpdoValues"]["statusword"]
            .as_f64()
            .map(|v| v as u16),
        Some(0x0021)
    );
    assert!(disabled.get("sdoEntries").is_none());
    {
        let mem = state.lock().unwrap();
        assert_eq!(mem[ADDR_RT_CONTROL_MODE as usize], V3_MODE_NONE);
        assert_eq!(mem[ADDR_RT_CONTROL_WORD as usize], CTRL_WORD_SERVO_OFF);
    }

    let _ = execute_state_action(&mut daemon, "device.disconnect", &json!({}));
    stop.store(true, Ordering::Release);
    let _ = server.join();
}

#[test]
fn fsa_v3_communication_and_single_mcu_lan_http_ota() {
    let base = reserve_port_block();
    let host = format!("127.0.0.1:{base}");
    let stop = Arc::new(AtomicBool::new(false));

    let mut init_mem = Box::new([0u32; 2048]);
    init_mem[ADDR_BASE_OUTPUT_RATIO as usize] = 36.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_VEL_RAD_S as usize] = 25.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_CUR_A as usize] = 35.0f32.to_bits();
    init_mem[ADDR_BASE_MAX_TORQUE_NM as usize] = 80.0f32.to_bits();
    init_mem[ADDR_RT_PID_P_KP as usize] = 30.0f32.to_bits();
    init_mem[ADDR_RT_TEMP_MOS as usize] = 33.0f32.to_bits();
    init_mem[ADDR_RT_TEMP_COIL as usize] = 38.0f32.to_bits();
    init_mem[ADDR_RT_VBUS as usize] = 48.0f32.to_bits();
    let model_bytes = b"FSA130-V3\0\0\0";
    for i in 0..3 {
        init_mem[ADDR_ACTUATOR_TYPE as usize + i] = u32::from_le_bytes([
            model_bytes[i * 4],
            model_bytes[i * 4 + 1],
            model_bytes[i * 4 + 2],
            model_bytes[i * 4 + 3],
        ]);
    }

    let state = Arc::new(Mutex::new((
        "3.104.225.222".to_owned(),
        init_mem,
        false,
        0usize,
    )));

    let comm_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 1)).unwrap();
    let rmaio_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, base + 7)).unwrap();
    let subs_tx = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
    let _ = comm_sock.set_nonblocking(true);
    let _ = rmaio_sock.set_nonblocking(true);

    let stop_bg = Arc::clone(&stop);
    let st_bg = Arc::clone(&state);
    let server = thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let mut subs_cnt = 1u16;
        while !stop_bg.load(Ordering::Acquire) {
            if let Ok((n, src)) = comm_sock.recv_from(&mut buf) {
                if let Ok(req) = serde_json::from_slice::<Value>(trim_c_json_bytes(&buf[..n])) {
                    let target = req["reqTarget"].as_str().unwrap_or("");
                    let method = req["method"].as_str().unwrap_or("");
                    let cnt = req["cnt"].as_str().unwrap_or("    0").to_owned();
                    let ota_url = req["ota_mcu_fw"].as_str().map(str::to_owned);
                    if method == "SET" && target == "/custom" && ota_url.is_some() {
                        let ack = json!({
                            "method": "SET",
                            "reqTarget": "/custom",
                            "cnt": cnt,
                            "ota_mcu_fw": true
                        });
                        let _ = comm_sock.send_to(&serde_json::to_vec(&ack).unwrap(), src);
                        let url = ota_url.unwrap();
                        let downloaded = http_get_bytes(&url, 10).unwrap();
                        verify_fsa_v3_ota_image(&downloaded).unwrap();
                        let mut guard = st_bg.lock().unwrap();
                        guard.3 = downloaded.len();
                        guard.0 = "3.106.227.224".into();
                    } else {
                        let guard = st_bg.lock().unwrap();
                        let reply = if target == "/custom" && method == "GET" {
                            json!({
                                "method": "GET",
                                "reqTarget": "/custom",
                                "cnt": cnt,
                                "name": "fsa_v3_joint",
                                "type": "FSA130-V3",
                                "mcu_fw_version": guard.0,
                                "mac_address": "AA:BB:CC:DD:EE:FF",
                                "uid": "UIDV3001",
                                "sn": "SNV3001"
                            })
                        } else {
                            json!({
                                "protocol_version": 3,
                                "type": "Actuator",
                                "model": "FSA130-V3",
                                "name": "fsa_v3_joint",
                                "uid": "UIDV3001",
                                "sn": "SNV3001",
                                "firmware_version": guard.0
                            })
                        };
                        let _ = comm_sock.send_to(&serde_json::to_vec(&reply).unwrap(), src);
                    }
                }
            }

            if let Ok((n, src)) = rmaio_sock.recv_from(&mut buf)
                && n >= 4
            {
                let head = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                let no_resp = ((head >> 15) & 1) != 0;
                let cnt = (head >> 16) as u16;
                let mut resp = Vec::with_capacity(256);
                resp.extend_from_slice(&encode_rmaio_frame_head_for_test(0, cnt));
                let mut idx = 4usize;
                let mut guard = st_bg.lock().unwrap();
                while idx + 2 <= n {
                    let dhead = u16::from_le_bytes([buf[idx], buf[idx + 1]]);
                    idx += 2;
                    let cmd = dhead & 0x3;
                    let len = (((dhead >> 2) & 0x7) + 1) as usize;
                    let addr = ((dhead >> 5) & 0x7FF) as usize;
                    if cmd == 0 {
                        resp.extend_from_slice(&encode_rmaio_item_head(0, addr as u16, len));
                        for i in 0..len {
                            let w = guard.1[addr + i];
                            resp.extend_from_slice(&w.to_le_bytes());
                        }
                    } else {
                        for i in 0..len {
                            if idx + 4 <= n {
                                let w = u32::from_le_bytes([
                                    buf[idx],
                                    buf[idx + 1],
                                    buf[idx + 2],
                                    buf[idx + 3],
                                ]);
                                idx += 4;
                                guard.1[addr + i] = w;
                                if addr + i == ADDR_PARAM_SAVE as usize && w == RMA_SAVE_MAGIC {
                                    guard.2 = true;
                                }
                                if addr + i == ADDR_RT_CONTROL_WORD as usize
                                    && (w == CTRL_WORD_SERVO_ON || w == CTRL_WORD_CLEAR_FAULT)
                                {
                                    guard.1[ADDR_RT_CONTROL_WORD as usize] = w;
                                }
                                if addr + i == ADDR_RT_SET_P as usize {
                                    guard.1[ADDR_RT_GET_P as usize] = w;
                                    guard.1[ADDR_RT_GET_V as usize] = 1.25f32.to_bits();
                                    guard.1[ADDR_RT_GET_C as usize] = 2.5f32.to_bits();
                                    guard.1[ADDR_RT_GET_T as usize] = 9.0f32.to_bits();
                                    guard.1[ADDR_RT_GET_TE as usize] = 8.8f32.to_bits();
                                }
                            }
                        }
                        if cmd == 2 {
                            resp.extend_from_slice(&encode_rmaio_item_head(2, addr as u16, len));
                            resp.extend_from_slice(&0u32.to_le_bytes());
                        }
                    }
                }
                if !no_resp {
                    let _ = rmaio_sock.send_to(&resp, src);
                }
                if guard.1[ADDR_SUBS_ITEM_NUM as usize] > 0 {
                    let sub_port = guard.1[ADDR_SUBS_REMOTE_PORT as usize] as u16;
                    if sub_port > 0 {
                        subs_cnt = subs_cnt.wrapping_add(1);
                        let mut spkt = Vec::with_capacity(64);
                        spkt.extend_from_slice(&encode_rmaio_frame_head_for_test(3, subs_cnt));
                        spkt.extend_from_slice(&encode_rmaio_item_head(0, ADDR_RT_GET_P, 5));
                        for i in 0..5 {
                            spkt.extend_from_slice(
                                &guard.1[ADDR_RT_GET_P as usize + i].to_le_bytes(),
                            );
                        }
                        let _ = subs_tx.send_to(
                            &spkt,
                            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, sub_port)),
                        );
                    }
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
    });

    let dev = probe_fsa_device(
        FsaEndpoint::parse(&host).unwrap(),
        Duration::from_millis(400),
    )
    .unwrap();
    assert_eq!(dev.protocol, "fsa_v3");
    assert_eq!(dev.firmware_version, "3.104.225.222");

    let mut rt = FsaRuntimeState::connect(EthernetProtocol::FsaV3, &host, 500.0).unwrap();
    let _ = rt.step_cycle(15, 8, 1.2, 0.0, 0.0).unwrap();
    thread::sleep(Duration::from_millis(15));
    let (tx, _, _) = rt.step_cycle(15, 8, 1.2, 0.0, 0.0).unwrap();
    assert!((tx["output_position_rad"] - 1.2).abs() < 1e-3);

    let mut tune_map = serde_json::Map::new();
    tune_map.insert("fsa3.rt_pos_kp".into(), json!(55.0));
    rt.apply_live_tuning(&tune_map).unwrap();
    assert!((rt.sdo.value_of("fsa3.rt_pos_kp").unwrap() - 55.0).abs() < 1e-3);

    let _ = rt.step_cycle(6, 8, 0.0, 0.0, 0.0).unwrap();
    rt.save_sdo().unwrap();
    assert!(state.lock().unwrap().2);
    rt.close();
    drop(rt);

    let body: Vec<u8> = (0..40_000usize)
        .map(|i| ((i * 37 + 13) & 0xFF) as u8)
        .collect();
    let ota_img = build_fsa_v3_ota_image(&body);
    let tmp_bin =
        std::env::temp_dir().join(format!("rtlink_fsav3_test_{}.bin", std::process::id()));
    std::fs::write(&tmp_bin, &ota_img).unwrap();

    let mut stages = Vec::new();
    let updated = execute_fsa_v3_ota(
        &host,
        None,
        Some(&tmp_bin),
        Duration::from_secs(8),
        &mut |stage, done, total, _detail| {
            stages.push((stage.to_owned(), done, total));
        },
    )
    .unwrap();
    let _ = std::fs::remove_file(&tmp_bin);

    assert_eq!(updated.firmware_version, "3.106.227.224");
    assert_eq!(state.lock().unwrap().3, ota_img.len());
    assert!(
        stages
            .iter()
            .any(|(s, d, t)| s == "program" && *d == *t && *t == ota_img.len())
    );

    stop.store(true, Ordering::Release);
    let _ = server.join();
}
