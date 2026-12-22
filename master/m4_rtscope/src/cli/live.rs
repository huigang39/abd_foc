use super::args::*;
use crate::{
    controls::ControlLink,
    input::{LiveConfig, Sources},
};
use rt_shared::gui::{normalize_controls_json, parse_widget_spec};
use serde_json::Value;
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};

fn config(args: &[String], tui: bool, input: bool) -> Result<LiveConfig, String> {
    let tail = find_option(args, "--tail").map(PathBuf::from);
    let udp = port(args, "--udp")?;
    let demo = has_flag(args, "--demo");
    let stdin = has_flag(args, "--stdin")
        || (!input && tail.is_none() && udp.is_none() && !demo && !io::stdin().is_terminal());
    if tui && stdin && !io::stdout().is_terminal() {
        return Err(crate::tr(
            "rtscope tui requires an interactive terminal",
            "rtscope tui 需要交互式终端窗口",
        )
        .into());
    }
    let sources = Sources {
        tail,
        udp,
        demo,
        stdin,
    };
    let rate_hz = positive(args, "--rate-hz")?;
    let window_s = positive(args, "--window-s")?.unwrap_or(if tui && demo { 3. } else { 10. });
    let max_points = find_option(args, "--max-points")
        .map(|v| parse_u32(&v, "--max-points"))
        .transpose()?
        .unwrap_or(20_000) as usize;
    let title = find_option(args, "--title").unwrap_or_else(|| {
        if tui {
            "rtscope TUI".to_owned()
        } else {
            String::new()
        }
    });
    let panels: Vec<Vec<String>> = collect_options(args, "--panel")
        .into_iter()
        .map(|spec| {
            spec.split(',')
                .map(|s| s.split(':').next().unwrap_or(s).trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|list| !list.is_empty())
        .collect();
    let mut controls = Vec::new();
    if let Some(ctrl_path) = find_option(args, "--controls") {
        let text = std::fs::read_to_string(&ctrl_path)
            .map_err(|e| format!("无法读取 --controls 文件 {ctrl_path}: {e}"))?;
        let parsed: Value =
            serde_json::from_str(&text).map_err(|e| format!("--controls JSON 格式错误: {e}"))?;
        controls.extend(normalize_controls_json(&parsed)?);
    }
    for spec in collect_options(args, "--widget") {
        controls.push(parse_widget_spec(&spec)?);
    }

    let speed_khz = find_option(args, "--speed-khz")
        .map(|v| parse_u32(&v, "--speed-khz"))
        .transpose()?;
    let option = |key: &str| {
        find_option(args, key)
            .map(|v| v.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let link = ControlLink {
        device: option("--device"),
        profile: option("--profile"),
        elf: option("--elf"),
        probe: option("--probe").or_else(|| option("--serial")),
        speed_khz: speed_khz.filter(|v| *v > 0),
        interface: option("--interface"),
        transport: option("--transport"),
        slave: port(args, "--slave")?.filter(|v| *v > 0),
        udp_tx: option("--udp-tx"),
    };
    Ok(LiveConfig {
        sources,
        rate_hz,
        window_s,
        max_points,
        title,
        panels,
        controls,
        link,
    })
}

pub(super) fn run_gui_command(args: &[String]) -> Result<Value, String> {
    if crate::terminal::studio_arguments(args) {
        return crate::terminal::launch_studio(
            rt_shared::gui::find_rtstudio_executable(),
            "operate",
            args,
        );
    }
    crate::gui_bridge::run_gui(
        config(args, false, false)?,
        port(args, "--gui-port")?,
        !has_flag(args, "--no-open"),
    )
}

pub(super) fn run_tui(args: &[String]) -> Result<Value, String> {
    let input = find_option(args, "--input").map(PathBuf::from);
    crate::tui::run_tui(config(args, true, input.is_some())?, input)
}

pub(super) fn run_daemon_command(args: &[String]) -> Result<Value, String> {
    crate::daemon::run_daemon(
        port(args, "--port")?.unwrap_or(0),
        positive(args, "--window-s")?.unwrap_or(10.),
    )
}
