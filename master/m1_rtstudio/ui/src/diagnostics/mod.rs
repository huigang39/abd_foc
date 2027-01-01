mod channel;
mod communication;
mod events;
mod faults;
mod profiling;
mod timing;

use rt_shared::model::status::DiagnosticFrame;
use serde::Deserialize;
use serde_json::{Value, json};

mod format {
    pub(in crate::diagnostics) fn format_count(value: impl Into<u64>) -> String {
        let value = value.into();
        if value < 1_000 {
            return value.to_string();
        }
        for (scale, unit) in [
            (1_000.0, "K"),
            (1_000_000.0, "M"),
            (1_000_000_000.0, "G"),
            (1_000_000_000_000.0, "T"),
        ] {
            let scaled = (value as f64 / scale * 100.0).round() / 100.0;
            if scaled < 1_000.0 {
                let text = format!("{scaled:.2}");
                return format!(
                    "{} {unit}",
                    text.trim_end_matches('0').trim_end_matches('.')
                );
            }
        }
        value.to_string()
    }

    pub(in crate::diagnostics) fn format_interval_us(value: u32) -> String {
        if value < 1_000 {
            return format!("{value} μs");
        }
        let (scale, unit) = if value < 1_000_000 {
            (1_000.0, "ms")
        } else {
            (1_000_000.0, "s")
        };
        let text = format!("{:.3}", f64::from(value) / scale);
        format!(
            "{} {unit}",
            text.trim_end_matches('0').trim_end_matches('.')
        )
    }
}

pub fn decorate(data: &mut Value) {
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

pub fn changed(previous: &Value, next: &Value) -> bool {
    ["connected", "statusSummary", "diagnostics", "communication"]
        .iter()
        .any(|&key| previous[key] != next[key])
}

pub fn build(data: &Value, diag_cfg: &Value) -> Value {
    let connected = data["connected"] == true;
    let status_summary = &data["statusSummary"];
    let raw = &data["diagnostics"];
    let sample = if connected {
        DiagnosticFrame::deserialize(&raw["sample"]).ok()
    } else {
        None
    };
    let has_live = sample.is_some();
    let stale = raw["stale"] == true;
    let eff_faults = status_summary
        .get("faultWords")
        .map(rt_shared::drive_error::words_from_value)
        .unwrap_or_else(|| rt_shared::drive_error::words_from_value(&status_summary["faultBits"]));
    let eff_warnings = status_summary
        .get("warningWords")
        .map(rt_shared::drive_error::words_from_value)
        .unwrap_or_else(|| {
            rt_shared::drive_error::words_from_value(&status_summary["warningBits"])
        });

    let state_tone = status_summary["tone"].as_str().unwrap_or("neutral");

    let button_tone = if connected
        && (rt_shared::drive_error::words_any(&eff_faults) || state_tone == "danger")
    {
        "danger"
    } else if connected && rt_shared::drive_error::words_any(&eff_warnings) {
        "warning"
    } else {
        "outline"
    };

    let (badge_label, badge_tone) = if !connected {
        ("未连接", "neutral")
    } else if has_live && !stale {
        ("实时统计", "success")
    } else if has_live {
        ("统计未更新", "warning")
    } else {
        ("在线状态", "info")
    };

    let alert_msg = sample
        .as_ref()
        .and_then(|d| d.alert)
        .filter(|a| a.code != 0)
        .map(|alert| {
            diag_cfg["alertCodes"][alert.code.to_string()]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("子系统运行异常 (诊断码 {})", alert.code))
        });
    let mut cards = Vec::new();
    let error = if connected {
        status_summary["errorCode"].as_u64().unwrap_or_default() as u16
    } else {
        0
    };
    faults::append(
        &mut cards,
        &diag_cfg["faults"],
        &eff_faults,
        &eff_warnings,
        error,
        rt_shared::drive_error::identity(diag_cfg, error),
    );
    timing::append(
        &mut cards,
        &diag_cfg["timing"],
        sample.as_ref().and_then(|d| d.timing.as_ref()),
        sample.as_ref().and_then(|d| d.cpu.as_ref()),
        connected,
        status_summary,
    );
    communication::append(
        &mut cards,
        &data["communication"],
        sample.as_ref().and_then(|d| d.cpu.as_ref()),
        connected,
    );
    channel::append(
        &mut cards,
        &diag_cfg["drivers"],
        sample.as_ref(),
        connected,
        stale,
        &eff_faults,
    );
    profiling::append(
        &mut cards,
        diag_cfg,
        sample.as_ref().and_then(|d| d.profiling.as_ref()),
        connected,
        stale,
    );
    events::append(
        &mut cards,
        diag_cfg,
        sample.as_ref().and_then(|d| d.event_log.as_ref()),
        connected,
        stale,
    );
    json!({
        "modalTitle": diag_cfg["modalTitle"].as_str().unwrap_or("状态"),
        "buttonTone": button_tone,
        "badgeLabel": badge_label,
        "badgeTone": badge_tone,
        "note": diag_cfg["note"].as_str().unwrap_or(""),
        "alert": alert_msg.unwrap_or_default(),
        "cards": cards
    })
}

#[cfg(test)]
mod tests;
