use super::format::format_count;
use actuator_model::status::InterruptTiming;
use serde_json::{Value, json};

pub(super) fn append(
    cards: &mut Vec<Value>,
    cfg: &Value,
    timing: Option<&InterruptTiming>,
    connected: bool,
    status: &Value,
) {
    if cfg.is_object() || timing.is_some() {
        let timing_title = cfg["title"].as_str().unwrap_or("实时中断状态");
        let cfg_hz = cfg["frequencyHz"]
            .as_u64()
            .filter(|&hz| hz > 0)
            .unwrap_or(1_000);
        let cfg_budget_us = cfg["budgetUs"]
            .as_f64()
            .unwrap_or_else(|| (1_000_000.0 / cfg_hz as f64) * 0.80);
        let (timing_meta, timing_metrics) = if let Some(t) = timing {
            let hz_txt = 1_000_000u32
                .checked_div(t.period_us)
                .map(|hz| format!("{hz} Hz"))
                .unwrap_or_else(|| format!("{cfg_hz} Hz"));
            (
                hz_txt,
                vec![
                    json!({ "label": "最近耗时", "value": format!("{:.2} μs", t.latest_us), "problem": t.latest_us > t.budget_us }),
                    json!({ "label": "平均耗时 · 1 s", "value": format!("{:.2} μs", f64::from(t.average_ns) / 1000.0), "problem": false }),
                    json!({ "label": "最大耗时 · 1 s", "value": format!("{:.2} μs", t.window_max_us), "problem": t.window_max_us > t.budget_us }),
                    json!({ "label": "历史最大耗时", "value": format!("{:.2} μs", t.maximum_us), "problem": t.maximum_us > t.budget_us }),
                    json!({ "label": "中断预算", "value": format!("{:.2} μs", t.budget_us), "problem": false }),
                    json!({ "label": "超时次数", "value": format_count(t.overruns), "problem": t.overruns > 0 }),
                ],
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
                ],
            )
        };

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
