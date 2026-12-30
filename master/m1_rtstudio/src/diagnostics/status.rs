use serde_json::Value;

pub(crate) fn decorate(data: &mut Value) {
    let transport = match data["transport"].as_str() {
        Some("ethernet") => "以太网",
        Some("can") => "CAN",
        Some("serial") => "串口",
        Some("virtual") => "虚拟设备",
        _ => "调试器",
    };
    let Some(status) = data.get_mut("statusSummary").filter(|v| v.is_object()) else {
        return;
    };
    let (short, tone) = match status["state"].as_str() {
        Some("fault") => ("故障", "danger"),
        Some("warning") => ("警告", "warning"),
        Some("calibrating") => ("校准中", "info"),
        Some("pendingConfirmation") => ("待写入", "info"),
        Some("enabled") => ("使能", "success"),
        Some("disabled") => ("失能", "info"),
        Some("streaming") => ("采集中", "success"),
        Some("online") => ("在线", "info"),
        _ => ("未连接", "neutral"),
    };
    let label = match status["state"].as_str() {
        Some("pendingConfirmation") => format!("校准完成 · 待写入 · {transport}"),
        Some("calibrating" | "enabled" | "disabled" | "streaming" | "online") => {
            format!("{short} · {transport}")
        }
        _ => short.to_owned(),
    };
    status["shortLabel"] = short.into();
    status["label"] = label.into();
    status["tone"] = tone.into();
}
