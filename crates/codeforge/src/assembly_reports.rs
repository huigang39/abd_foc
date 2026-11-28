use serde_json::Value;
use std::collections::HashSet;

const METADATA: &[&str] = &[
    "name",
    "actuatorSn",
    "driverSn",
    "testedOn",
    "tester",
    "result",
    "notes",
];
const SUMMARY: &[&str] = &["startupCurrentA", "backdriveTorqueNm"];
const CONDITION: &[&str] = &[
    "busVoltageV",
    "busCurrentA",
    "speedRpm",
    "torqueNm",
    "iqA",
    "durationS",
];
const MEASUREMENTS: &[(&str, &[&str])] = &[
    ("rated", CONDITION),
    ("overload", CONDITION),
    (
        "stall",
        &["busVoltageV", "busCurrentA", "torqueNm", "iqA", "durationS"],
    ),
    ("kt", &["iqA", "torqueNm"]),
    ("tn", &["speedRpm", "torqueNm"]),
    ("accuracy", &["referenceNm", "measuredNm"]),
    ("noise", &["minNm", "maxNm", "rmsNoiseNm"]),
    ("custom", &["value"]),
];

fn rows(value: &Value) -> Result<&[Value], String> {
    let items = value.as_array().ok_or("实例报告及测点必须是列表。")?;
    let mut ids = HashSet::new();
    for item in items {
        let id = item["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("实例报告或测点缺少有效 ID。")?;
        if !ids.insert(id) {
            return Err("实例报告或测点 ID 重复。".into());
        }
    }
    Ok(items)
}

fn fields(row: &Value, texts: &[&str], numbers: &[&str], others: &[&str]) -> Result<(), String> {
    let keys = row.as_object().ok_or("实例报告条目必须是对象。")?;
    if keys.len() != 1 + texts.len() + numbers.len() + others.len()
        || texts.iter().any(|k| !row[*k].is_string())
        || others.iter().any(|k| !keys.contains_key(*k))
    {
        return Err("实例报告字段无效。".into());
    }
    for key in numbers {
        let value = keys.get(*key).ok_or("实例报告缺少测量字段。")?;
        if value.is_null() {
            continue;
        }
        let value = value
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or("实例报告测量值必须是有限数字或空值。")?;
        if matches!(
            *key,
            "startupCurrentA" | "backdriveTorqueNm" | "busVoltageV" | "rmsNoiseNm" | "durationS"
        ) && value < 0.0
        {
            return Err(format!("实例报告 {key} 不能为负数。"));
        }
    }
    Ok(())
}

pub(crate) fn validate(catalog: &Value) -> Result<(), String> {
    let Some(reports) = catalog.get("assemblyReports") else {
        return Ok(());
    };
    let owners: HashSet<_> = catalog["assemblies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["id"].as_str())
        .collect();
    for report in rows(reports)? {
        let sections = MEASUREMENTS
            .iter()
            .copied()
            .filter(|(key, _)| !matches!(*key, "kt" | "tn") || report.get(*key).is_some());
        let rest: Vec<_> = std::iter::once("assemblyId")
            .chain(sections.clone().map(|(key, _)| key))
            .collect();
        fields(report, METADATA, SUMMARY, &rest)?;
        if !report["assemblyId"]
            .as_str()
            .is_some_and(|id| owners.contains(id))
        {
            return Err("实例报告关联的关节模组型号不存在。".into());
        }
        if !matches!(
            report["result"].as_str(),
            Some("unassessed" | "pass" | "fail")
        ) {
            return Err("实例报告的测试结论无效。".into());
        }
        for (kind, numbers) in sections {
            let text: &[&str] = if kind == "custom" {
                &["name", "unit", "notes"]
            } else {
                &[]
            };
            for row in rows(&report[kind])? {
                fields(row, text, numbers, &[])?;
                if kind == "noise"
                    && row["minNm"]
                        .as_f64()
                        .zip(row["maxNm"].as_f64())
                        .is_some_and(|(min, max)| min > max)
                {
                    return Err("噪声最小值不能大于最大值。".into());
                }
            }
        }
    }
    Ok(())
}
