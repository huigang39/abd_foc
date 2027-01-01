use super::*;

fn profile(project: &[u8]) -> DeviceProfile {
    let raw = serde_json::from_slice(project).unwrap();
    let view = rtcode::build_view(&rtcode::project_schema::expand_project(&raw));
    serde_json::from_value(rtcode::rtlink_profile::build_rtlink_profile(&view, None)).unwrap()
}

fn manifest(profile: &DeviceProfile) -> Value {
    json!({
        "status":"built", "firmwareReady":true, "profile":profile.name,
        "projectFingerprint":profile.project_fingerprint,
        "identity":{"buildId":"b2".repeat(32),"imageAddress":0x08020000,"mailboxAddress":0x2001FFC0,"resetHandler":0x08020411,"bootVectorAddress":0x08080000},
        "operationJlink":{"address":profile.mailbox_base_address()},
        "artifacts":[{"kind":"bin","path":"cm7.bin","loadAddress":0x08020000,"sha256":"35".repeat(32)}],
        "flashLayout":{"cm7":{"bootVectorAddress":0x08080000},"backup":{
            "parameters":{"address":0x080A0000,"maxBytes":131072},
            "calibration":{"address":0x080C0000,"maxBytes":131072},
            "logs":{"address":0x080E0000,"maxBytes":131072}
        },"preserved":[{"address":0x08000000,"maxBytes":131072}]}
    })
}

#[test]
fn flash_matches_the_selected_project_and_protects_other_partitions() {
    let ld = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
    ));
    let kw = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
    ));
    assert_eq!(ld.connection.flash_address.as_deref(), Some("0x08020000"));
    let file = Path::new("cm7.bin");
    let mut m = manifest(&ld);
    let fw = Firmware::from_manifest(&ld, file, &m).unwrap();
    assert_eq!(fw.address, 0x08020000);
    for sector in [0, 5, 6, 7] {
        let start = 0x08000000 + sector * 0x20000;
        assert!(
            ld.protected_ranges()
                .unwrap()
                .iter()
                .any(|range| range.contains(&start))
        );
        assert!(fw.protected.iter().any(|range| range.contains(&start)));
    }
    assert!(Firmware::from_manifest(&kw, file, &m).is_err());
    assert!(Firmware::from_manifest(&kw, file, &manifest(&kw)).is_ok());
    m["artifacts"][0]["loadAddress"] = json!(0x08000000);
    assert!(Firmware::from_manifest(&ld, file, &m).is_err());
    m["artifacts"][0]["loadAddress"] = json!(fw.address);
    m["projectFingerprint"] = json!("old");
    assert!(Firmware::from_manifest(&ld, file, &m).is_err());
}

#[test]
fn external_loader_rejects_old_and_missing_vectors_before_flashing() {
    let p = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
    ));
    let path = Path::new("cm7.bin");
    let mut m = manifest(&p);
    let fw = Firmware::from_manifest(&p, path, &m).unwrap();
    let vector = fw.boot_vector.unwrap();
    assert_eq!(vector, 0x0808_0000);
    m["identity"]["bootVectorAddress"] = Value::Null;
    m["flashLayout"]["cm7"]["bootVectorAddress"] = Value::Null;
    assert!(Firmware::from_manifest(&p, path, &m).is_err());
    let bytes = [0x2001_6c88u32.to_le_bytes(), fw.entry.to_le_bytes()].concat();
    let mut segments = vec![Segment {
        address: fw.address,
        bytes: bytes.clone(),
    }];
    assert!(fw.check_vectors(vector, &segments).is_err());
    segments.push(Segment {
        address: vector,
        bytes,
    });
    fw.check_vectors(vector, &segments).unwrap();
    for offset in [0, 4] {
        segments[1].bytes[offset] ^= 8;
        assert!(fw.check_vectors(vector, &segments).is_err());
        segments[1].bytes[offset] ^= 8;
    }
}

#[test]
fn require_the_expected_build_entry_and_valid_boot_before_applying_parameters() {
    let p = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
    ));
    let fw = Firmware::from_manifest(&p, Path::new("cm7.bin"), &manifest(&p)).unwrap();
    let mut id = [0; 64];
    for (i, num) in [
        (0, 0x42415641u32),
        (1, 1),
        (2, 64),
        (12, 7),
        (13, !7),
        (14, fw.entry),
    ] {
        id[i * 4..i * 4 + 4].copy_from_slice(&num.to_le_bytes());
    }
    assert!(fw.check_identity(&id).is_err());
    id[16..48].copy_from_slice(&fw.build);
    assert_eq!(fw.check_identity(&id).unwrap(), 7);
    for offset in [0, 16, 48, 52, 56] {
        id[offset] ^= 1;
        assert!(fw.check_identity(&id).is_err());
        id[offset] ^= 1;
    }
}

#[test]
fn erase_backup_validates_region_connection_and_storage_range() {
    let mut state = RtlinkDaemonState::new(None, None);
    state.profile = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
    ));
    assert!(erase_backup(&mut state, &json!({"region": 9}), &|_| {}).is_err());
    assert!(erase_backup(&mut state, &json!({"region": 0}), &|_| {}).is_err());
    state.connected = true;
    state.transport = "can".into();
    assert!(erase_backup(&mut state, &json!({"region": 0}), &|_| {}).is_err());
    state.transport = "debugger".into();
    assert!(erase_backup(&mut state, &json!({"region": 1}), &|_| {}).is_err());

    let ranges = vec![
        0x0800_0000..0x0802_0000,
        0x080A_0000..0x080C_0000,
        0x080C_0000..0x080E_0000,
        0x080E_0000..0x0810_0000,
        0x0810_0000..0x0820_0000,
    ];
    let filtered = protected_for_backup_erase(ranges.clone(), 0x080C_0000, 0x2_0000).unwrap();
    assert_eq!(
        filtered,
        vec![
            0x0800_0000..0x0802_0000,
            0x080A_0000..0x080C_0000,
            0x080E_0000..0x0810_0000,
            0x0810_0000..0x0820_0000,
        ]
    );
    let kept = protected_for_backup_erase(ranges, 0x0800_0000, 0x1_0000).unwrap();
    assert!(kept.contains(&(0x0800_0000..0x0802_0000)));
}

#[test]
fn flash_partition_options_default_and_toggle_via_conn_set() {
    let mut state = RtlinkDaemonState::new(None, None);
    assert!(state.flash_overwrite_parameters);
    assert!(!state.flash_clear_calibration);
    assert!(!state.flash_clear_logs);
    let initial = state.build_full_state();
    assert_eq!(
        initial["connection"]["flashOptions"],
        json!(["overwrite_parameters"])
    );
    assert_eq!(
        initial["connection"]["flashOverwriteParameters"],
        json!(true)
    );
    assert_eq!(initial["connection"]["flashClearCalibration"], json!(false));
    assert_eq!(initial["connection"]["flashClearLogs"], json!(false));
    let fp_before = initial["fullRevision"].clone();

    let resp = execute_state_action(
        &mut state,
        "device.configure",
        &json!({ "flashOptions": ["clear_calibration", "clear_logs"] }),
    )
    .unwrap();
    assert!(!state.flash_overwrite_parameters);
    assert!(state.flash_clear_calibration);
    assert!(state.flash_clear_logs);
    assert_eq!(
        resp["connection"]["flashOptions"],
        json!(["clear_calibration", "clear_logs"])
    );
    assert_eq!(resp["connection"]["flashOverwriteParameters"], json!(false));
    assert_eq!(resp["connection"]["flashClearCalibration"], json!(true));
    assert_eq!(resp["connection"]["flashClearLogs"], json!(true));
    assert_ne!(resp["fullRevision"], fp_before);

    let resp_individual = execute_state_action(
        &mut state,
        "device.configure",
        &json!({
            "flashOverwriteParameters": true,
            "flashClearCalibration": false
        }),
    )
    .unwrap();
    assert!(state.flash_overwrite_parameters);
    assert!(!state.flash_clear_calibration);
    assert!(state.flash_clear_logs);
    assert_eq!(
        resp_individual["connection"]["flashOptions"],
        json!(["overwrite_parameters", "clear_logs"])
    );

    let ld = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
    ));
    let fw = Firmware::from_manifest(&ld, Path::new("cm7.bin"), &manifest(&ld)).unwrap();
    assert!(fw.erase_regions(false, false).is_empty());
    assert_eq!(
        fw.erase_regions(true, false),
        vec![0x080C_0000..0x080E_0000]
    );
    assert_eq!(
        fw.erase_regions(false, true),
        vec![0x080E_0000..0x0810_0000]
    );
    assert_eq!(
        fw.erase_regions(true, true),
        vec![0x080C_0000..0x080E_0000, 0x080E_0000..0x0810_0000]
    );
}

#[test]
fn missing_boot_identity_reports_blank_external_bootloader_sector() {
    let ld = profile(include_bytes!(
        "../../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
    ));
    let fw = Firmware::from_manifest(&ld, Path::new("cm7.bin"), &manifest(&ld)).unwrap();
    let msg = fw
        .diagnose_missing_boot_identity(|addr, out| {
            assert_eq!(addr, 0x0800_0000);
            out.fill(0xFF);
            Ok(())
        })
        .expect("blank loader diagnostic");
    assert!(msg.contains("0x08000000"));
    assert!(msg.contains("Bootloader"));
    assert!(
        fw.diagnose_missing_boot_identity(|_, out| {
            out.copy_from_slice(&[0x00, 0x00, 0x02, 0x20, 0x01, 0x04, 0x00, 0x08]);
            Ok(())
        })
        .is_none()
    );
}
