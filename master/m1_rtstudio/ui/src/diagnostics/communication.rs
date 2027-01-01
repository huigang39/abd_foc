use super::format::format_count;
use rt_shared::model::status::CpuLoadDiagnostics;
use serde_json::{Value, json};

fn status_code_text(code: u64) -> String {
    match code {
        0 => "0 · 空闲".to_owned(),
        1 => "1 · 正常".to_owned(),
        3 => "3 · 指令无效".to_owned(),
        4 => "4 · 指令超时".to_owned(),
        5 => "5 · 存储忙".to_owned(),
        other => format!("{other} · 状态异常"),
    }
}

pub(super) fn append(
    cards: &mut Vec<Value>,
    comm: &Value,
    cpu: Option<&CpuLoadDiagnostics>,
    connected: bool,
) {
    if !comm.is_object() {
        return;
    }
    let transport = comm["transportLabel"].as_str().unwrap_or("");
    let mode = comm["modeLabel"].as_str().unwrap_or("");
    let speed = comm["speedLabel"].as_str().unwrap_or("");
    let meta_parts: Vec<&str> = [transport, mode, speed]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    let meta = meta_parts.join(" · ");

    let status_code = comm["statusCode"].as_u64();
    let owned = comm["owned"] == true;
    let foreign_owner = comm["foreignOwner"] == true;
    let reclaiming = comm["reclaiming"] == true;
    let echo_flags = comm["echoFlags"].as_u64().unwrap_or(0);
    let commit = comm["commit"].as_u64().unwrap_or(0);
    let accepted = comm["acceptedCommit"].as_u64().unwrap_or(0);
    let timeout_count = comm["timeoutCount"].as_u64().unwrap_or(0);
    let invalid_count = comm["invalidCount"].as_u64().unwrap_or(0);
    let reclaim_count = comm["reclaimCount"].as_u64().unwrap_or(0);
    let last_fault_status = comm["lastFaultStatus"].as_u64();

    let (badge_label, badge_tone) = if !connected {
        ("未连接", "neutral")
    } else if foreign_owner {
        ("会话被占用", "danger")
    } else if reclaiming {
        ("自动重握中", "warning")
    } else if matches!(status_code, Some(3 | 4)) {
        ("指令异常", "danger")
    } else if status_code == Some(5) {
        ("存储忙", "warning")
    } else if owned && status_code == Some(1) {
        ("正常", "success")
    } else if status_code == Some(0) {
        ("待握手", "info")
    } else {
        ("在线监测", "info")
    };

    let status_val = if !connected {
        "-".to_owned()
    } else if let Some(code) = status_code {
        status_code_text(code)
    } else {
        "-".to_owned()
    };
    let status_problem = connected && matches!(status_code, Some(3 | 4));

    let session_val = if !connected {
        "-".to_owned()
    } else if foreign_owner {
        format!("被占用 (0x{echo_flags:02X})")
    } else if reclaiming {
        "自动重握中".to_owned()
    } else if owned {
        format!("已持有 (0x{echo_flags:02X})")
    } else {
        format!("未持有 (0x{echo_flags:02X})")
    };
    let session_problem = connected && (foreign_owner || reclaiming || !owned);

    let rt_mode = comm["realtimeMode"].as_str().unwrap_or("normal");
    let rt_core = comm["realtimeCore"].as_u64();
    let rt_elevated = comm["realtimeElevated"].as_bool().unwrap_or(false);
    let sched_val = match (rt_mode, rt_core) {
        ("extreme", Some(core)) if rt_elevated => format!("顶级 (提权) · 核 #{core}"),
        ("extreme", Some(core)) => format!("顶级 · 核 #{core}"),
        ("extreme", None) if rt_elevated => "顶级 (提权)".to_owned(),
        ("extreme", None) => "顶级".to_owned(),
        ("high_performance", Some(core)) => format!("性能 · 核 #{core}"),
        ("high_performance", None) => "性能".to_owned(),
        _ => "普通".to_owned(),
    };

    let comm_hz = cpu
        .map(|c| u64::from(c.communication_hz))
        .filter(|&hz| hz > 0)
        .or_else(|| comm["actualHz"].as_u64().filter(|&hz| hz > 0));
    let frequency = if connected {
        comm_hz.map(|hz| format!("{hz} Hz")).unwrap_or_default()
    } else {
        String::new()
    };

    let (commit_val, accepted_val) = if connected && (commit > 0 || accepted > 0) {
        (format_count(commit), format_count(accepted))
    } else {
        ("-".to_owned(), "-".to_owned())
    };
    let commit_problem = connected && owned && commit.saturating_sub(accepted) > 4;

    let skipped = cpu.map(|c| c.communication_skipped);
    let skipped_val = if connected {
        skipped.map(format_count).unwrap_or_else(|| "0".to_owned())
    } else {
        "-".to_owned()
    };
    let skipped_problem = connected && skipped.is_some_and(|v| v > 0);

    let err_counts_val = if connected {
        format!(
            "{} / {}",
            format_count(timeout_count),
            format_count(invalid_count)
        )
    } else {
        "-".to_owned()
    };
    let err_counts_problem = connected && (timeout_count > 0 || invalid_count > 0);

    let reclaim_val = if connected {
        format_count(reclaim_count)
    } else {
        "-".to_owned()
    };
    let reclaim_problem = connected && reclaim_count > 0;

    let (footer_label, footer_text, footer_tone) =
        if let Some(code) = last_fault_status.filter(|_| connected) {
            (
                "最近异常状态码",
                status_code_text(code),
                if status_problem { "danger" } else { "warning" },
            )
        } else {
            ("", String::new(), "neutral")
        };

    cards.push(json!({
        "id": "communication",
        "title": "通信",
        "frequency": frequency,
        "meta": meta,
        "badgeLabel": badge_label,
        "badgeTone": badge_tone,
        "metrics": [
            { "label": "状态码", "value": status_val, "problem": status_problem },
            { "label": "会话状态", "value": session_val, "problem": session_problem },
            { "label": "提交计数", "value": commit_val, "problem": false },
            { "label": "确认计数", "value": accepted_val, "problem": commit_problem },
            { "label": "调度模式", "value": sched_val, "problem": false },
            { "label": "通信丢拍", "value": skipped_val, "problem": skipped_problem },
            { "label": "超时 / 无效", "value": err_counts_val, "problem": err_counts_problem },
            { "label": "自动重握", "value": reclaim_val, "problem": reclaim_problem }
        ],
        "items": [],
        "emptyText": "",
        "footerLabel": footer_label,
        "footerText": footer_text,
        "footerTone": footer_tone
    }));
}
