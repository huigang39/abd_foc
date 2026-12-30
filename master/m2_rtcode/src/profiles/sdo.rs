use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

const PAGES: [&str; 13] = [
    "actuator",
    "board",
    "algo-current",
    "algo-control",
    "algo-modulation",
    "algo-observer",
    "algo-compensator",
    "algo-filter",
    "algo-calibration",
    "app-scheduler",
    "app-state",
    "app-communication",
    "app-fault",
];

pub(crate) fn page_base(page: &str) -> Option<u16> {
    PAGES
        .iter()
        .position(|&p| p == page)
        .map(|i| ((i + 1) as u16) << 12)
}

fn section_matches_index(page: &str, index: u16) -> bool {
    match page {
        "other" => (0xDF00..=0xDFFF).contains(&index),
        "calibration-data" => (0xE000..=0xEFFF).contains(&index),
        _ => page_base(page) == Some(index & 0xf000),
    }
}

pub(crate) struct SdoEntry {
    page: String,
    display_page: Option<String>,
    title: String,
    pub field: Option<String>,
    profile: Option<String>,
}

pub(crate) fn catalog() -> &'static BTreeMap<u16, SdoEntry> {
    static TABLE: OnceLock<BTreeMap<u16, SdoEntry>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let sections: Vec<Value> =
            serde_json::from_str(include_str!("../../../shared/catalog/sdo.json"))
                .expect("SDO catalog");
        let mut table = BTreeMap::new();
        let mut previous = 0;
        for section in sections {
            let page = section["page"].as_str().unwrap();
            let display_page = section["displayPage"].as_str();
            assert!(display_page.is_none_or(|id| PAGES.contains(&id)));
            let title = section["title"].as_str().unwrap();
            for item in section["items"].as_array().unwrap() {
                let index = u16::from_str_radix(item["index"].as_str().unwrap(), 16).unwrap();
                assert!(
                    index > previous && section_matches_index(page, index),
                    "invalid SDO index {index:04X}"
                );
                assert!(
                    index >= 0xDF00 || item["field"].as_str().is_some_and(|s| !s.is_empty()),
                    "parameter SDO {index:04X} must bind a configuration field"
                );
                previous = index;
                let entry = SdoEntry {
                    page: page.into(),
                    display_page: display_page.map(str::to_owned),
                    title: title.into(),
                    field: item["field"].as_str().map(str::to_owned),
                    profile: item["profile"].as_str().map(str::to_owned).or_else(|| {
                        item["field"]
                            .as_str()
                            .filter(|key| !key.starts_with('$'))
                            .map(|key| format!("{page}.{key}"))
                    }),
                };
                assert!(
                    table.insert(index, entry).is_none(),
                    "duplicate SDO index {index:04X}"
                );
            }
        }
        table
    })
}

pub(crate) fn order_preview(mut rows: Vec<Value>) -> Vec<Value> {
    let table = catalog();
    for row in &mut rows {
        let index = row["sdoId"].as_u64().unwrap() as u16;
        let param = &table[&index];
        row["id"] = json!(format!("sdo.{index:04X}"));
        row["index"] = json!(format!("0x{index:04X}"));
        row["moduleId"] = json!(param.display_page.as_ref().unwrap_or(&param.page));
        row["group"] = json!(param.title);
        if matches!(index, 0x6101 | 0x6102) {
            let options = if index == 0x6102 {
                json!({"0":"强拖","1":"高频注入"})
            } else {
                json!({"1":"磁链","2":"滑模"})
            };
            row["options"] = options;
            row["integer"] = json!(true);
        }
        if row["integer"] == true
            && row["options"].is_object()
            && let Some(n) = row["value"].as_f64().filter(|n| n.fract() == 0.)
        {
            row["value"] = json!(n as i64);
        }
        if let Some(field) = &param.field {
            row["field"] = json!(field);
        }
        if let Some(profile) = &param.profile {
            row["profileId"] = json!(profile);
        }
    }
    rows.sort_unstable_by_key(|row| row["sdoId"].as_u64());
    rows
}

type Fields = HashMap<String, String>;

fn annotate(fields: &mut Value, prefix: &str, indices: &Fields) {
    for field in fields.as_array_mut().into_iter().flatten() {
        let Some(key) = field["key"].as_str() else {
            continue;
        };
        if let Some(index) = indices.get(&format!("{prefix}.{key}")) {
            field["sdoIndex"] = json!(index);
        }
    }
}

pub(crate) fn annotate_configuration(state: &mut Value) {
    let mut indices = Fields::new();
    let mut paths = json!({});
    for row in state["sdoPreview"].as_array().into_iter().flatten() {
        let Some(field) = row["field"].as_str() else {
            continue;
        };
        if field.starts_with('$') {
            paths[field] = row["index"].clone();
            continue;
        }
        let module = row["moduleId"].as_str().unwrap();
        let index = row["index"].as_str().unwrap();
        indices
            .entry(format!("{module}.{field}"))
            .and_modify(|s| {
                s.push('\n');
                s.push_str(index);
            })
            .or_insert_with(|| index.to_owned());
    }
    state["sdoFieldIndices"] = paths;
    let min_card_sdo = |item: &Value| {
        item["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["sdoIndex"].as_str())
            .flat_map(str::lines)
            .filter_map(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
            .min()
            .unwrap_or(u32::MAX)
    };
    for module in state["moduleCatalog"].as_array_mut().into_iter().flatten() {
        let id = module["id"].as_str().unwrap().to_owned();
        annotate(&mut module["params"], &id, &indices);
        if let Some(children) = module["children"].as_array_mut() {
            for child in children.iter_mut() {
                let prefix = format!("{id}.{}", child["type"].as_str().unwrap_or(""));
                annotate(&mut child["fields"], &prefix, &indices);
            }
            children.sort_by_key(&min_card_sdo);
        }
    }
    if let Some(cards) = state["faultThresholdCards"].as_array_mut() {
        for card in cards.iter_mut() {
            let prefix = format!("app-fault.{}", card["kind"].as_str().unwrap_or(""));
            annotate(&mut card["fields"], &prefix, &indices);
        }
        cards.sort_by_key(&min_card_sdo);
    }
    let sensorless = &mut state["sensorlessFields"];
    annotate(sensorless, "algo-observer", &indices);
    let field_paths = state["sdoFieldIndices"].clone();
    if let Some(pin_fields) = state["pinFields"].as_array_mut() {
        for field in pin_fields {
            if let Some(slot) = field["sdoSlot"].as_str()
                && let Some(index) = field_paths.get(slot).and_then(Value::as_str)
            {
                field["sdoIndex"] = json!(index);
            }
        }
    }
    if let Some(schedule_rows) = state["scheduleRows"].as_array_mut() {
        for row in schedule_rows {
            let Some(id) = row["id"].as_str() else {
                continue;
            };
            let p_idx = field_paths
                .get(format!("$sched/{id}/priority"))
                .and_then(Value::as_str);
            let f_idx = field_paths
                .get(format!("$sched/{id}/frequencyHz"))
                .and_then(Value::as_str);
            if let Some(p) = p_idx {
                row["prioritySdoIndex"] = json!(p);
            }
            if let Some(f) = f_idx {
                row["frequencySdoIndex"] = json!(f);
            }
            let combined = match (p_idx, f_idx) {
                (Some(p), Some(f)) => format!("{p} / {f}"),
                (Some(p), None) => p.to_owned(),
                (None, Some(f)) => f.to_owned(),
                (None, None) => String::new(),
            };
            if !combined.is_empty() {
                row["sdoIndex"] = json!(combined);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_prefixes_follow_configuration_navigation() {
        let doc: Value =
            serde_json::from_str(include_str!("../../../workbench/workbench.rtstudio.json"))
                .unwrap();
        let pages = doc["workspaces"][0]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .flat_map(|group| group["items"].as_array().unwrap())
            .map(|item| item["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(pages, PAGES);
        for (&id, param) in catalog() {
            assert!(
                section_matches_index(&param.page, id),
                "invalid SDO index {id:04X}"
            );
        }
    }

    #[test]
    fn indices_are_strictly_monotonic_and_unified() {
        let table = catalog();
        let mut prev = 0u16;
        for &id in table.keys() {
            assert!(id > prev);
            prev = id;
        }
    }
}
