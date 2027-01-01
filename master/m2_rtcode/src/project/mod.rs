pub mod model;
pub mod runtime_configuration;
pub mod schema;

pub mod pipeline;

pub mod errors {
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
                crate::terminal::tr_format!(
                    "{key} must be a positive integer",
                    "{key} 必须是正整数"
                )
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
}

pub mod workspace {
    use serde_json::{Value, json};

    pub fn project_document(project: &crate::Project) -> Value {
        let mut owned = project.clone();
        owned.sync_configuration();
        owned.document().clone()
    }

    pub fn build_view(project: &Value) -> Value {
        let mut view = project.clone();
        crate::configuration::normalize_project(&mut view);
        if crate::generator::foc::is_target(&view) {
            crate::firmware_policy::initialize(&mut view);
        }
        if let Some(drivers) = view["catalog"]["drivers"].as_array_mut() {
            for driver in drivers {
                if let Some(fields) = driver.as_object_mut() {
                    fields.remove("deployment");
                }
                if !driver["busVoltageRangeV"].is_null() {
                    let text = driver["busVoltageRangeV"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    let (min, max) = text
                        .split_once('-')
                        .and_then(|(min, max)| {
                            Some((
                                min.trim().parse::<f64>().ok()?,
                                max.trim().parse::<f64>().ok()?,
                            ))
                        })
                        .unwrap_or((0.0, 0.0));
                    driver["busVoltageMinV"] = json!(min);
                    driver["busVoltageMaxV"] = json!(max);
                }
                if let Some(fields) = driver.as_object_mut() {
                    fields.remove("busVoltageRangeV");
                }
            }
        }
        if crate::generator::foc::is_target(&view) {
            let timeout = crate::firmware_policy::command_timeout_us(&view)
                .ok()
                .filter(|&us| us > 0)
                .map(|us| json!(us / 1000))
                .unwrap_or(Value::Null);
            if timeout.is_number() && view["design"]["protocol"].is_object() {
                view["design"]["protocol"]["timeoutMs"] = timeout.clone();
            }
            if let Some(buses) =
                view["instances"]["app-communication"]["parameters"]["buses"].as_array_mut()
            {
                for bus in buses.iter_mut().filter_map(Value::as_object_mut) {
                    bus.insert("timeoutMs".into(), timeout.clone());
                }
            }
        }
        view
    }
}
