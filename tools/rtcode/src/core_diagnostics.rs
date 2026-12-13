use std::{io, path::Path};

pub const DETAIL_SEPARATOR: &str = "\n\n详情:\n";
const LEGACY_DETAIL_SEPARATORS: &[&str] = &[
    "\n\n详情\u{ff1a}\n",
    "\n\n详情: \n",
    "\n\n技术详情\u{ff1a}\n",
    "\n\n技术详情:\n",
    "\n\n技术详情: \n",
];

fn ascii_punctuation_line(line: &str) -> String {
    let trimmed = line.trim_end_matches([' ', '\t']);
    let mut chars = trimmed.chars().peekable();
    let mut out = String::with_capacity(trimmed.len() + 8);
    while let Some(ch) = chars.next() {
        match ch {
            '\u{ff0c}' | '\u{3001}' => {
                out.push(',');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '\u{ff1a}' => {
                out.push(':');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '\u{ff1b}' => {
                out.push(';');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '\u{3002}' => {
                while chars.peek() == Some(&'\u{3002}') {
                    chars.next();
                }
                if chars.peek().is_some() {
                    out.push('.');
                    if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                        out.push(' ');
                    }
                }
            }
            '\u{ff01}' => out.push('!'),
            '\u{ff1f}' => out.push('?'),
            '\u{ff08}' => out.push('('),
            '\u{ff09}' => out.push(')'),
            '\u{3010}' => out.push('['),
            '\u{3011}' => out.push(']'),
            '\u{300a}' => out.push('<'),
            '\u{300b}' => out.push('>'),
            '\u{201c}' | '\u{201d}' | '\u{300c}' | '\u{300d}' | '\u{300e}' | '\u{300f}' => {
                out.push('"');
            }
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{ff5e}' => out.push('~'),
            '\u{ff0f}' => out.push('/'),
            '\u{ff0b}' => out.push('+'),
            '\u{2026}' => {
                while chars.peek() == Some(&'\u{2026}') {
                    chars.next();
                }
                out.push_str("...");
            }
            _ => out.push(ch),
        }
    }
    out
}

fn ascii_punctuation_block(block: &str) -> String {
    block
        .split('\n')
        .map(ascii_punctuation_line)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn ascii_punctuation(text: &str) -> String {
    match split(text) {
        (summary, Some(detail)) => format!(
            "{}{DETAIL_SEPARATOR}{}",
            ascii_punctuation_block(summary),
            ascii_punctuation_block(detail)
        ),
        (summary, None) => ascii_punctuation_block(summary),
    }
}

pub fn split(text: &str) -> (&str, Option<&str>) {
    for separator in
        std::iter::once(DETAIL_SEPARATOR).chain(LEGACY_DETAIL_SEPARATORS.iter().copied())
    {
        if let Some((summary, detail)) = text.split_once(separator) {
            return (summary.trim(), Some(detail.trim()));
        }
    }
    (text.trim(), None)
}

pub fn message(
    summary: impl AsRef<str>,
    action: impl AsRef<str>,
    detail: impl AsRef<str>,
) -> String {
    let summary = ascii_punctuation_block(summary.as_ref().trim());
    let action = ascii_punctuation_block(action.as_ref().trim());
    let detail = ascii_punctuation_block(detail.as_ref().trim());
    let mut text = if action.is_empty() {
        summary
    } else if summary.is_empty() {
        action
    } else {
        format!("{summary}\n{action}")
    };
    if !detail.is_empty() {
        text.push_str(DETAIL_SEPARATOR);
        text.push_str(&detail);
    }
    text
}



pub(crate) fn number_requirement(
    key: &str,
    min: f64,
    max: f64,
    exclusive: bool,
    integer: bool,
) -> String {
    let positive = min == f64::from_bits(1) || (min == 0.0 && exclusive);
    let upper = max.is_finite() && max < f32::MAX as f64;
    if positive && !upper {
        return if integer {
            crate::terminal::tr_format!("{key} must be a positive integer", "{key} 必须是正整数")
        } else {
            crate::terminal::tr_format!("{key} must be positive", "{key} 必须大于 0")
        };
    }
    let kind = if integer { crate::terminal::tr("an integer", "整数") } else { crate::terminal::tr("a number", "数值") };
    let lo = if positive { 0.0 } else { min };
    let bound = if positive || exclusive {
        crate::terminal::tr_format!("greater than {lo}", "大于 {lo}")
    } else {
        crate::terminal::tr_format!("at least {lo}", "大于等于 {lo}")
    };
    if upper {
        crate::terminal::tr_format!("{key} must be {kind} {bound} and at most {max}", "{key} 必须是{bound} 且不超过 {max} 的{kind}")
    } else {
        crate::terminal::tr_format!("{key} must be {kind} {bound}", "{key} 必须是{bound} 的{kind}")
    }
}

pub fn gongwang_calibration_reason(code: u8) -> Option<&'static str> {
    match code {
        0xe1 => Some("气隙过近"),
        0xe2 => Some("气隙过远"),
        0xe3 => Some("正余弦幅值比例过低"),
        0xe4 => Some("主辅码道相对位置偏差过大"),
        0xe5 => Some("主辅码道方向相反"),
        0xe6 => Some("转动方向未锁定"),
        0xe7 => Some("标定超时"),
        0xf0 => Some("状态查询超时"),
        0xf1 => Some("通信中断"),
        0xf2 => Some("状态帧校验失败"),
        0xf3 => Some("返回了未知标定状态"),
        0xf4 => Some("驱动或标定配置不可用"),
        0xf5 => Some("观测器未在规定时间内稳定锁定"),
        0xf6 => Some("观测器失锁或转速偏差过大"),
        0x36 => Some("输出轴端标定失败, 未读到详细故障码"),
        0x3f => Some("电机端标定失败, 未读到详细故障码"),
        _ => None,
    }
}

pub fn calibration_failure(code: u8) -> String {
    if code == 7 {
        return "电角度零位校准失败: 编码器反馈持续无效. 请检查编码器通信".into();
    }
    let friction_reason = match code {
        0x50 => Some("启动条件不满足, 请先停止执行器并完成编码器校准"),
        0x51 => Some("未能在规定时间内完成稳定采样"),
        0x52 => Some("电流, 速度或运动范围超过辨识限制"),
        0x53 => Some("编码器或电流反馈无效"),
        0x54 => Some("稳定采样不足或波动过大"),
        0x55 => Some("未能拟合出有效的摩擦模型"),
        0x56 => Some("正反转一致性或拟合误差超出限制"),
        0x57 => Some("达到辨识电流上限后仍未检测到起动"),
        0x58 => Some("多次测得的静摩擦起动电流不一致"),
        _ => None,
    };
    if let Some(reason) = friction_reason {
        return format!("摩擦辨识失败: {reason}. 原补偿参数保持不变");
    }
    if let Some(reason) = match code {
        0x90 => Some("启动条件或原始传感器数据无效"),
        0x91 => Some("采样间隔超限"),
        0x92 => Some("正反转扫描超时"),
        0x93 => Some("扫描速度超限"),
        0x94 => Some("正反方向角度覆盖不足"),
        0x95 => Some("拟合残差或补偿幅值超限"),
        _ => None,
    } {
        return format!("负载力矩倍频辨识失败: {reason}. 原参数保持不变");
    }
    if let Some(reason) = gongwang_calibration_reason(code) {
        return format!("编码器标定失败: {reason}. 已停止驱动输出, 请检查后重新标定");
    }
    if code == 6 {
        return "力矩标零失败: 执行器发生运动, 采样超时或数据不稳定. 原零点未改变, 请卸载并保持静止后重试".into();
    }
    let torque_zero_reason = match code {
        0x40 => Some("启动条件不满足, 请确认已完成电角度校准并停止执行器"),
        0x41 => Some("运动或采样超时"),
        0x42 => Some("位置超出标零行程, 或未稳定回到采样位置"),
        0x43 => Some("编码器或力矩传感器反馈无效"),
        0x44 => Some("力矩采样波动过大"),
        0x45 => Some("力矩采样持续漂移"),
        0x46 => Some("正反方向的力矩差值过大"),
        0x47 => Some("多次标零结果不一致"),
        0x48 => Some("采样时未保持停稳, 或 PWM, 电流未归零"),
        _ => None,
    };
    if let Some(reason) = torque_zero_reason {
        return format!("力矩传感器标零失败: {reason}. 原零点未改变");
    }
    use crate::firmware_policy::{CALIBRATION_FAULTS, FAULTS, fault_category, fault_description};
    let reason = CALIBRATION_FAULTS
        .iter()
        .find(|(id, _)| *id == code)
        .and_then(|(_, kind)| FAULTS.iter().find(|(_, id, _)| id == kind));
    match reason {
        Some((_, kind, title)) => ascii_punctuation(&format!(
            "{}故障: {title}(校准诊断码 {code})\n{}",
            fault_category(kind),
            fault_description(kind)
        )),
        None => format!("校准检查未通过: 设备未提供可识别的具体原因(校准诊断码 {code})"),
    }
}

pub fn drive_fault(bits: u32) -> String {
    drive_fault_with_calibration(bits, 0)
}

pub fn drive_fault_with_calibration(bits: u32, calibration_code: u8) -> String {
    use crate::firmware_policy::{FAULTS, fault_category};
    let calibration_fault = FAULTS
        .iter()
        .any(|(bit, kind, _)| bits & bit != 0 && fault_category(kind) == "校准");
    format_drive_fault(
        bits,
        if calibration_fault {
            calibration_code
        } else {
            0
        },
    )
}

pub fn calibration_failure_with_faults(code: u8, bits: u32) -> String {
    message(
        format_drive_fault(bits, code),
        "",
        calibration_failure(code),
    )
}

fn format_drive_fault(bits: u32, calibration_code: u8) -> String {
    use crate::firmware_policy::{CALIBRATION_FAULTS, FAULT_CATEGORIES, FAULTS, fault_category};
    let calibration_reason = gongwang_calibration_reason(calibration_code)
        .map(|reason| format!("编码器标定失败: {reason}"))
        .or_else(|| {
            matches!(calibration_code, 6 | 7 | 0x40..=0x48 | 0x50..=0x58 | 0x90..=0x95).then(|| {
                let msg = ascii_punctuation(&calibration_failure(calibration_code));
                msg.split(". ").next().unwrap_or_default().to_owned()
            })
        });
    let calibration_kind = CALIBRATION_FAULTS
        .iter()
        .find(|(code, _)| *code == calibration_code)
        .map(|(_, kind)| *kind)
        .or_else(|| matches!(calibration_code, 6 | 0x40..=0x48).then_some("torque_zero"));
    let detailed_calibration = CALIBRATION_FAULTS.iter().any(|(_, kind)| {
        crate::firmware_policy::fault_mask(kind).is_some_and(|mask| bits & mask != 0)
    });
    let mut reasons: Vec<(&str, &str)> = FAULTS
        .iter()
        .filter_map(|(bit, kind, title)| {
            if bits & bit == 0 {
                return None;
            }
            if *kind == "calibration" {
                if let Some(reason) = calibration_reason.as_deref() {
                    return Some(("校准", reason));
                }
                if detailed_calibration {
                    return None;
                }
                if let Some(specific) = calibration_kind
                    && let Some((_, _, title)) =
                        FAULTS.iter().find(|(_, kind, _)| *kind == specific)
                {
                    return Some((fault_category(specific), *title));
                }
            }
            Some((fault_category(kind), *title))
        })
        .collect();
    if calibration_code != 0 {
        let kind = calibration_kind.unwrap_or("calibration");
        if let Some((_, _, title)) = FAULTS.iter().find(|(_, id, _)| *id == kind) {
            let reason = (fault_category(kind), calibration_reason.as_deref().unwrap_or(title));
            if !reasons.contains(&reason) {
                reasons.insert(0, reason);
            }
        }
    }
    let mut groups: Vec<_> = FAULT_CATEGORIES
        .into_iter()
        .filter_map(|category| {
            let names: Vec<_> = reasons
                .iter()
                .filter(|(group, _)| *group == category)
                .map(|(_, title)| *title)
                .collect();
            (!names.is_empty()).then(|| format!("{category}故障: {}", names.join(", ")))
        })
        .collect();
    let known = FAULTS.iter().fold(0, |mask, (bit, _, _)| mask | bit);
    if bits & !known != 0 || groups.is_empty() {
        groups.push("未知驱动器故障".into());
    }
    if calibration_code == 0 {
        format!("{} (0x{bits:08X})", groups.join("; "))
    } else {
        format!(
            "{} (0x{bits:08X}; 校准诊断码 {calibration_code})",
            groups.join("; ")
        )
    }
}

pub fn io_error(action: &str, path: &Path, error: &io::Error) -> String {
    let hint = match error.kind() {
        io::ErrorKind::NotFound => "文件或目录不存在, 请检查路径后重试",
        io::ErrorKind::PermissionDenied => {
            "没有访问权限, 或文件正被其他程序占用. 请关闭占用程序, 或换到有写入权限的目录"
        }
        io::ErrorKind::AlreadyExists => "同名文件或目录已存在, 请换一个名称",
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => {
            "文件路径或内容不正确, 请检查后重试"
        }
        _ => "请检查磁盘空间, 文件路径和访问权限后重试",
    };
    message(
        format!("{action}失败"),
        hint,
        format!("路径: {}\n原因: {error}", path.display()),
    )
}
