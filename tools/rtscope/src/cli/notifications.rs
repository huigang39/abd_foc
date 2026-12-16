use super::args::*;
use rt_shared::gui::{discover_gui_port, post_json};
use serde_json::{Value, json};

pub(super) fn run_fault_command(args: &[String], default_warning: bool) -> Result<Value, String> {
    let target_gui = has_flag(args, "--gui") || find_option(args, "--gui-port").is_some();
    let explicit_port = find_option(args, "--port").or_else(|| find_option(args, "--gui-port"));
    let host = find_option(args, "--host").unwrap_or_else(|| "127.0.0.1".into());
    let port = match &explicit_port {
        Some(raw) => {
            let p = parse_u32(raw, "--port")?;
            u16::try_from(p).map_err(|_| format!("--port \"{raw}\"超出有效端口范围 (0-65535)"))?
        }
        None => {
            if target_gui {
                discover_gui_port()
                    .ok_or_else(|| "未检测到正在运行的 RTStudio 上位机 GUI".to_owned())?
            } else {
                8088
            }
        }
    };
    let is_warn = default_warning
        || has_flag(args, "--warning")
        || find_option(args, "--level")
            .is_some_and(|l| l.eq_ignore_ascii_case("warning") || l.eq_ignore_ascii_case("warn"));
    let level = if is_warn { "warning" } else { "fault" };
    let body = if has_flag(args, "--clear") {
        json!({"clear": true, "level": level})
    } else {
        let message = find_option(args, "--message")
            .ok_or_else(|| "请通过 --message <说明> 设置状态, 或使用 --clear 清除".to_owned())?;
        json!({"message": message, "level": level})
    };
    let endpoint = if is_warn { "/warning" } else { "/fault" };
    let response = match post_json(&host, port, endpoint, &body) {
        Ok(r) => r,
        Err(err) if !target_gui && explicit_port.is_none() => {
            if let Some(gui_p) = discover_gui_port() {
                post_json("127.0.0.1", gui_p, endpoint, &body)?
            } else {
                return Err(err);
            }
        }
        Err(err) => return Err(err),
    };
    if response.get("ok") == Some(&json!(false)) {
        return Err(response["error"]
            .as_str()
            .unwrap_or("目标示波器拒绝了请求")
            .to_owned());
    }
    Ok(response)
}
