use super::format::{format_count, format_interval_us};
use rt_shared::model::status::{ChannelStatistics, DiagnosticFrame};
use serde_json::{Value, json};

fn name(cfg: &Value, model: u8, slot: usize) -> String {
    if cfg["id"] == "torque_sensor"
        && let Some((_, _, label)) = rt_shared::model::status::TORQUE_SENSOR_MODELS
            .iter()
            .find(|m| m.0 == model)
    {
        return format!("{label}力矩传感器");
    }
    [&cfg["models"][model.to_string()], &cfg["name"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("通道 #{slot}"))
}

fn frequency(cfg: &Value, period_us: u32) -> String {
    let hz = 1_000_000u32
        .checked_div(period_us)
        .map(u64::from)
        .or_else(|| cfg["reportHz"].as_u64())
        .filter(|&n| n > 0);
    let label = if cfg["id"] == "encoder" {
        "请求频率"
    } else {
        "上报频率"
    };
    hz.map(|hz| format!("{label} {hz} Hz")).unwrap_or_default()
}

fn status_bits<'a>(d: &ChannelStatistics, cfg: &'a Value) -> &'a [Value] {
    cfg["statusBits"][d.model.to_string()]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

fn fault_active(
    d: &ChannelStatistics,
    cfg: &Value,
    eff_faults: &rt_shared::drive_error::FaultWords,
) -> bool {
    let mut matched_any = false;
    for def in status_bits(d, cfg) {
        if d.device_status & (def["mask"].as_u64().unwrap_or(0) as u32) != 0 {
            if let Some(slot) = def["faultSlot"]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
            {
                matched_any = true;
                if rt_shared::drive_error::words_has_slot(eff_faults, slot) {
                    return true;
                }
            } else if let Some(mask) = def["faultMask"].as_u64().map(|v| v as u32)
                && mask != 0
            {
                matched_any = true;
                if eff_faults[0] & mask != 0 {
                    return true;
                }
            }
        }
    }
    if !matched_any && d.device_status != 0 {
        if let Some(slots) = cfg["defaultFaultSlots"].as_array() {
            return slots.iter().any(|v| {
                v.as_u64()
                    .and_then(|s| usize::try_from(s).ok())
                    .is_some_and(|slot| rt_shared::drive_error::words_has_slot(eff_faults, slot))
            });
        }
        let mask = cfg["defaultFaultMask"].as_u64().unwrap_or(0) as u32;
        return eff_faults[0] & mask != 0;
    }
    false
}

fn device_messages(d: &ChannelStatistics, cfg: &Value) -> Option<String> {
    if !d.status_supported {
        return None;
    }
    if !d.status_received {
        return Some(if d.device_status & 0xff00 != 0 {
            "外设上报异常, 等待详细诊断".into()
        } else {
            "尚未收到外设状态".into()
        });
    }

    let defs = status_bits(d, cfg);
    let mut messages: Vec<String> = Vec::new();
    let mut known_mask = 0u32;
    for item in defs {
        let bit = item["mask"].as_u64().unwrap_or(0) as u32;
        known_mask |= bit;
        if bit != 0
            && (d.device_status & bit) != 0
            && let Some(txt) = item["text"].as_str()
        {
            messages.push(txt.to_owned());
        }
    }
    let unknown = (d.device_status & 0xff) & !known_mask;
    for bit in 0..8 {
        if unknown & (1 << bit) != 0 {
            messages.push(format!("未识别状态位 (bit {bit})"));
        }
    }
    if d.device_status & 0xff00 != 0 && messages.is_empty() {
        messages.push("外设上报异常, 诊断字未给出具体原因".into());
    }
    Some(if messages.is_empty() {
        "正常".into()
    } else {
        messages.join(", ")
    })
}

pub(super) fn append(
    cards: &mut Vec<Value>,
    drivers: &Value,
    live: Option<&DiagnosticFrame>,
    connected: bool,
    stale: bool,
    eff_faults: &rt_shared::drive_error::FaultWords,
) {
    if let Some(arr) = drivers.as_array() {
        for (idx, cfg) in arr.iter().enumerate() {
            let slot = cfg["slot"].as_u64().unwrap_or(idx as u64) as usize;
            let cfg_present = cfg["present"].as_bool().unwrap_or(true);
            if !cfg_present {
                continue;
            }
            if let Some(frame) = live {
                let Some(d) = frame.channels.get(slot) else {
                    continue;
                };
                if !d.present {
                    continue;
                }
                let title = name(cfg, d.model, slot);
                let (pill_lbl, pill_tone) = if stale {
                    ("统计未更新", "warning")
                } else if d.valid {
                    ("通信正常", "success")
                } else if d.last_valid_age_us.is_none() {
                    ("尚无有效数据", "warning")
                } else {
                    ("反馈无效", "danger")
                };
                let hz_meta = frequency(cfg, d.sample_period_us);
                let loss_lbl = if d.estimated_loss {
                    "丢帧数 (估算)"
                } else {
                    "未响应请求数"
                };
                let loss_val = d
                    .missing_responses
                    .map_or_else(|| "未提供".into(), format_count);
                let age_val = d.last_valid_age_us.map_or_else(
                    || "从未收到".into(),
                    |us| format!("{} 前", format_interval_us(us)),
                );
                let (footer_lbl, footer_txt, footer_tone) =
                    if let Some(msg) = device_messages(d, cfg) {
                        let ft = if !d.status_received {
                            "neutral"
                        } else if d.device_status == 0 {
                            "success"
                        } else if fault_active(d, cfg, eff_faults) {
                            "danger"
                        } else {
                            "warning"
                        };
                        ("器件状态", msg, ft)
                    } else if d.valid {
                        ("器件状态", "正常".into(), "success")
                    } else {
                        ("器件状态", "-".into(), "neutral")
                    };

                cards.push(json!({
                    "id": format!("driver-{slot}"),
                    "title": title,
                    "meta": hz_meta,
                    "badgeLabel": pill_lbl,
                    "badgeTone": pill_tone,
                    "metrics": [
                        { "label": "有效帧数", "value": format_count(d.valid_frames), "problem": false },
                        { "label": "校验失败帧数", "value": format_count(d.checksum_failures), "problem": d.checksum_failures > 0 },
                        { "label": loss_lbl, "value": loss_val, "problem": d.missing_responses.is_some_and(|n| n > 0) },
                        { "label": "通信超时次数", "value": format_count(d.timeout_events), "problem": d.timeout_events > 0 },
                        { "label": "UART 错误次数", "value": format_count(d.uart_errors), "problem": d.uart_errors > 0 },
                        { "label": "最近有效数据", "value": age_val, "problem": !d.valid }
                    ],
                    "items": [],
                    "emptyText": "",
                    "footerLabel": footer_lbl,
                    "footerText": footer_txt,
                    "footerTone": footer_tone
                }));
            } else {
                let name = cfg["name"].as_str().unwrap_or("外设通道");
                let (pill_lbl, pill_tone) = if connected {
                    ("等待统计", "info")
                } else {
                    ("未连接", "neutral")
                };
                cards.push(json!({
                    "id": format!("driver-{slot}"),
                    "title": name,
                    "meta": frequency(cfg, 0),
                    "badgeLabel": pill_lbl,
                    "badgeTone": pill_tone,
                    "metrics": [
                        { "label": "有效帧数", "value": "-", "problem": false },
                        { "label": "校验失败帧数", "value": "-", "problem": false },
                        { "label": "未响应请求数", "value": "-", "problem": false },
                        { "label": "通信超时次数", "value": "-", "problem": false },
                        { "label": "UART 错误次数", "value": "-", "problem": false },
                        { "label": "最近有效数据", "value": "-", "problem": false }
                    ],
                    "items": [],
                    "emptyText": "",
                    "footerLabel": "器件状态",
                    "footerText": if connected { "等待固件上报诊断帧" } else { "暂无诊断数据" },
                    "footerTone": "neutral"
                }));
            }
        }
    }
}
