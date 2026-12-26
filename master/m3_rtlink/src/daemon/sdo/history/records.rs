use super::{wide, word};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::OnceLock;

fn catalog_ids() -> &'static HashSet<u32> {
    static TABLE: OnceLock<HashSet<u32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let sections: Vec<Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../shared/catalog/sdo.json"
        )))
        .unwrap_or_default();
        sections
            .iter()
            .filter_map(|s| s["items"].as_array())
            .flatten()
            .filter_map(|item| u32::from_str_radix(item["index"].as_str()?, 16).ok())
            .collect()
    })
}

fn field(id: u32) -> (&'static str, &'static str) {
    match id {
        0x1501 => ("电流力矩数据", "组"),
        0x1601 => ("堵转数据", "组"),
        0xDF01 => ("输出轴零位", "rad"),
        0xDF02 => ("上电音效", ""),
        0xE001 => ("校准状态", ""),
        0xE101 => ("电角度零位", "rad"),
        0xE102 => ("电机轴编码器方向", ""),
        0xE103 => ("输出轴编码器方向", ""),
        0xF101 => ("事件", ""),
        0xF102 => ("启动计数", ""),
        0xF103 => ("异常掉电次数", ""),
        0xF104 => ("计时中断次数", ""),
        0xF105 => ("丢失记录数", ""),
        0xF301 => ("本次运行时长", "s"),
        0xF302 => ("累计通电时长", "s"),
        0xF303 => ("累计使能时长", "s"),
        _ => ("未识别记录", ""),
    }
}

fn microseconds_to_seconds(us: u64) -> String {
    let whole = us / 1_000_000;
    let frac = us % 1_000_000;
    if frac == 0 {
        return whole.to_string();
    }
    let frac = format!("{frac:06}");
    format!("{whole}.{}", frac.trim_end_matches('0'))
}

fn describe_fault_event(diagnostics: &Value, kind: u8, slot: u16) -> String {
    if kind == 2 {
        let mapped = rt_shared::drive_error::identity(diagnostics, slot);
        return match rt_shared::drive_error::code_detail(diagnostics, mapped) {
            Some((Some(name), reason)) => format!("0x{slot:04X} · {name} · {reason}"),
            Some((None, reason)) => format!("0x{slot:04X} · {reason}"),
            None => format!("0x{slot:04X}"),
        };
    }
    for def in diagnostics["faults"].as_array().into_iter().flatten() {
        if rt_shared::drive_error::def_slot(def) == Some(usize::from(slot))
            && let Some(title) = def["title"].as_str().filter(|s| !s.is_empty())
        {
            return match def["category"].as_str().filter(|c| !c.is_empty()) {
                Some(category) => format!("{category} · {title}"),
                None => title.to_owned(),
            };
        }
    }
    let word_idx = usize::from(slot / 32);
    let bit = usize::from(slot % 32);
    if word_idx < rt_shared::drive_error::FAULT_WORD_COUNT {
        let code = (((word_idx + 1) << 8) | (bit + 1)) as u16;
        if let Some((category, title)) = rt_shared::drive_error::core_fault_detail(code)
            .or_else(|| rt_shared::drive_error::calibration_detail(code))
        {
            return format!("{category} · {title}");
        }
    }
    format!("未知故障位 #{slot}")
}

fn value(id: u32, ty: u32, bytes: &[u8], diagnostics: &Value) -> Result<String, String> {
    match (ty, bytes.len()) {
        (0, 0) => Ok("已清除".into()),
        (1, 4) => {
            let number = f32::from_bits(word(bytes, 0));
            if !number.is_finite() {
                return Err("备份中存在无效数值".into());
            }
            if matches!(id, 0xE102 | 0xE103) {
                return Ok(if number == 1.0 {
                    "正向 (+1)".into()
                } else if number == -1.0 {
                    "反向 (-1)".into()
                } else if number == 0.0 {
                    "未确定 (0)".into()
                } else {
                    format!("无效 ({number})")
                });
            }
            if id == 0xE001 {
                if number.fract() != 0.0 || !(0.0..=65535.0).contains(&number) {
                    return Ok("状态无效".into());
                }
                return Ok(format!("0x{:04X}", number as u32));
            }
            Ok(number.to_string())
        }
        (2, 4) if word(bytes, 0) <= 1 => Ok(if word(bytes, 0) == 1 {
            "开启"
        } else {
            "关闭"
        }
        .into()),
        (3, 4) => {
            let raw = word(bytes, 0);
            if id == 0xF101 {
                let event = match raw {
                    1 => "启动",
                    2 => "使能准备",
                    3 => "使能",
                    4 => "失能",
                    5 => "故障或警告变化",
                    6 => "定时记录",
                    7 => "异常掉电重启",
                    8 => "日志溢出",
                    _ => "未知事件",
                };
                return Ok(format!("{event} ({raw})"));
            }
            if (0xF201..=0xF20B).contains(&id) {
                return Ok(rt_shared::drive_error::describe_torque_reason(raw));
            }
            Ok(raw.to_string())
        }
        (4, 8) => {
            let raw = wide(bytes, 0);
            if matches!(id, 0xF301..=0xF303) {
                return Ok(microseconds_to_seconds(raw));
            }
            Ok(raw.to_string())
        }
        (0..=4, _) => Err("备份记录类型或长度无效".into()),
        (5, len) if id == 0xDF02 && len >= 40 => {
            let enabled = (bytes[5] & 1) != 0;
            let amp_ma = u16::from_le_bytes([bytes[8], bytes[9]]);
            let dur_ms = u16::from_le_bytes([bytes[10], bytes[11]]);
            let notes = u16::from_le_bytes([bytes[12], bytes[13]]);
            let name = String::from_utf8_lossy(
                bytes[16..40].split(|&b| b == 0).next().unwrap_or_default(),
            )
            .trim()
            .to_owned();
            let title = if name.is_empty() { "未命名" } else { &name };
            Ok(format!(
                "{} · {title} ({:.2} s · {notes} 音符 · {:.2} A)",
                if enabled { "开启" } else { "关闭" },
                f64::from(dur_ms) / 1000.0,
                f64::from(amp_ma) / 1000.0
            ))
        }
        (6, len) if matches!(id, 0x1501 | 0x1601) && len >= 4 => {
            let count = word(bytes, 0) as usize;
            if count > 32 || len != 4 + count * 8 {
                return Err("备份中曲线表记录长度无效".into());
            }
            if count == 0 {
                return Ok("0 组数据点".into());
            }
            let x0 = f32::from_bits(word(bytes, 1));
            let y0 = f32::from_bits(word(bytes, 2));
            let xn = f32::from_bits(word(bytes, 1 + 2 * (count - 1)));
            let yn = f32::from_bits(word(bytes, 2 + 2 * (count - 1)));
            if !x0.is_finite() || !y0.is_finite() || !xn.is_finite() || !yn.is_finite() {
                return Err("备份中曲线表存在无效数值".into());
            }
            let y_unit = if id == 0x1501 { "N·m" } else { "s" };
            Ok(format!(
                "{count} 组数据点 ({x0}~{xn} A · {y0}~{yn} {y_unit})"
            ))
        }
        (7, 12) if (0xF201..=0xF20A).contains(&id) => {
            let uptime_us = wide(bytes, 0);
            let slot = u16::from_le_bytes([bytes[8], bytes[9]]);
            let kind = bytes[10];
            if kind > 2 {
                return Err("备份中故障顺序事件类型无效".into());
            }
            let desc = describe_fault_event(diagnostics, kind, slot);
            Ok(format!("{} s · {desc}", microseconds_to_seconds(uptime_us)))
        }
        (7, _) => Err("备份中故障顺序记录长度无效".into()),
        _ => Ok(bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()),
    }
}

pub(super) fn decode(
    mut data: &[u8],
    entries: &[Value],
    diagnostics: &Value,
) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    while !data.is_empty() {
        let header = data.get(..24).ok_or("备份记录头不完整")?;
        let id = word(header, 0);
        let instance = word(header, 1);
        if !seen.insert((id, instance)) {
            return Err("备份中存在重复记录".into());
        }
        let ty = word(header, 2);
        let len = word(header, 3) as usize;
        let body = data[24..].get(..len).ok_or("备份记录长度越界")?;
        let index = catalog_ids().contains(&id).then_some(id);
        let descriptor = index.and_then(|idx| entries.iter().find(|e| e["sdoId"] == idx));
        let point_label;
        let word_label;
        let (name, unit) = if ty == 7 && (0xF201..=0xF20A).contains(&id) && body.len() == 12 {
            let order = id - 0xF200;
            let prefix = match body[10] {
                0 => "错误",
                1 => "警告",
                2 => "操作失败",
                _ => "故障",
            };
            word_label = format!("{prefix} #{order}");
            (word_label.as_str(), "")
        } else if ty == 3 && (0xF201..=0xF20B).contains(&id) {
            ("力矩故障原因", "")
        } else if (0xE211..=0xE248).contains(&id) && (1..=8).contains(&(id & 0x0F)) {
            let temp_idx = (id - 0xE210) >> 4;
            let field_idx = ((id & 0x0F) - 1) as usize;
            let (field, unit) = [
                ("采样均温", "°C"),
                ("库仑摩擦", "A"),
                ("黏滞系数", "A·s/rad"),
                ("正向静摩擦", "A"),
                ("反向静摩擦", "A"),
                ("特征速度", "rad/s"),
                ("LuGre 刚度", "A/rad"),
                ("LuGre 阻尼", "A·s/rad"),
            ][field_idx];
            point_label = format!("{} °C · {field}", 20 + 20 * temp_idx);
            (point_label.as_str(), unit)
        } else {
            field(id)
        };
        rows.push(json!({
            "key":format!("0x{id:04X}"),
            "index":index.map(|i|format!("0x{i:04X}")),
            "instance":instance,"generation":wide(header,4).to_string(),
            "label":descriptor.and_then(|d|d["label"].as_str()).unwrap_or(name),
            "group":descriptor.and_then(|d|d["group"].as_str()).unwrap_or(""),
            "unit":descriptor.and_then(|d|d["unit"].as_str()).unwrap_or(unit).replace("N*m","N·m"),
            "value":value(id,ty,body,diagnostics)?,
        }));
        data = &data[24 + len..];
    }
    rows.sort_by(|a, b| {
        fn sort_key(row: &Value) -> (&str, u64) {
            let key = row["index"]
                .as_str()
                .or_else(|| row["key"].as_str())
                .unwrap_or("");
            (key, row["instance"].as_u64().unwrap_or(0))
        }
        sort_key(a).cmp(&sort_key(b))
    });
    Ok(rows)
}
