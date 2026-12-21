use std::{io, path::Path};

pub use rt_shared::diagnostics::{DETAIL_SEPARATOR, ascii_punctuation, message, split};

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
    let kind = if integer {
        crate::terminal::tr("an integer", "整数")
    } else {
        crate::terminal::tr("a number", "数值")
    };
    let lo = if positive { 0.0 } else { min };
    let bound = if positive || exclusive {
        crate::terminal::tr_format!("greater than {lo}", "大于 {lo}")
    } else {
        crate::terminal::tr_format!("at least {lo}", "大于等于 {lo}")
    };
    if upper {
        crate::terminal::tr_format!(
            "{key} must be {kind} {bound} and at most {max}",
            "{key} 必须是{bound} 且不超过 {max} 的{kind}"
        )
    } else {
        crate::terminal::tr_format!(
            "{key} must be {kind} {bound}",
            "{key} 必须是{bound} 的{kind}"
        )
    }
}

pub fn drive_fault(bits: u32) -> String {
    use crate::firmware_policy::{CALIBRATION_FAULTS, FAULT_CATEGORIES, FAULTS, fault_category};
    let detailed_calibration = CALIBRATION_FAULTS.iter().any(|(_, kind)| {
        crate::firmware_policy::fault_mask(kind).is_some_and(|mask| bits & mask != 0)
    });
    let reasons: Vec<(&str, &str)> = FAULTS
        .iter()
        .filter_map(|(bit, kind, title)| {
            if bits & bit == 0 {
                return None;
            }
            if *kind == "calibration" && detailed_calibration {
                return None;
            }
            Some((fault_category(kind), *title))
        })
        .collect();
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
    format!("{} (0x{bits:08X})", groups.join("; "))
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

pub fn friendly_error(error: &str) -> String {
    crate::terminal::build_diagnostics::message(error, crate::terminal::Lang::Zh)
}
