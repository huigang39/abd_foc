mod channel;
mod communication;
mod events;
mod faults;
mod format;
mod profiling;
mod status;
mod timing;

use rt_shared::model::status::DiagnosticFrame;
use serde::Deserialize;
use serde_json::{Value, json};
pub(crate) use status::decorate;

pub(crate) fn changed(previous: &Value, next: &Value) -> bool {
    ["connected", "statusSummary", "diagnostics", "communication"]
        .iter()
        .any(|&key| previous[key] != next[key])
}

pub(crate) fn build(data: &Value, diag_cfg: &Value) -> Value {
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
