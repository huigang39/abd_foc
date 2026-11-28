use std::{io, path::Path};

pub const DETAIL_SEPARATOR: &str = "\n\n技术详情：\n";

pub fn calibration_failure(code: u8) -> String {
    use crate::firmware_policy::{CALIBRATION_FAULTS, FAULTS, fault_category, fault_description};
    let reason = CALIBRATION_FAULTS
        .iter()
        .find(|(id, _)| *id == code)
        .and_then(|(_, kind)| FAULTS.iter().find(|(_, id, _)| id == kind));
    match reason {
        Some((_, kind, title)) => format!(
            "{}故障：{title}（校准诊断码 {code}）。\n{}",
            fault_category(kind),
            fault_description(kind)
        ),
        None => format!("校准检查未通过：设备未提供可识别的具体原因（校准诊断码 {code}）。"),
    }
}

pub fn drive_fault(bits: u32) -> String {
    drive_fault_with_calibration(bits, 0)
}

pub fn drive_fault_with_calibration(bits: u32, calibration_code: u8) -> String {
    use crate::firmware_policy::{CALIBRATION_FAULTS, FAULT_CATEGORIES, FAULTS, fault_category};
    let calibration_kind = CALIBRATION_FAULTS
        .iter()
        .find(|(code, _)| *code == calibration_code)
        .map(|(_, kind)| *kind);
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
    if bits & 8 != 0 {
        reasons.push(("硬件", "编码器异常（旧固件）"));
    }
    let mut groups: Vec<_> = FAULT_CATEGORIES
        .into_iter()
        .filter_map(|category| {
            let names: Vec<_> = reasons
                .iter()
                .filter(|(group, _)| *group == category)
                .map(|(_, title)| *title)
                .collect();
            (!names.is_empty()).then(|| format!("{category}故障：{}", names.join("、")))
        })
        .collect();
    let known = FAULTS.iter().fold(8, |mask, (bit, _, _)| mask | bit);
    if bits & !known != 0 || groups.is_empty() {
        groups.push("未知驱动器故障".into());
    }
    format!("{}（0x{bits:08X}）", groups.join("；"))
}

pub fn message(
    summary: impl AsRef<str>,
    next_step: impl AsRef<str>,
    detail: impl AsRef<str>,
) -> String {
    let mut text = summary.as_ref().trim().to_owned();
    if !next_step.as_ref().is_empty() {
        text.push('\n');
        text.push_str(next_step.as_ref().trim());
    }
    if !detail.as_ref().is_empty() {
        text.push_str(DETAIL_SEPARATOR);
        text.push_str(detail.as_ref().trim());
    }
    text
}

pub fn split(message: &str) -> (&str, Option<&str>) {
    match message.split_once(DETAIL_SEPARATOR) {
        Some((summary, detail)) => (summary, Some(detail)),
        None => (message, None),
    }
}

pub fn io_error(action: &str, path: &Path, error: &io::Error) -> String {
    let hint = match error.kind() {
        io::ErrorKind::NotFound => "文件或目录不存在，请检查路径后重试。",
        io::ErrorKind::PermissionDenied => {
            "没有访问权限，或文件正被其他程序占用。请关闭占用程序，或换到有写入权限的目录。"
        }
        io::ErrorKind::AlreadyExists => "同名文件或目录已存在，请换一个名称。",
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => {
            "文件路径或内容不正确，请检查后重试。"
        }
        _ => "请检查磁盘空间、文件路径和访问权限后重试。",
    };
    message(
        format!("{action}失败。"),
        hint,
        format!("路径：{}\n原因：{error}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_faults_and_calibration_errors_have_readable_causes() {
        assert_eq!(
            drive_fault(8),
            "硬件故障：编码器异常（旧固件）（0x00000008）"
        );
        assert!(drive_fault(10).contains("相电流过流、编码器异常（旧固件）"));
        assert_eq!(
            drive_fault(0x1000),
            "硬件故障：编码器通信超时（0x00001000）"
        );
        assert_eq!(
            drive_fault(0x2000),
            "硬件故障：编码器数据校验失败（0x00002000）"
        );
        assert!(drive_fault(0x80000000).contains("未知驱动器故障"));
        assert!(calibration_failure(3).contains("校准故障：校准电角度偏差超限"));
        assert!(calibration_failure(255).contains("未提供可识别的具体原因"));
        assert!(drive_fault(0x4000).contains("校准故障：校准转动行程异常"));
        assert!(drive_fault(0x800).contains("校准故障：需要电角度校准"));
        assert!(drive_fault(128).contains("校准故障：校准检查未通过"));
        assert!(drive_fault(256).contains("旧硬件故障位（未提供具体来源）"));
        assert!(!drive_fault(256).contains("硬件保护触发"));
    }
    #[test]
    fn detailed_calibration_preserves_other_faults_and_ignores_stale_codes() {
        let combined = drive_fault_with_calibration(128 | 2 | 32, 4);
        assert!(combined.contains("校准故障：校准出轴运动不匹配"));
        assert!(combined.contains("硬件故障：相电流过流"));
        assert!(combined.contains("软件故障：控制数值异常"));
        let specific = drive_fault_with_calibration(128 | 65536, 3);
        assert_eq!(specific.matches("校准电角度偏差超限").count(), 1);
        assert!(!specific.contains("设备未提供"));
        assert!(!drive_fault_with_calibration(2, 3).contains("校准"));
    }
    #[test]
    fn missing_files_have_an_actionable_summary_and_copyable_details() {
        let text = io_error(
            "打开工程",
            Path::new("missing.json"),
            &io::Error::from(io::ErrorKind::NotFound),
        );
        let (summary, details) = split(&text);
        assert!(summary.contains("请检查路径"));
        assert!(!summary.contains("os error"));
        assert!(details.unwrap().contains("missing.json"));
    }
}
