use super::*;

#[test]
fn adhoc_entries_preserve_aliases_and_transport_defaults() {
    let ram = ObjectEntry::parse_adhoc("gain=mem:0x2000:u16:be", None, None).unwrap();
    assert_eq!(ram.key(), "gain");
    assert_eq!(ram.address.as_deref(), Some("0x2000"));
    assert!(ram.writable && !ram.little_endian && ram.scale == 1.0);
    let bus = ObjectEntry::parse_adhoc("0x6041", Some(TransportKind::Ethernet), None).unwrap();
    assert_eq!(bus.index.as_deref(), Some("0x6041:0x00"));
    assert_eq!(bus.data_type, "u32");
    assert!(ObjectEntry::parse_adhoc("0x6041:0x100", None, None).is_err());
    let symbol = ObjectEntry::parse_adhoc("velocity=axis.velocity", None, None).unwrap();
    assert_eq!(symbol.key(), "velocity");
    assert_eq!(symbol.symbol.as_deref(), Some("axis.velocity"));
    assert_eq!(symbol.data_type, "f32");
}

#[test]
fn profile_overrides_replace_by_key_and_append_unnamed_panels() {
    let profile: DeviceProfile = serde_json::from_value(json!({
        "sdo": [{"id":"gain","name":"old"}, {"name":"rate"}],
        "pdo": {"txpdo":[{"name":"velocity"}]},
        "panels":[{"id":"status"}, {}],
        "custom": {
            "sdo":[{"id":"gain","name":"new"}, {"name":"bias"}],
            "txpdo":[{"name":"velocity","unit":"rad/s"}],
            "rxpdo":[{"name":"target"}],
            "panels":[{"id":"status","revision":2}, {}],
            "workflows":[{"id":"zero"}]
        }
    }))
    .unwrap();
    let profile = profile.normalized().normalized();
    assert_eq!(
        profile
            .sdo
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["new", "rate", "bias"]
    );
    assert_eq!(profile.pdo.txpdo[0].unit.as_deref(), Some("rad/s"));
    assert_eq!(profile.pdo.rxpdo[0].key(), "target");
    assert_eq!(
        profile.panels,
        [json!({"id":"status","revision":2}), json!({}), json!({})]
    );
    assert_eq!(profile.workflows, [json!({"id":"zero"})]);
}

#[test]
fn unified_profile_resolves_dual_jlink_and_ethercat_bindings() {
    let raw = r#"{
        "name": "dual_drive",
        "connection": { "device": "STM32H745II", "interface": "swd", "speedKhz": 8000 },
        "sdo": [
            {
                "id": "kp",
                "name": "比例增益",
                "address": "0x24000100",
                "index": "0x2001:0x01",
                "type": "f32",
                "min": 0.0,
                "max": 50.0,
                "writable": true
            },
            {
                "id": "mode",
                "name": "运行模式",
                "address": "0x24000104",
                "index": "0x6060:0x00",
                "type": "u8",
                "enumLabels": { "0": "关闭", "1": "闭环" }
            }
        ],
        "pdo": {
            "defaultHz": 1000,
            "txpdo": [
                { "id": "iq_a", "name": "电流", "address": "0x3800019C", "index": "0x6077:0x00", "type": "f32" }
            ],
            "rxpdo": [
                { "id": "iq_ref", "name": "目标电流", "address": "0x38000120", "index": "0x6071:0x00", "type": "f32" }
            ]
        }
    }"#;
    let profile: DeviceProfile = serde_json::from_str(raw).unwrap();
    assert_eq!(profile.sdo.len(), 2);
    assert_eq!(profile.pdo.txpdo.len(), 1);
    assert_eq!(profile.pdo.rxpdo.len(), 1);

    let kp = profile.find_sdo("kp").unwrap();
    assert_eq!(
        kp.resolve_for_transport(Some(TransportKind::Debugger), None)
            .unwrap(),
        ResolvedBinding::Memory {
            address: 0x2400_0100,
            scalar: ScalarType::F32,
            little_endian: true,
        }
    );
    assert_eq!(
        kp.resolve_for_transport(Some(TransportKind::Ethernet), None)
            .unwrap(),
        ResolvedBinding::BusObject {
            index: 0x2001,
            subindex: 0x01,
            scalar: ScalarType::F32,
        }
    );

    let adhoc_mem = ObjectEntry::parse_adhoc("0x20000100:f32", None, None).unwrap();
    assert_eq!(adhoc_mem.address.as_deref(), Some("0x20000100"));
    assert_eq!(adhoc_mem.data_type, "f32");

    let adhoc_coe = ObjectEntry::parse_adhoc("0x6041:0x00:u16", None, None).unwrap();
    assert_eq!(adhoc_coe.index.as_deref(), Some("0x6041:0x00"));
    assert_eq!(adhoc_coe.data_type, "u16");
}

#[test]
fn bitfield_u64_small_float_hex_and_exclusive_min_behave_accurately() {
    let neg_bf: ObjectEntry = serde_json::from_value(json!({
        "id": "sw_nibble",
        "name": "StatusNibble",
        "type": "i16",
        "binding": { "bitShift": 4, "bitMask": 15 }
    }))
    .unwrap();
    assert_eq!(neg_bf.raw_to_physical(-1.0), 15.0);
    assert_eq!(neg_bf.raw_to_physical(-17.0), 14.0);

    let u64_entry: ObjectEntry = serde_json::from_value(json!({
        "id": "big_u64",
        "name": "Counter64",
        "type": "u64"
    }))
    .unwrap();
    let big = 1u64 << 63;
    assert_eq!(u64_entry.format_value(big as f64).as_u64(), Some(big));

    let neg_hex: ObjectEntry = serde_json::from_value(json!({
        "id": "signed_hex",
        "name": "SignedHex",
        "type": "i16",
        "format": "hex"
    }))
    .unwrap();
    assert_eq!(neg_hex.format_value(-1.0), json!("0xFFFF"));

    let inertia: ObjectEntry = serde_json::from_value(json!({
        "id": "rotor_inertia",
        "name": "RotorInertia",
        "type": "f32",
        "min": 0.0,
        "exclusiveMin": true
    }))
    .unwrap();
    let small = f64::from(3.5e-7_f32);
    let formatted = inertia.format_value(small).as_f64().unwrap();
    assert!((formatted - 3.5e-7).abs() < 1e-13);
    assert_eq!(inertia.format_value(f64::from(0.1_f32)), json!(0.1));
    assert!(inertia.parse_input_value("0").is_err());
    assert!(inertia.parse_input_value("-1e-6").is_err());
    assert!(inertia.parse_input_value("3.5e-7").is_ok());
}
