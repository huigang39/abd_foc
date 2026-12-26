use crate::generator;
use serde_json::{Value, json};
use std::{path::Path, sync::LazyLock};

static EMBEDDED_SDO_CATALOG: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../shared/catalog/sdo.json"))
        .expect("bundled sdo.json")
});

pub fn sdo_catalog(root: &Path) -> Result<Value, String> {
    let default_root = crate::workspace_root();
    if root == default_root
        || root
            .canonicalize()
            .ok()
            .zip(default_root.canonicalize().ok())
            .is_some_and(|(a, b)| a == b)
    {
        return Ok(EMBEDDED_SDO_CATALOG.clone());
    }
    let shared = root.join("master/shared/catalog/sdo.json");
    let path = if shared.is_file() {
        shared
    } else {
        let local = root.join("catalog/sdo.json");
        if !local.is_file() {
            return Ok(EMBEDDED_SDO_CATALOG.clone());
        }
        local
    };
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

    let compact = crate::project_schema::compact_project(&view);
    let txpdo: Vec<Value> = profile["pdo"]["txpdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let binding = &entry["binding"];
            json!({
                "key": entry["name"],
                "id": entry["id"],
                "type": entry["type"],
                "unit": entry["unit"],
                "mailboxOffset": binding["mailboxOffset"],
                "ethercat": binding["ethercat"],
                "canfd": binding["canfd"],
            })
        })
        .collect();

    let rxpdo: Vec<Value> = profile["pdo"]["rxpdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let binding = &entry["binding"];
            json!({
                "key": entry["name"],
                "id": entry["id"],
                "type": entry["type"],
                "unit": entry["unit"],
                "writable": entry["writable"],
                "mailboxOffset": binding["mailboxOffset"],
                "ethercat": binding["ethercat"],
                "canfd": binding["canfd"],
            })
        })
        .collect();

    let sdo_entries: Vec<Value> = profile["sdo"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let binding = &entry["binding"];
            let raw_index = binding["index"].as_str().unwrap_or("");
            let (index, subindex) = match raw_index.split_once(':') {
                Some((idx, sub)) => (json!(idx), json!(sub)),
                None => (binding["index"].clone(), json!("0x00")),
            };
            json!({
                "key": entry["name"],
                "id": entry["id"],
                "index": index,
                "subindex": subindex,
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
        "board": compact["board"]["presetId"],
        "mailbox": profile["connection"]["mailbox"],
        "sdoMailboxAddress": profile["connection"]["sdoMailboxAddress"],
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
        assert_eq!(doc["ethercatProtocol"]["txBytes"], 468);
    }
}
