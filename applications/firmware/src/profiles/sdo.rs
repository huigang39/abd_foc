use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

const PAGES: [&str; 13] = [
    "actuator",
    "board",
    "algo-current",
    "app-control",
    "algo-modulation",
    "algo-observer",
    "algo-filter",
    "algo-compensator",
    "app-calibration",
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

pub(crate) struct Parameter {
    pub index: u16,
    page: String,
    display_page: Option<String>,
    title: String,
    field: Option<String>,
    profile: Option<String>,
}

pub(crate) fn catalog() -> &'static BTreeMap<u16, Parameter> {
    static TABLE: OnceLock<BTreeMap<u16, Parameter>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let sections: Vec<Value> =
            serde_json::from_str(include_str!("../../../../catalog/sdo.json"))
                .expect("SDO catalog");
        let mut table = BTreeMap::new();
        let mut previous = 0;
        for section in sections {
            let page = section["page"].as_str().unwrap();
            // Keep the wire index in its original namespace when a readback moves in the UI.
            let display_page = section["displayPage"].as_str();
            assert!(display_page.is_none_or(|id| PAGES.contains(&id)));
            let title = section["title"].as_str().unwrap();
            for item in section["items"].as_array().unwrap() {
                let code =
                    |name: &str| u16::from_str_radix(item[name].as_str().unwrap(), 16).unwrap();
                let index = code("index");
                let storage = code("storage");
                assert!(
                    index > previous && storage != 0 && page_base(page) == Some(index & 0xf000),
                    "invalid SDO index {index:04X}"
                );
                previous = index;
                let entry = Parameter {
                    index,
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
                    table.insert(storage, entry).is_none(),
                    "duplicate storage key {storage:04X}"
                );
            }
        }
        table
    })
}

pub(crate) fn order_preview(mut rows: Vec<Value>) -> Vec<Value> {
    let table = catalog();
    for row in &mut rows {
        let storage = row
            .as_object_mut()
            .unwrap()
            .remove("storage")
            .unwrap()
            .as_u64()
            .unwrap() as u16;
        let param = &table[&storage];
        let index = param.index;
        row["parameterId"] = json!(index);
        row["id"] = json!(format!("param.{index:04X}"));
        row["index"] = json!(format!("0x{index:04X}"));
        row["moduleId"] = json!(param.display_page.as_ref().unwrap_or(&param.page));
        row["group"] = json!(param.title);
        if matches!(storage, 0x6601 | 0x6602) {
            let mut options = if storage == 0x6601 {
                json!({"0":"强拖","1":"高频注入"})
            } else {
                json!({"1":"磁链","2":"滑模"})
            };
            let lo = row["min"].as_f64().unwrap_or(0.);
            let hi = row["max"].as_f64().unwrap_or(2.);
            options.as_object_mut().unwrap().retain(|key, _| {
                key.parse::<f64>().is_ok_and(|v| (lo..=hi).contains(&v))
            });
            row["options"] = options;
            row["integer"] = json!(true);
        }
        if row["integer"] == true && row["options"].is_object()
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
    rows.sort_unstable_by_key(|row| row["parameterId"].as_u64());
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
    for module in state["moduleCatalog"].as_array_mut().into_iter().flatten() {
        let id = module["id"].as_str().unwrap().to_owned();
        annotate(&mut module["params"], &id, &indices);
        if let Some(children) = module["children"].as_array_mut() {
            for child in children.iter_mut() {
                let prefix = format!("{id}.{}", child["type"].as_str().unwrap_or(""));
                annotate(&mut child["fields"], &prefix, &indices);
            }
        }
    }
    for card in state["faultThresholdCards"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        let prefix = format!("app-fault.{}", card["kind"].as_str().unwrap_or(""));
        annotate(&mut card["fields"], &prefix, &indices);
    }
    let sensorless = &mut state["sensorlessFields"];
    annotate(sensorless, "algo-observer", &indices);
    if let Some(kind) = sensorless
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["key"] == "sensorlessObserver")
        .and_then(|f| f["value"].as_str())
    {
        let prefix = format!("algo-observer.{kind}");
        annotate(sensorless, &prefix, &indices);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_prefixes_follow_configuration_navigation() {
        let doc: Value = serde_json::from_str(include_str!(
            "../../../../catalog/templates/joint-module.rtstudio.json"
        ))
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
        for param in catalog().values() {
            assert_eq!(param.page, pages[usize::from(param.index >> 12) - 1]);
        }
    }

    #[test]
    fn wire_indices_are_distinct_from_storage_keys() {
        let table = catalog();
        for item in table.values() {
            assert!(!table.contains_key(&item.index));
        }
    }
}
