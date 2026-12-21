use super::{wide, word};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

fn indices() -> &'static HashMap<u32, u32> {
    static TABLE: OnceLock<HashMap<u32, u32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let sections: Vec<Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/sdo.json"
        )))
        .unwrap();
        let mut out = HashMap::new();
        for item in sections.iter().flat_map(|s| s["items"].as_array().unwrap()) {
            let num = |k: &str| u32::from_str_radix(item[k].as_str().unwrap(), 16).unwrap();
            out.insert(num("storage"), num("index"));
        }
        out
    })
}

fn field(id: u32) -> (&'static str, &'static str) {
    match id {
        0x9101 => ("电角度零位", "rad"),
        0x9102 => ("电机轴编码器方向", ""),
        0x9103 => ("输出轴编码器方向", ""),
        0x9109 => ("校准状态", ""),
        0x9301 => ("上电音效", ""),
        0xa001 => ("启动计数", ""),
        0xa003 => ("故障字", ""),
        0xa028 => ("故障码", ""),
        0xa004 => ("警告码", ""),
        0xa016 => ("累计通电时长", "s"),
        0xa017 => ("累计使能时长", "s"),
        0xa018 => ("异常重启次数", ""),
        0xa019 => ("计时中断次数", ""),
        0xa020 => ("本次运行时长", "s"),
        0xa021 => ("新增故障", ""),
        0xa022 => ("已解除故障", ""),
        0xa023 => ("新增警告", ""),
        0xa024 => ("已解除警告", ""),
        0xa025 => ("事件", ""),
        0xa026 => ("丢失记录数", ""),
        0xa027 => ("力矩故障原因", ""),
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

fn value(id: u32, ty: u32, bytes: &[u8]) -> Result<String, String> {
    match (ty, bytes.len()) {
        (0, 0) => Ok("已清除".into()),
        (1, 4) => {
            let number = f32::from_bits(word(bytes, 0));
            if !number.is_finite() {
                return Err("备份中存在无效数值".into());
            }
            if id == 0x9109 {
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
            if id == 0xa025 {
                let event = match raw {
                    1 => "启动",
                    2 => "使能准备",
                    3 => "使能",
                    4 => "失能",
                    5 => "故障或警告变化",
                    6 => "定时记录",
                    7 => "重启",
                    8 => "日志溢出",
                    _ => "未知事件",
                };
                return Ok(format!("{event} ({raw})"));
            }
            if id == 0xa028 {
                let code = u16::try_from(raw).map_err(|_| "日志故障码超出范围")?;
                return Ok(
                    match rt_shared::drive_error::calibration_detail(code)
                        .or_else(|| rt_shared::drive_error::core_fault_detail(code))
                    {
                        Some((name, reason)) => format!("0x{raw:04X} · {name} · {reason}"),
                        None => format!("0x{raw:04X}"),
                    },
                );
            }
            if matches!(id, 0xa003 | 0xa004 | 0xa021..=0xa024 | 0xa027) {
                return Ok(format!("0x{raw:04X}"));
            }
            Ok(raw.to_string())
        }
        (4, 8) => {
            let raw = wide(bytes, 0);
            if matches!(id, 0xa016 | 0xa017 | 0xa020) {
                return Ok(microseconds_to_seconds(raw));
            }
            Ok(raw.to_string())
        }
        (0..=4, _) => Err("备份记录类型或长度无效".into()),
        (5, len) if id == 0x9301 && len >= 40 => {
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
                "{} · {title} ({:.2}s · {notes} 音符 · {:.2} A)",
                if enabled { "开启" } else { "关闭" },
                f64::from(dur_ms) / 1000.0,
                f64::from(amp_ma) / 1000.0
            ))
        }
        _ => Ok(bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()),
    }
}

pub(super) fn decode(mut data: &[u8], entries: &[Value]) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut identity = None;
    let mut wire_code = None;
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
        if id == 0xa029 {
            if ty != 3 || len != 4 {
                return Err("日志故障标识长度无效".into());
            }
            identity = Some(u16::try_from(word(body, 0)).map_err(|_| "日志故障标识越界")?);
            data = &data[24 + len..];
            continue;
        }
        if id == 0xa028 && ty == 3 && len == 4 {
            wire_code = Some((rows.len(), word(body, 0)));
        }
        let index = indices().get(&id).copied();
        let descriptor = index.and_then(|idx| entries.iter().find(|e| e["parameterId"] == idx));
        let point_label;
        let word_label;
        let (name, unit) = if (0x6210..=0x622f).contains(&id) {
            let offset = id - 0x6210;
            let (field, unit) = [
                ("采样均温", "°C"),
                ("库仑摩擦", "A"),
                ("黏滞系数", "A·s/rad"),
                ("正向静摩擦", "A"),
                ("反向静摩擦", "A"),
                ("特征速度", "rad/s"),
                ("LuGre 刚度", "A/rad"),
                ("LuGre 阻尼", "A·s/rad"),
            ][offset as usize % 8];
            point_label = format!("{} °C · {field}", 20 + 20 * (offset / 8));
            (point_label.as_str(), unit)
        } else if matches!(id, 0xa003 | 0xa004 | 0xa021..=0xa024)
            && (instance as usize) < rt_shared::drive_error::FAULT_WORD_COUNT
        {
            let (base, unit) = field(id);
            let title = rt_shared::drive_error::FAULT_WORD_TITLES[instance as usize];
            word_label = format!("{base} · {title}");
            (word_label.as_str(), unit)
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
            "value":value(id,ty,body)?,
        }));
        data = &data[24 + len..];
    }
    if let (Some(identity), Some((row, wire))) = (identity, wire_code) {
        rows[row]["value"] = json!(match rt_shared::drive_error::calibration_detail(identity)
            .or_else(|| rt_shared::drive_error::core_fault_detail(identity))
        {
            Some((name, reason)) => format!("0x{wire:04X} · {name} · {reason}"),
            None => format!("0x{wire:04X}"),
        });
    }
    rows.sort_by(|a, b| {
        fn sort_key(row: &Value) -> &str {
            if row["key"] == "0xA025" {
                return "";
            }
            row["index"]
                .as_str()
                .or_else(|| row["key"].as_str())
                .unwrap_or("")
        }
        sort_key(a).cmp(sort_key(b))
    });
    Ok(rows)
}
