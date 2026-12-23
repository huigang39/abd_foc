use super::*;

#[test]
fn adhoc_entries_preserve_aliases_and_transport_defaults() {
    let ram = ObjectEntry::parse_adhoc("gain=mem:0x2000:u16:be", None, None).unwrap();
    assert_eq!(ram.key(), "gain");
    assert_eq!(ram.address.as_deref(), Some("0x2000"));
    assert!(ram.writable && !ram.little_endian && ram.scale == 1.0);
    let bus = ObjectEntry::parse_adhoc("0x6041", Some(TransportKind::Ethercat), None).unwrap();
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
        kp.resolve_for_transport(Some(TransportKind::Jlink), None)
            .unwrap(),
        ResolvedBinding::Memory {
            address: 0x2400_0100,
            scalar: ScalarType::F32,
            little_endian: true,
        }
    );
    assert_eq!(
        kp.resolve_for_transport(Some(TransportKind::Ethercat), None)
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
