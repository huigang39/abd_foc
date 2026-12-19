use crate::generator;
use serde_json::{Value, json};
use std::path::Path;

pub fn sdo_catalog(root: &Path) -> Result<Value, String> {
    let path = root.join("catalog").join("sdo.json");
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("无法读取 SDO 字典目录 {}: {e}", path.display()))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| format!("解析 SDO 字典目录 {} 失败: {e}", path.display()))
}

pub fn project_contract(configuration: &Value) -> Result<Value, String> {
    let mut cfg = configuration.clone();
    crate::firmware_policy::initialize(&mut cfg);
    let view = crate::build_view(&cfg);
    let profile = crate::rtlink_profile::build_rtlink_profile(&view, None);
    let flash_layout = generator::flash::resolve(&view)?;

    let txpdo: Vec<Value> = profile["pdo"]["txpdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            json!({
                "key": entry["key"],
                "id": entry["id"],
                "type": entry["type"],
                "unit": entry["unit"],
                "mailboxOffset": entry["mailboxOffset"],
                "ethercat": entry["ethercat"],
                "canfd": entry["canfd"],
            })
        })
        .collect();

    let rxpdo: Vec<Value> = profile["pdo"]["rxpdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            json!({
                "key": entry["key"],
                "id": entry["id"],
                "type": entry["type"],
                "unit": entry["unit"],
                "writable": entry["writable"],
                "mailboxOffset": entry["mailboxOffset"],
                "ethercat": entry["ethercat"],
                "canfd": entry["canfd"],
            })
        })
        .collect();

    let sdo_entries: Vec<Value> = profile["sdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            json!({
                "key": entry["key"],
                "id": entry["id"],
                "index": entry["index"],
                "subindex": entry["subindex"],
                "type": entry["type"],
                "writable": entry["writable"],
                "min": entry["min"],
                "max": entry["max"],
            })
        })
        .collect();

    let workflows: Vec<Value> = profile["workflows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|wf| {
            json!({
                "id": wf["id"],
                "title": wf["title"],
                "completedMask": wf["completedMask"],
                "readyValue": wf["poll"]["readyValue"],
                "requiresConfirm": wf["requiresConfirm"],
            })
        })
        .collect();

    Ok(json!({
        "name": view["name"],
        "mcu": view["target"]["mcu"],
        "board": view["boardPresetId"],
        "mailbox": profile["connection"]["mailbox"],
        "parametersAddress": profile["connection"]["parametersAddress"],
        "canfd": profile["connection"]["canfd"],
        "txpdo": txpdo,
        "rxpdo": rxpdo,
        "sdo": sdo_entries,
        "workflows": workflows,
        "flashLayout": flash_layout,
    }))
}

pub fn export_contracts(root: &Path, project_cfg: Option<&Value>) -> Result<Value, String> {
    let mut doc = json!({
        "schemaVersion": 1,
        "sdoCatalog": sdo_catalog(root)?,
        "ethercatProtocol": generator::ethercat::protocol(),
    });
    if let Some(cfg) = project_cfg {
        doc["project"] = project_contract(cfg)?;
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contracts_export_includes_sdo_catalog_and_ethercat_protocol() {
        let root = crate::workspace_root();
        let doc = export_contracts(&root, None).expect("contracts export");
        assert_eq!(doc["schemaVersion"], 1);
        assert!(doc["sdoCatalog"].as_array().is_some_and(|a| !a.is_empty()));
        assert_eq!(doc["ethercatProtocol"]["rxBytes"], 244);
        assert_eq!(doc["ethercatProtocol"]["txBytes"], 428);
    }
}
