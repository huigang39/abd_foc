use super::format::format_count;
use rt_shared::model::status::ProfilingDiagnostics;
use serde_json::{Value, json};

fn format_us(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        "-".to_owned()
    } else if value >= 1_000_000.0 {
        format!("{:.2} s", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.2} ms", value / 1_000.0)
    } else {
        format!("{value:.2} μs")
    }
}

pub(super) fn append(
    cards: &mut Vec<Value>,
    diag_cfg: &Value,
    profiling: Option<&ProfilingDiagnostics>,
    connected: bool,
    stale: bool,
) {
    let configured = diag_cfg["profilingEnabled"] == true;
    if profiling.is_none() && !configured {
        return;
    }

    let columns = json!([
        { "label": "模块", "align": "left" },
        { "label": "域", "align": "left", "width": 54.0 },
        { "label": "调用", "align": "right", "width": 54.0, "mono": true },
        { "label": "最近", "align": "right", "width": 66.0, "mono": true },
        { "label": "最小", "align": "right", "width": 66.0, "mono": true },
        { "label": "最大", "align": "right", "width": 66.0, "mono": true },
        { "label": "平均", "align": "right", "width": 66.0, "mono": true },
        { "label": "累计", "align": "right", "width": 72.0, "mono": true },
        { "label": "超期", "align": "right", "width": 44.0, "mono": true }
    ]);

    let (meta, badge_label, badge_tone, rows, empty_text) = if !connected {
        (
            String::new(),
            "未连接",
            "neutral",
            Vec::new(),
            "连接设备后显示各模块实时耗时统计",
        )
    } else if let Some(prof) = profiling {
        let total_overruns: u64 = prof.modules.iter().map(|m| u64::from(m.overruns)).sum();
        let active_count = prof.modules.iter().filter(|m| m.calls > 0).count();
        let hz_txt = if prof.counter_hz > 0 {
            format!(" · {:.1} MHz", f64::from(prof.counter_hz) / 1_000_000.0)
        } else {
            String::new()
        };
        let meta = format!("{active_count}/{} 模块活跃{hz_txt}", prof.modules.len());
        let (badge_label, badge_tone) = if stale {
            ("统计未更新", "warning")
        } else if total_overruns > 0 {
            ("存在超期", "danger")
        } else {
            ("测量中", "success")
        };
        let rows: Vec<Value> = prof
            .modules
            .iter()
            .map(|m| {
                let domain_lbl = if m.domain == "isr" { "ISR" } else { "后台" };
                json!({
                    "cells": [
                        m.label,
                        domain_lbl,
                        format_count(m.calls),
                        format_us(m.latest_us),
                        format_us(m.min_us),
                        format_us(m.max_us),
                        format_us(m.avg_us),
                        format_us(m.total_us),
                        format_count(m.overruns)
                    ],
                    "problem": m.overruns > 0,
                    "tone": if m.overruns > 0 { "danger" } else { "neutral" }
                })
            })
            .collect();
        (meta, badge_label, badge_tone, rows, "暂无模块调用计数")
    } else {
        (
            String::new(),
            "等待数据",
            "info",
            Vec::new(),
            "当前固件未上报模块耗时测量数据, 请确认已启用并重新烧录固件",
        )
    };

    cards.push(json!({
        "id": "profiling",
        "title": "模块耗时测量",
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
            "label": "重置统计",
            "icon": "refresh",
            "actionMethod": "diagnostics.reset_profiling",
            "actionParams": {},
            "successMessage": "已请求重置模块耗时统计",
            "disabled": profiling.is_none()
        }],
        "emptyText": empty_text,
        "footerLabel": "",
        "footerText": "",
        "footerTone": "neutral"
    }));
}
