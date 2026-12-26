use rt_shared::model::status::EventLogDiagnostics;
use serde_json::{Value, json};

pub(super) fn append(
    cards: &mut Vec<Value>,
    diag_cfg: &Value,
    event_log: Option<&EventLogDiagnostics>,
    connected: bool,
    stale: bool,
) {
    let configured = diag_cfg["eventLogEnabled"] == true;
    if event_log.is_none() && !configured {
        return;
    }

    let columns = json!([
        { "label": "序号", "align": "right", "width": 44.0, "mono": true },
        { "label": "时间", "align": "right", "width": 76.0, "mono": true },
        { "label": "来源", "align": "left", "width": 40.0 },
        { "label": "事件", "align": "left", "width": 76.0 },
        { "label": "详情", "align": "left" }
    ]);

    let (meta, badge_label, badge_tone, rows, empty_text) = if !connected {
        (
            String::new(),
            "未连接",
            "neutral",
            Vec::new(),
            "连接设备后显示固件 RAM 运行事件记录",
        )
    } else if let Some(log) = event_log {
        let meta = format!(
            "中断 {}/{} (丢弃 {}) · 前台 {}/{} (丢弃 {})",
            log.isr_count,
            log.capacity,
            log.isr_dropped,
            log.fg_count,
            log.capacity,
            log.fg_dropped
        );
        let has_error = log.events.iter().any(|e| e.level == "error");
        let has_warn = log.events.iter().any(|e| e.level == "warn");
        let (badge_label, badge_tone) = if stale {
            ("统计未更新", "warning")
        } else if has_error {
            ("有故障事件", "danger")
        } else if has_warn {
            ("有警告事件", "warning")
        } else {
            ("记录中", "success")
        };
        let rows: Vec<Value> = log
            .events
            .iter()
            .map(|ev| {
                let ts_ms = f64::from(ev.timestamp_us) / 1000.0;
                let dom_lbl = if ev.domain == "isr" {
                    "中断"
                } else {
                    "前台"
                };
                let tone = match ev.level.as_str() {
                    "error" => "danger",
                    "warn" => "warning",
                    _ => "neutral",
                };
                json!({
                    "cells": [
                        format!("#{}", ev.sequence),
                        format!("{ts_ms:.2} ms"),
                        dom_lbl,
                        ev.label,
                        ev.summary
                    ],
                    "problem": tone == "danger",
                    "tone": tone
                })
            })
            .collect();
        (meta, badge_label, badge_tone, rows, "暂无固件运行事件")
    } else {
        (
            String::new(),
            "等待数据",
            "info",
            Vec::new(),
            "当前固件未上报运行事件记录, 请确认已启用并重新烧录固件",
        )
    };

    cards.push(json!({
        "id": "runtime_events",
        "title": "固件运行事件",
        "meta": meta,
        "badgeLabel": badge_label,
        "badgeTone": badge_tone,
        "metrics": [],
        "items": [],
        "table": {
            "columns": columns,
            "rows": rows
        },
        "actions": [{
            "label": "清空事件",
            "icon": "trash",
            "actionMethod": "diagnostics.clear_event_log",
            "actionParams": {},
            "successMessage": "已请求清空固件运行事件",
            "disabled": event_log.is_none()
        }],
        "emptyText": empty_text,
        "footerLabel": "",
        "footerText": "",
        "footerTone": "neutral"
    }));
}
