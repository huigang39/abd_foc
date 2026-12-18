use rtlink_transport::{
    DeviceProfile, MemoryVariable, ScalarType, TransportKind, profile::ResolvedBinding,
};
use rtscope_cli as rtscope;
use std::sync::Arc;

#[test]
fn v3_yita_rtlink_profile_resolves_3_mode_bindings() {
    let path = crate::project_profiles::yita_dir().join("YITA_100P.rtlink.json");
    let prof = DeviceProfile::load_from_path(&path).expect("load YITA_100P.rtlink.json");
    assert_eq!(prof.schema.as_deref(), Some("rtlink-profile/v3"));
    assert_eq!(
        prof.companion_scope_profile.as_deref(),
        Some("YITA_100P.rtscope.json")
    );
    let mbox = prof.mailbox_base_address().expect("mailbox base");
    assert_eq!(mbox, 0xF020_0000);

    let iq = prof.find_any("iq_a").expect("find iq_a txpdo");
    assert_eq!(
        iq.resolve_for_transport_with_mailbox(Some(TransportKind::Jlink), None, Some(mbox))
            .unwrap(),
        ResolvedBinding::Memory {
            address: 0xF020_0000 + iq.effective_mailbox_offset().unwrap_or(0),
            scalar: ScalarType::F32,
            little_endian: true,
        }
    );
    let mut iq_with_sym = iq.clone();
    iq_with_sym.symbol = Some("g_pdo_tx.iq_a".into());
    let fake_syms = vec![Arc::new(MemoryVariable {
        id: 1,
        name: "g_pdo_tx.iq_a".into(),
        address: 0x0008_1234,
        scalar: ScalarType::F32,
        little_endian: true,
    })];
    assert_eq!(
        iq_with_sym
            .resolve_for_transport_with_mailbox(
                Some(TransportKind::Jlink),
                Some(&fake_syms),
                Some(mbox),
            )
            .unwrap(),
        ResolvedBinding::Memory {
            address: 0x0008_1234,
            scalar: ScalarType::F32,
            little_endian: true,
        }
    );
    assert_eq!(
        iq.resolve_for_transport_with_mailbox(Some(TransportKind::Ethercat), None, Some(mbox))
            .unwrap(),
        ResolvedBinding::BusObject {
            index: 0x2601,
            subindex: 0x03,
            scalar: ScalarType::F32,
        }
    );
}

#[test]
fn scope_loads_the_companion_declared_by_the_device_profile() {
    let dir = crate::project_profiles::yita_dir();
    let link = DeviceProfile::load_from_path(&dir.join("YITA_100P.rtlink.json")).unwrap();
    let mut state = rtscope::daemon::RtscopeDaemonState::new(2048, 4.0);
    let file = dir.join(link.companion_scope_profile.as_deref().unwrap());
    state.load_profile_from_path(&file).unwrap();
    let scope = state.profile.as_ref().unwrap();
    assert_eq!(scope.name, "YITA_100P");
    let channel = |id: &str| scope.channels.iter().any(|c| c.id == id);
    let mut trigger_found = false;
    for tab in &scope.preset_tabs {
        for id in &tab.channels {
            assert!(channel(id), "{} missing channel {id}", tab.id);
        }
        if let Some(id) = tab.trigger.as_ref().and_then(|t| t.channel.as_deref()) {
            assert!(channel(id), "{} missing trigger {id}", tab.id);
            assert!(link.find_any(id).is_some(), "unbound trigger {id}");
            trigger_found = true;
        }
    }
    assert!(trigger_found);
}
