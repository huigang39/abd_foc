use crate::input::{HubState, LiveConfig};
use rt_shared::gui::{
    GuiStreamClient, GuiStreamConfig, ensure_gui_running, extract_profile_controls_and_units,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

pub(crate) fn run_gui(
    mut config: LiveConfig,
    explicit_gui_port: Option<u16>,
    open_if_missing: bool,
) -> Result<Value, String> {
    let mut profile_channels = Vec::new();
    if let Some(prof_path) = config.link.profile.as_deref()
        && let Ok(bytes) = std::fs::read(prof_path)
        && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
    {
        let (prof_ctrls, prof_chans) = extract_profile_controls_and_units(&doc);
        profile_channels = prof_chans;
        let existing_keys: std::collections::HashSet<String> = config
            .controls
            .iter()
            .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_owned))
            .collect();
        for item in prof_ctrls {
            if let Some(k) = item.get("key").and_then(Value::as_str)
                && !existing_keys.contains(k)
            {
                config.controls.push(item);
            }
        }
    }

    let gui_port = ensure_gui_running(open_if_missing, explicit_gui_port)?;
    let hub = Arc::new(Mutex::new(HubState::stream(
        config.max_points,
        config.rate_hz,
    )));
    let readers = config.sources.start(&hub)?;
    let sources = &readers.names;
    let source = if !config.title.is_empty() {
        config.title
    } else {
        format!("rtscope gui ({})", sources.join(" | "))
    };
    let cfg = GuiStreamConfig {
        port: gui_port,
        source,
        panels: config.panels,
        controls: config.controls,
        window_s: config.window_s,
    };
    let mut gui = GuiStreamClient::open(&cfg, profile_channels)?;
    if crate::is_zh() {
        eprintln!("rtscope gui 已连接 rtstudio 上位机 (127.0.0.1:{gui_port})");
        eprintln!("数据源: {}", sources.join(" | "));
        eprintln!("按 Ctrl+C 停止推流");
    } else {
        eprintln!("rtscope gui connected to rtstudio GUI (127.0.0.1:{gui_port})");
        eprintln!("Sources: {}", sources.join(" | "));
        eprintln!("Press Ctrl+C to stop");
    }

    let mut channels = Vec::new();
    while gui.is_connected() {
        let rows = {
            let mut state = hub.lock().map_err(|_| "采样缓冲区不可用")?;
            if channels.len() != state.channels.len() {
                channels.clone_from(&state.channels);
            }
            state.take_rows()
        };
        for cmd in gui.send_batch(&channels, rows) {
            let result = config.link.write(&cmd.key, &cmd.value).map(|()| cmd.value);
            gui.ack_write(cmd.seq, &cmd.key, result);
        }
        let keys = gui.take_due_readback_keys();
        if !keys.is_empty()
            && let Ok(values) = config.link.read_items(&keys)
        {
            gui.push_control_values(values);
        }
        thread::sleep(Duration::from_millis(20));
    }
    gui.close();
    Ok(json!({
        "status": "stopped",
        "guiPort": gui_port,
        "sources": sources
    }))
}
