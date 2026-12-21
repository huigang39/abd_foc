use super::*;

#[test]
fn psc3_preserves_image_sectors_when_saving_and_reopening() {
    let legacy = json!({
        "schema": SCHEMA_V3,
        "schemaVersion": 3,
        "board": {"mcu": "PSC3M5"},
        "actuator": {},
        "firmware": {"memory": {"placementMode": "firmware", "placements": {}}}
    });
    let mut internal = expand_v3_to_internal(&legacy);
    let expected = &crate::configuration::mcu_definition("PSC3M5")["memory"]["firmware"];
    assert_eq!(internal["memory"]["firmware"], *expected);
    let image = json!({"bankId": "flash", "sectorIds": ["s0", "s1", "s2"], "budgetKiB": 48});
    internal["memory"]["firmware"]["cm33"] = image.clone();
    let mut saved = compact_to_v3(&internal);
    assert_eq!(
        saved["firmware"]["memory"]["coreImages"]["cm33"]["sectorRange"],
        json!(["s0", "s2"])
    );
    let reopened = expand_v3_to_internal(&saved);
    assert_eq!(reopened["memory"]["firmware"]["cm33"], image);
    saved["firmware"]["memory"]["coreImages"] = json!({});
    assert_eq!(
        expand_v3_to_internal(&saved)["memory"]["firmware"],
        json!({})
    );
    saved["firmware"]["memory"]["placementMode"] = json!("layers");
    assert!(
        expand_v3_to_internal(&saved)["memory"]
            .get("firmware")
            .is_none()
    );
}

#[test]
fn yita_100p_v3_validates_strict_and_preserves_custom_blocks() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let yita_path = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let raw: Value =
        serde_json::from_slice(&std::fs::read(&yita_path).expect("read YITA_100P.rtcode.json"))
            .expect("parse YITA_100P.rtcode.json");
    assert!(
        is_v3(&raw),
        "YITA_100P.rtcode.json must be actuator-project/v3"
    );

    let inspect_res = crate::commands::run(
        &[
            "inspect".into(),
            "--project".into(),
            yita_path.display().to_string(),
            "--strict".into(),
        ],
        None,
    )
    .expect("strict inspect passes on v3 YITA_100P");
    assert_eq!(inspect_res["supported"], true);
    assert_eq!(inspect_res["sourceReady"], true);

    let tmp = tempfile::tempdir().unwrap();
    let view = crate::build_view(&raw);
    let profiles = crate::rtlink_profile::write_companion_profiles(tmp.path(), &view).unwrap();
    let (link_p, scope_p) = (profiles.link_path, profiles.scope_path);

    let mut link_doc: Value = serde_json::from_slice(&std::fs::read(&link_p).unwrap()).unwrap();
    assert_eq!(link_doc["diagnostics"]["polePairs"], 14);
    link_doc["custom"]["sdo"] = json!([{"id": "user.gain", "name": "user_gain"}]);
    std::fs::write(&link_p, serde_json::to_vec_pretty(&link_doc).unwrap()).unwrap();

    let mut scope_doc: Value = serde_json::from_slice(&std::fs::read(&scope_p).unwrap()).unwrap();
    scope_doc["custom"]["channels"] = json!([{"id": "user_ch", "label": "自定义通道"}]);
    std::fs::write(&scope_p, serde_json::to_vec_pretty(&scope_doc).unwrap()).unwrap();

    crate::rtlink_profile::write_companion_profiles(tmp.path(), &view).unwrap();
    let link_after: Value = serde_json::from_slice(&std::fs::read(&link_p).unwrap()).unwrap();
    let scope_after: Value = serde_json::from_slice(&std::fs::read(&scope_p).unwrap()).unwrap();
    assert_eq!(link_after["custom"]["sdo"][0]["id"], "user.gain");
    assert_eq!(scope_after["custom"]["channels"][0]["id"], "user_ch");
}
#[test]
fn extension_values_round_trip_without_requiring_the_provider() {
    let mut internal = crate::configuration::load_empty_template();
    internal["extensions"] = serde_json::json!({"notch":{"hz":123.5,"enable":false}});
    let saved = super::compact_to_v3(&internal);
    assert_eq!(saved["firmware"]["extensions"], internal["extensions"]);
    assert_eq!(
        super::expand_v3_to_internal(&saved)["extensions"],
        internal["extensions"]
    );
}
