use super::*;

const MODULES: &[(&str, &str, &str)] = &[
    ("硬件", "执行器", "actuator"),
    ("硬件", "驱动板", "board"),
    ("算法", "电流环", "algo-current"),
    ("算法", "控制环", "app-control"),
    ("算法", "调制器", "algo-modulation"),
    ("算法", "观测器", "algo-observer"),
    ("算法", "滤波器", "algo-filter"),
    ("算法", "补偿器", "algo-compensator"),
    ("算法", "校准", "app-calibration"),
    ("应用", "调度器", "app-scheduler"),
    ("应用", "状态机", "app-state"),
    ("应用", "通信", "app-communication"),
    ("应用", "故障", "app-fault"),
];

pub(super) fn module(entry: &Value) -> (&str, &str, &str) {
    let group = entry["group"].as_str().unwrap_or("其他");
    let page = match entry["parameterId"].as_u64().unwrap_or(0) >> 8 {
        0x70 | 0x61 => "执行器",
        0x71 => "驱动板",
        0x10 => "电流环",
        0x30 | 0x40 | 0x42 | 0x43 | 0x44 | 0x60 | 0x6a => "控制环",
        0x20 => "调制器",
        0x66..=0x69 => "观测器",
        0x63 | 0x64 => "滤波器",
        0x62 | 0x65 | 0x6b => "补偿器",
        0x50 | 0x51 => "校准",
        0x72 => "故障",
        0x73 => "状态机",
        _ => group,
    };
    MODULES
        .iter()
        .copied()
        .find(|&(_, name, _)| name == page)
        .unwrap_or((entry["layer"].as_str().unwrap_or("应用"), group, "sliders"))
}

pub(super) fn heading(entry: &Value) -> &str {
    if entry["parameterId"].is_null()
        && let Some(section) = entry["section"].as_str().filter(|s| !s.is_empty())
    {
        return section;
    }
    entry["group"].as_str().unwrap_or("其他")
}

pub(super) fn rank(entry: &Value) -> (usize, usize) {
    let (_, page, _) = module(entry);
    let page_order = MODULES
        .iter()
        .position(|&(_, name, _)| name == page)
        .unwrap_or(MODULES.len());
    let sections: &[&str] = match page {
        "校准" => &[
            "编码器标定",
            "电角度零位校准",
            "摩擦辨识",
            "负载力矩倍频辨识",
        ],
        "控制环" => &["力矩环", "PD 环", "速度环", "位置环"],
        _ => &[],
    };
    let order = sections
        .iter()
        .position(|s| *s == heading(entry))
        .unwrap_or(sections.len());
    (page_order, order)
}

pub(super) fn navigation(entries: &[Value]) -> Vec<Value> {
    let mut groups = vec![
        json!({"title":"","items":[{"id":"全部","title":"全部参数","icon":"grid","count":entries.len()}]}),
    ];
    for entry in entries {
        let (layer, page, icon) = module(entry);
        let index = groups
            .iter()
            .position(|g| g["title"] == layer)
            .unwrap_or_else(|| {
                groups.push(json!({"title":layer,"items":[]}));
                groups.len() - 1
            });
        if let Some(items) = groups[index]["items"].as_array_mut() {
            if let Some(existing) = items.iter_mut().find(|item| item["id"] == page) {
                existing["count"] = json!(existing["count"].as_u64().unwrap_or(0) + 1);
            } else {
                items.push(json!({"id":page,"title":page,"icon":icon,"count":1}));
            }
        }
    }
    groups
}

pub(super) fn matches_filter(entry: &Value, layer: &str, page: &str, query: &str) -> bool {
    let (category, name, _) = module(entry);
    (layer == "全部" || category == layer)
        && (page == "全部" || page == name || page == heading(entry))
        && (query.is_empty()
            || [
                name,
                heading(entry),
                entry["id"].as_str().unwrap_or(""),
                entry["index"].as_str().unwrap_or(""),
                entry["label"].as_str().unwrap_or(""),
            ]
            .into_iter()
            .any(|s| s.to_ascii_lowercase().contains(query)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_follows_configuration_order() {
        let zero = json!({"parameterId":0x5001,"group":"电角度零位校准"});
        let encoder = json!({"parameterId":0x5011,"group":"编码器标定"});
        assert!(rank(&encoder) < rank(&zero));
        assert!(matches_filter(&zero, "算法", "校准", "电角度零位"));
    }

    #[test]
    fn firmware_and_preview_use_the_same_pages_without_editability_subgroups() {
        let a = json!({"parameterId":0x1001,"group":"电流环","section":"在线调整"});
        let b = json!({"parameterId":0x1002,"group":"电流环","section":"需停机修改"});
        let c = json!({"parameterId":0x4201,"group":"位置环","index":"0x4201"});
        assert_eq!(heading(&a), heading(&b));
        assert_eq!(module(&c), ("算法", "控制环", "app-control"));
        assert!(matches_filter(&c, "算法", "控制环", "0x4201"));
        assert_eq!(
            navigation(&[a, b, c])[1]["items"].as_array().unwrap().len(),
            2
        );
    }
}
