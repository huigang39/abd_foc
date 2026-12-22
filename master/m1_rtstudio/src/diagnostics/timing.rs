use super::format::format_count;
use rt_shared::model::status::{CpuLoadDiagnostics, InterruptTiming};
use serde_json::{Value, json};

fn format_pct(ratio: f64) -> String {
    format!("{:.1}%", (ratio * 100.0).clamp(0.0, 100.0))
}

pub(super) fn append(
    cards: &mut Vec<Value>,
    cfg: &Value,
    timing: Option<&InterruptTiming>,
    cpu: Option<&CpuLoadDiagnostics>,
    connected: bool,
    status: &Value,
) {
    if cfg.is_object() || timing.is_some() || cpu.is_some() {
        let timing_title = cfg["title"].as_str().unwrap_or("实时中断状态");
        let cfg_hz = cfg["frequencyHz"]
            .as_u64()
            .filter(|&hz| hz > 0)
            .unwrap_or(1_000);
        let cfg_budget_us = cfg["budgetUs"]
            .as_f64()
            .unwrap_or_else(|| (1_000_000.0 / cfg_hz as f64) * 0.80);
        let same_core = cfg["sameCore"].as_bool().unwrap_or(true);
        let total_label = if same_core {
            "总 CPU 负载"
        } else {
            "应用核负载"
        };

        let (base_meta, mut timing_metrics, isr_avg_ratio) = if let Some(t) = timing {
            let hz_txt = 1_000_000u32
                .checked_div(t.period_us)
                .map(|hz| format!("{hz} Hz"))
                .unwrap_or_else(|| format!("{cfg_hz} Hz"));
            let period_us = f64::from(t.period_us);
            let avg_us = f64::from(t.average_ns) / 1000.0;
            let (avg_ratio, peak_ratio) = if period_us > 0.0 {
                (
                    Some((avg_us / period_us).clamp(0.0, 1.0)),
                    Some((t.window_max_us / period_us).clamp(0.0, 1.0)),
                )
            } else {
                (None, None)
            };
            (
                hz_txt,
                vec![
                    json!({ "label": "最近耗时", "value": format!("{:.2} μs", t.latest_us), "problem": t.latest_us > t.budget_us }),
                    json!({ "label": "平均耗时 · 1 s", "value": format!("{avg_us:.2} μs"), "problem": false }),
                    json!({ "label": "最大耗时 · 1 s", "value": format!("{:.2} μs", t.window_max_us), "problem": t.window_max_us > t.budget_us }),
                    json!({ "label": "历史最大耗时", "value": format!("{:.2} μs", t.maximum_us), "problem": t.maximum_us > t.budget_us }),
                    json!({ "label": "中断预算", "value": format!("{:.2} μs", t.budget_us), "problem": false }),
                    json!({ "label": "超时次数", "value": format_count(t.overruns), "problem": t.overruns > 0 }),
                    json!({
                        "label": "中断平均负载",
                        "value": avg_ratio.map(format_pct).unwrap_or_else(|| "-".to_owned()),
                        "problem": avg_us > t.budget_us
                    }),
                    json!({
                        "label": "中断峰值负载",
                        "value": peak_ratio.map(format_pct).unwrap_or_else(|| "-".to_owned()),
                        "problem": t.window_max_us > t.budget_us
                    }),
                ],
                avg_ratio,
            )
        } else {
            (
                format!("{cfg_hz} Hz"),
                vec![
                    json!({ "label": "最近耗时", "value": "-", "problem": false }),
                    json!({ "label": "平均耗时 · 1 s", "value": "-", "problem": false }),
                    json!({ "label": "最大耗时 · 1 s", "value": "-", "problem": false }),
                    json!({ "label": "历史最大耗时", "value": "-", "problem": false }),
                    json!({ "label": "中断预算", "value": format!("{cfg_budget_us:.2} μs"), "problem": false }),
                    json!({ "label": "超时次数", "value": if connected { "0" } else { "-" }, "problem": false }),
                    json!({ "label": "中断平均负载", "value": "-", "problem": false }),
                    json!({ "label": "中断峰值负载", "value": "-", "problem": false }),
                ],
                None,
            )
        };

        let timing_meta = if let Some(c) = cpu.filter(|c| c.communication_hz > 0) {
            format!("{base_meta} · 通信 {} Hz", c.communication_hz)
        } else {
            base_meta
        };

        if let Some(c) = cpu {
            let busy = (f64::from(c.background_busy_bp) / 10_000.0).clamp(0.0, 1.0);
            let (bg_ratio, total_ratio) = if same_core {
                let isr = isr_avg_ratio.unwrap_or(0.0);
                let pure_bg = (busy * (1.0 - isr)).clamp(0.0, 1.0);
                let total = (busy + (1.0 - busy) * isr).clamp(0.0, 1.0);
                (pure_bg, total)
            } else {
                (busy, busy)
            };
            timing_metrics.push(json!({
                "label": total_label,
                "value": format_pct(total_ratio),
                "problem": total_ratio >= 0.85
            }));
            timing_metrics.push(json!({
                "label": "后台任务负载",
                "value": format_pct(bg_ratio),
                "problem": bg_ratio >= 0.70
            }));
            timing_metrics.push(json!({
                "label": "后台峰值 · 1 s",
                "value": format!("{} μs", c.background_peak_us),
                "problem": false
            }));
            timing_metrics.push(json!({
                "label": "后台丢拍",
                "value": format_count(c.background_skipped),
                "problem": c.background_skipped > 0
            }));
        } else {
            timing_metrics.push(json!({ "label": total_label, "value": "-", "problem": false }));
            timing_metrics.push(json!({ "label": "后台任务负载", "value": "-", "problem": false }));
            timing_metrics
                .push(json!({ "label": "后台峰值 · 1 s", "value": "-", "problem": false }));
            timing_metrics.push(json!({ "label": "后台丢拍", "value": "-", "problem": false }));
        }

        cards.push(json!({
            "id": "timing",
            "title": timing_title,
            "meta": timing_meta,
            "badgeLabel": status["shortLabel"],
            "badgeTone": status["tone"],
            "metrics": timing_metrics,
            "items": [],
            "emptyText": "",
            "footerLabel": "",
            "footerText": "",
            "footerTone": "neutral"
        }));
    }
}
