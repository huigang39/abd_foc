use crate::profile::{DeviceProfile, ObjectIo, parse_hex_or_u32};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const PARAM_MAGIC: u32 = 0x3152_4150;
const DIAG_MAGIC: u32 = 0x3147_4444;

pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub fn format_count(value: u32) -> String {
    if value < 1_000 {
        return value.to_string();
    }
    for (scale, unit) in [(1_000.0, "K"), (1_000_000.0, "M"), (1_000_000_000.0, "G")] {
        let scaled = (f64::from(value) / scale * 100.0).round() / 100.0;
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

pub fn format_interval_us(value: u32) -> String {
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelStatistics {
    pub model: u8,
    pub valid_frames: u32,
    pub checksum_failures: u32,
    pub timeout_events: u32,
    pub missing_responses: Option<u32>,
    pub uart_errors: u32,
    pub last_valid_age_us: Option<u32>,
    pub present: bool,
    pub valid: bool,
    pub device_status: u32,
    pub status_supported: bool,
    pub status_received: bool,
    pub estimated_loss: bool,
    pub sample_period_us: u32,
}

impl ChannelStatistics {
    pub fn resolve_name<'a>(&self, cfg_slot: Option<&'a Value>, slot: usize) -> String {
        let model_key = self.model.to_string();
        if let Some(cfg) = cfg_slot {
            if let Some(mapped) = cfg["models"][&model_key].as_str().filter(|s| !s.is_empty()) {
                return mapped.to_owned();
            }
            if let Some(default_name) = cfg["name"].as_str().filter(|s| !s.is_empty()) {
                return default_name.to_owned();
            }
        }
        format!("通道 #{slot}")
    }

    pub fn resolve_fault_mask(&self, cfg_slot: Option<&Value>) -> u32 {
        let Some(cfg) = cfg_slot else {
            return 0;
        };
        let model_key = self.model.to_string();
        if let Some(defs) = cfg["statusBits"][&model_key].as_array() {
            let mut acc = 0u32;
            for item in defs {
                let bit = item["mask"].as_u64().unwrap_or(0) as u32;
                let fmask = item["faultMask"].as_u64().unwrap_or(0) as u32;
                if bit != 0 && (self.device_status & bit) != 0 {
                    acc |= fmask;
                }
            }
            if acc != 0 {
                return acc;
            }
        }
        if self.device_status != 0 {
            cfg["defaultFaultMask"].as_u64().unwrap_or(0) as u32
        } else {
            0
        }
    }

    pub fn resolve_device_messages(&self, cfg_slot: Option<&Value>) -> Option<String> {
        if !self.status_supported {
            return None;
        }
        if !self.status_received {
            return Some(if self.device_status & 0xff00 != 0 {
                "外设上报异常, 等待详细诊断".into()
            } else {
                "尚未收到外设状态".into()
            });
        }

        let model_key = self.model.to_string();
        let defs = cfg_slot
            .and_then(|c| c["statusBits"][&model_key].as_array())
            .cloned()
            .unwrap_or_default();

        let mut messages: Vec<String> = Vec::new();
        let mut known_mask = 0u32;
        for item in &defs {
            let bit = item["mask"].as_u64().unwrap_or(0) as u32;
            known_mask |= bit;
            if bit != 0
                && (self.device_status & bit) != 0
                && let Some(txt) = item["text"].as_str()
            {
                messages.push(txt.to_owned());
            }
        }
        let unknown = (self.device_status & 0xff) & !known_mask;
        for bit in 0..8 {
            if unknown & (1 << bit) != 0 {
                messages.push(format!("未识别状态位 (bit {bit})"));
            }
        }
        if self.device_status & 0xff00 != 0 && messages.is_empty() {
            messages.push("外设上报异常, 诊断字未给出具体原因".into());
        }
        Some(if messages.is_empty() {
            "正常".into()
        } else {
            messages.join("; ")
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterruptTiming {
    pub latest_us: f64,
    pub window_max_us: f64,
    pub maximum_us: f64,
    pub average_ns: u32,
    pub period_us: u32,
    pub budget_us: f64,
    pub samples: u32,
    pub overruns: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemAlert {
    pub stage: u32,
    pub code: u32,
}

impl SubsystemAlert {
    pub fn resolve_message(self, diag_cfg: &Value) -> Option<String> {
        if self.code == 0 {
            return None;
        }
        let key = self.code.to_string();
        diag_cfg["alertCodes"][&key]
            .as_str()
            .map(str::to_owned)
            .or_else(|| Some(format!("子系统运行异常 (诊断码 {})", self.code)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct RuntimeDiagnostics {
    pub boot: u32,
    pub faults: u32,
    pub warnings: u32,
    pub channels: [ChannelStatistics; 2],
    pub timing: Option<InterruptTiming>,
    pub alert: Option<SubsystemAlert>,
    pub updated: Option<Instant>,
    pub error: Option<String>,
}

impl RuntimeDiagnostics {
    pub fn decode(boot: u32, bytes: &[u8]) -> Result<Self, String> {
        if !matches!(bytes.len(), 80 | 116 | 132 | 144 | 148) {
            return Err("诊断帧长度不匹配".into());
        }
        let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        if word(0) != DIAG_MAGIC {
            return Err("当前固件未提供实时诊断统计".into());
        }
        let mut channels = std::array::from_fn(|_| ChannelStatistics::default());
        for (i, d) in channels.iter_mut().enumerate() {
            let base = 4 + i * 8;
            let flags = word(base + 6);
            if flags & !0xff7f != 0 {
                return Err("诊断帧版本不兼容".into());
            }
            *d = ChannelStatistics {
                model: (flags >> 8) as u8,
                valid_frames: word(base),
                checksum_failures: word(base + 1),
                timeout_events: word(base + 2),
                missing_responses: (flags & 8 != 0).then(|| word(base + 3)),
                uart_errors: word(base + 4),
                last_valid_age_us: (flags & 4 != 0).then(|| word(base + 5)),
                present: flags & 1 != 0,
                valid: flags & 2 != 0,
                device_status: word(base + 7) & 0xffff,
                status_supported: flags & 16 != 0,
                status_received: flags & 32 != 0,
                estimated_loss: flags & 64 != 0,
                sample_period_us: word(base + 7) >> 16,
            };
        }
        let timing = if bytes.len() >= 116 && word(27) > 0 {
            let scale = match word(20) {
                0x314d_4954 => Some(1.0),
                0x324d_4954 if bytes.len() >= 148 && word(36) > 0 => {
                    Some(1_000_000.0 / f64::from(word(36)))
                }
                _ => None,
            };
            scale.map(|sc| InterruptTiming {
                latest_us: f64::from(word(21)) * sc,
                window_max_us: f64::from(word(22)) * sc,
                maximum_us: f64::from(word(23)) * sc,
                average_ns: if word(20) == 0x314d_4954 {
                    word(24)
                } else {
                    (f64::from(word(24)) * sc * 1_000.0).round() as u32
                },
                period_us: word(25),
                budget_us: f64::from(word(26)) * sc,
                samples: word(27),
                overruns: word(28),
            })
        } else {
            None
        };
        let alert = (bytes.len() >= 144 && word(33) == 0x3153_4e53).then(|| SubsystemAlert {
            stage: word(34),
            code: word(35),
        });
        Ok(Self {
            boot,
            faults: word(2),
            warnings: word(3),
            channels,
            timing,
            alert,
            updated: Some(Instant::now()),
            error: None,
        })
    }

    pub fn stale(&self) -> bool {
        self.updated.is_none_or(|t| t.elapsed().as_secs_f32() > 2.2) || self.error.is_some()
    }
}

#[derive(Default)]
pub struct JlinkDiagnosticsPoller {
    pub latest: RuntimeDiagnostics,
    sequence: u32,
    pending_packet: Option<([u8; 64], u32, Instant)>,
    next_due: Option<Instant>,
    unsupported: bool,
}

impl JlinkDiagnosticsPoller {
    pub fn reset(&mut self) {
        self.latest = RuntimeDiagnostics::default();
        self.pending_packet = None;
        self.next_due = None;
        self.unsupported = false;
    }

    pub fn poll_via_jlink(&mut self, profile: &DeviceProfile, io: &ObjectIo) {
        self.poll_via_raw(
            profile,
            |addr, buf| io.read_raw_memory(addr, buf),
            |addr, bytes| io.write_raw_memory(addr, bytes, "rtlink-diag"),
        );
    }

    pub fn poll_via_raw(
        &mut self,
        profile: &DeviceProfile,
        read_raw: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write_raw: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) {
        if self.unsupported {
            return;
        }
        if self.pending_packet.is_none() && self.next_due.is_some_and(|due| Instant::now() < due) {
            return;
        }
        let addr_str = profile.diagnostics["parametersAddress"]
            .as_str()
            .or(profile.connection.parameters_address.as_deref());
        let Some(base) = addr_str
            .and_then(|s| parse_hex_or_u32(s, "parametersAddress").ok())
            .filter(|a| *a != 0)
        else {
            return;
        };

        let word_at = |buf: &[u8], off: usize| -> u32 {
            u32::from_le_bytes(buf[off..off + 4].try_into().unwrap_or([0; 4]))
        };

        let mut header = [0u8; 16];
        if read_raw(base, &mut header).is_err() {
            self.next_due = Some(Instant::now() + Duration::from_secs(1));
            return;
        }
        if word_at(&header, 0) != PARAM_MAGIC
            || word_at(&header, 4) != 1
            || word_at(&header, 12) != 512
        {
            self.next_due = Some(Instant::now() + Duration::from_secs(2));
            return;
        }
        let boot = word_at(&header, 8);
        let session_id = 0x5254_4C4Bu32; // "RTLK"

        if self.pending_packet.is_none() {
            self.sequence = self.sequence.wrapping_add(1).max(1);
            let mut pkt = [0u8; 64];
            for (idx, val) in [self.sequence, session_id, 8u32, 0, 0, 0, 0, 0, boot]
                .into_iter()
                .enumerate()
            {
                pkt[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let crc = crc32_ieee(&pkt[..60]);
            pkt[60..64].copy_from_slice(&crc.to_le_bytes());
            if write_raw(base + 20, &pkt[4..]).is_ok()
                && write_raw(base + 16, &pkt[..4]).is_ok()
            {
                self.pending_packet = Some((pkt, boot, Instant::now()));
            } else {
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
                return;
            }
        }

        let Some((pkt, expected_boot, sent_at)) = self.pending_packet else {
            return;
        };
        let mut resp = [0u8; 256];
        if read_raw(base + 80, &mut resp).is_err() {
            if sent_at.elapsed() > Duration::from_secs(2) {
                self.pending_packet = None;
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
            }
            return;
        }
        if word_at(&resp, 0) != word_at(&pkt, 0)
            || word_at(&resp, 176) != session_id
            || word_at(&resp, 180) != word_at(&pkt, 60)
            || crc32_ieee(&resp[..252]) != word_at(&resp, 252)
        {
            if sent_at.elapsed() > Duration::from_millis(800) {
                self.pending_packet = None;
                self.next_due = Some(Instant::now() + Duration::from_millis(700));
            }
            return;
        }
        self.pending_packet = None;
        if word_at(&resp, 8) != expected_boot {
            self.next_due = Some(Instant::now() + Duration::from_millis(300));
            return;
        }
        let status_code = word_at(&resp, 4);
        if status_code != 1 {
            if matches!(status_code, 2 | 3 | 7) {
                self.unsupported = true;
            }
            self.next_due = Some(Instant::now() + Duration::from_secs(1));
            return;
        }
        let end_off = if word_at(&resp, 108) == 0x324d_4954 {
            176
        } else {
            172
        };
        if let Ok(decoded) = RuntimeDiagnostics::decode(boot, &resp[28..end_off]) {
            self.latest = decoded;
        }
        self.next_due = Some(Instant::now() + Duration::from_millis(500));
    }

    pub fn feed_diagnostics_words(&mut self, boot: u32, words: &[u32]) {
        if words.len() < 29 {
            return;
        }
        let take = words.len().min(37);
        let mut raw = Vec::with_capacity(take * 4);
        for &w in &words[..take] {
            raw.extend_from_slice(&w.to_le_bytes());
        }
        if let Ok(decoded) = RuntimeDiagnostics::decode(boot, &raw) {
            self.latest = decoded;
        }
    }
}

pub fn build_diagnostics_payload(
    connected: bool,
    status_summary: &Value,
    txpdo_fault_bits: u32,
    profile: &DeviceProfile,
    live: &RuntimeDiagnostics,
) -> Value {
    let diag_cfg = &profile.diagnostics;
    let has_live = connected && live.updated.is_some();
    let eff_faults = if has_live {
        live.faults | txpdo_fault_bits
    } else {
        txpdo_fault_bits
    };
    let eff_warnings = if has_live { live.warnings } else { 0 };

    let state_short = status_summary["shortLabel"].as_str().unwrap_or("未连接");
    let state_tone = status_summary["tone"].as_str().unwrap_or("neutral");

    let button_tone = if connected && (eff_faults != 0 || state_tone == "danger") {
        "danger"
    } else if connected && eff_warnings != 0 {
        "warning"
    } else {
        "outline"
    };

    let (badge_label, badge_tone) = if !connected {
        ("未连接", "neutral")
    } else if has_live && !live.stale() {
        ("实时统计", "success")
    } else if has_live {
        ("统计未更新", "warning")
    } else {
        ("在线状态", "info")
    };

    let alert_msg = if has_live {
        live.alert
            .and_then(|s| s.resolve_message(diag_cfg))
            .or_else(|| live.error.clone())
    } else {
        None
    };

    let mut cards = Vec::new();

    // 1. Interrupt / Real-Time Loop Timing Card (configured via `diagnostics.timing` in `.rtlink.json`)
    let timing_cfg = if diag_cfg["timing"].is_object() {
        &diag_cfg["timing"]
    } else {
        &diag_cfg["foc"]
    };
    if timing_cfg.is_object() || live.timing.is_some() {
        let timing_title = timing_cfg["title"].as_str().unwrap_or("实时中断状态");
        let cfg_hz = timing_cfg["frequencyHz"].as_u64().unwrap_or(1_000);
        let cfg_budget_us = timing_cfg["budgetUs"]
            .as_f64()
            .unwrap_or_else(|| (1_000_000.0 / cfg_hz as f64) * 0.80);
        let (timing_meta, timing_metrics) = if let Some(t) = live.timing.as_ref().filter(|_| has_live)
        {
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
            "badgeLabel": state_short,
            "badgeTone": state_tone,
            "metrics": timing_metrics,
            "items": [],
            "emptyText": "",
            "footerLabel": "",
            "footerText": "",
            "footerTone": "neutral"
        }));
    }

    // 2. Current Faults & Warnings Cards (resolved strictly from `diagnostics.faults` in `.rtlink.json`)
    let fault_defs: Vec<(u32, String)> = diag_cfg["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let bit = u32::try_from(f["bit"].as_u64()?).ok()?;
            let title = f["title"].as_str()?.to_owned();
            Some((bit, title))
        })
        .collect();

    for (mask, heading, is_warn) in [
        (eff_faults, "当前故障", false),
        (eff_warnings, "警告 / 无动作故障", true),
    ] {
        if is_warn && mask == 0 {
            continue;
        }
        let tone = if is_warn { "warning" } else { "danger" };
        let mut active_items: Vec<Value> = fault_defs
            .iter()
            .filter(|(bit, _)| mask & *bit != 0)
            .map(|(_, title)| json!({ "text": title, "tone": tone }))
            .collect();
        if mask != 0 && active_items.is_empty() {
            active_items.push(json!({
                "text": format!("故障位 0x{mask:08X}"),
                "tone": tone
            }));
        }
        cards.push(json!({
            "id": if is_warn { "warnings" } else { "faults" },
            "title": heading,
            "meta": if mask != 0 { format!("0x{mask:08X}") } else { String::new() },
            "badgeLabel": if mask == 0 { "正常" } else if is_warn { "警告" } else { "故障" },
            "badgeTone": if mask == 0 { "success" } else { tone },
            "metrics": [],
            "items": active_items,
            "emptyText": "无",
            "footerLabel": "",
            "footerText": "",
            "footerTone": "neutral"
        }));
    }

    // 3. Peripheral / Bus Channel Diagnostics Cards (resolved strictly from `diagnostics.drivers` in `.rtlink.json`)
    // Only configured peripherals are shown — unconfigured / absent channels are never rendered!
    if let Some(arr) = diag_cfg["drivers"].as_array() {
        for (idx, cfg) in arr.iter().enumerate() {
            let slot = cfg["slot"].as_u64().unwrap_or(idx as u64) as usize;
            if slot >= live.channels.len() {
                continue;
            }
            let cfg_present = cfg["present"].as_bool().unwrap_or(true);
            if !cfg_present {
                continue;
            }
            let cfg_slot = Some(cfg);
            if has_live {
                let d = &live.channels[slot];
                if !d.present {
                    continue;
                }
                let title = d.resolve_name(cfg_slot, slot);
                let (pill_lbl, pill_tone) = if d.valid {
                    ("通信正常", "success")
                } else if d.last_valid_age_us.is_none() {
                    ("尚无有效数据", "warning")
                } else {
                    ("反馈无效", "danger")
                };
                let hz_meta = 1_000_000u32
                    .checked_div(d.sample_period_us)
                    .map(|hz| format!("上报频率 {hz} Hz"))
                    .unwrap_or_default();
                let loss_lbl = if d.estimated_loss {
                    "丢帧数(估算)"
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
                    if let Some(msg) = d.resolve_device_messages(cfg_slot) {
                        let ft = if !d.status_received {
                            "neutral"
                        } else if d.device_status == 0 {
                            "success"
                        } else if d.resolve_fault_mask(cfg_slot) & eff_faults != 0 {
                            "danger"
                        } else {
                            "warning"
                        };
                        ("器件状态", msg, ft)
                    } else {
                        ("器件状态", if d.valid { "正常".into() } else { "-".into() }, "neutral")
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
                let report_hz = cfg["reportHz"].as_u64().unwrap_or(1_000);
                let (pill_lbl, pill_tone) = if connected {
                    ("等待统计", "info")
                } else {
                    ("未连接", "neutral")
                };
                cards.push(json!({
                    "id": format!("driver-{slot}"),
                    "title": name,
                    "meta": format!("上报频率 {report_hz} Hz"),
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
                    "footerText": if connected { "等待固件上报诊断帧" } else { "连接设备后实时采集器件状态" },
                    "footerTone": "neutral"
                }));
            }
        }
    }

    json!({
        "modalTitle": diag_cfg["modalTitle"].as_str().unwrap_or("设备状态诊断"),
        "buttonTone": button_tone,
        "badgeLabel": badge_label,
        "badgeTone": badge_tone,
        "note": diag_cfg["note"].as_str().unwrap_or(""),
        "alert": alert_msg.unwrap_or_default(),
        "cards": cards
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_live_channel_and_interrupt_timing_diagnostics_from_profile_json() {
        let mut raw = [0u8; 116];
        let mut put = |idx: usize, val: u32| {
            raw[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
        };
        put(0, 0x3147_4444); // DIAG_MAGIC
        put(2, 1 << 22);
        put(4, 125_400);
        put(9, 45);
        put(10, (1 << 8) | 0x3F);
        put(11, (64 << 16) | 4);
        put(12, 8_200);
        put(17, 220);
        put(18, (1 << 8) | 0x37);
        put(19, 1_000 << 16);
        put(20, 0x314d_4954);
        put(21, 18);
        put(22, 22);
        put(23, 25);
        put(24, 18_400);
        put(25, 64);
        put(26, 51);
        put(27, 15_625);
        put(28, 0);

        let decoded = RuntimeDiagnostics::decode(1, &raw).unwrap();
        let mut profile = DeviceProfile::default();
        profile.diagnostics = json!({
            "timing": { "title": "Main ISR", "frequencyHz": 15625, "budgetUs": 51.0 },
            "faults": [{ "bit": 1u32 << 22, "title": "Channel 0 Status Fault" }],
            "drivers": [
                {
                    "slot": 0,
                    "name": "Channel A",
                    "models": { "1": "Sensor Model A" },
                    "statusBits": {
                        "1": [{ "mask": 4, "text": "Gap Warning", "faultMask": 1u32 << 22 }]
                    }
                },
                {
                    "slot": 1,
                    "name": "Channel B",
                    "models": { "1": "Sensor Model B" }
                }
            ]
        });
        let payload = build_diagnostics_payload(
            true,
            &json!({"shortLabel": "故障", "tone": "danger"}),
            0,
            &profile,
            &decoded,
        );
        assert_eq!(payload["buttonTone"], "danger");
        assert_eq!(payload["badgeLabel"], "实时统计");
        let cards = payload["cards"].as_array().unwrap();
        assert!(cards.iter().any(|c| c["title"] == "Main ISR"));
        assert!(cards.iter().any(|c| c["title"] == "Sensor Model A"));
        assert!(cards.iter().any(|c| c["title"] == "Sensor Model B"));
    }
}
