use crate::app::Workbench;
use crate::gui;
use crate::navigation::Mode;
use abd_core::{
    EventLevel, MemoryVariable, RuntimeEvent, Sample, ScalarType, VariableReading,
    scope::{Signal, Signals},
};
use rtscope::gui_bridge::{
    GuiBridgeEvent, GuiBridgeHost, GuiChannelSpec, GuiControlOption, GuiControlSpec,
    GuiControlWidgetKind, value_to_short_text,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const BRIDGE_VAR_ID_BASE: u64 = 0x8000_0000_0000_0000;

#[derive(Clone, Debug)]
pub(crate) struct GuiControlEntry {
    pub spec: GuiControlSpec,
    pub bool_val: bool,
    pub num_val: f64,
    pub input_text: String,
    pub input_dirty: bool,
    pub was_focused: bool,
    pub selected_idx: usize,
    pub dragging_dirty: bool,
    pub last_sent: Option<Instant>,
    pub pending_seq: Option<u64>,
    pub last_error: Option<String>,
}

fn format_num_clean(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    let s = format!("{n:.6}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

impl GuiControlEntry {
    pub fn from_spec(spec: GuiControlSpec) -> Self {
        let init_num = spec.min.unwrap_or(0.0);
        let mut entry = Self {
            bool_val: false,
            num_val: init_num,
            input_text: format_num_clean(init_num),
            input_dirty: false,
            was_focused: false,
            selected_idx: 0,
            dragging_dirty: false,
            last_sent: None,
            pending_seq: None,
            last_error: None,
            spec,
        };
        if let Some(v) = entry.spec.value.clone() {
            entry.sync_from_json(&v);
        }
        entry
    }

    pub fn sync_from_json(&mut self, v: &Value) {
        match self.spec.kind {
            GuiControlWidgetKind::Switch => {
                self.bool_val = values_match(v, &self.spec.on)
                    || v.as_bool() == Some(true)
                    || v.as_f64().is_some_and(|n| n != 0.0 && !values_match(v, &self.spec.off));
            }
            GuiControlWidgetKind::Slider | GuiControlWidgetKind::Number => {
                if let Some(n) = value_as_f64(v) {
                    self.num_val = n;
                    if !self.was_focused && !self.input_dirty {
                        self.input_text = format_num_clean(n);
                    }
                } else if !self.was_focused && !self.input_dirty {
                    self.input_text = value_to_short_text(v);
                }
            }
            GuiControlWidgetKind::Select => {
                if let Some(idx) = self
                    .spec
                    .options
                    .iter()
                    .position(|opt| values_match(&opt.value, v))
                {
                    self.selected_idx = idx;
                }
            }
        }
    }

    pub fn can_accept_external_sync(&self) -> bool {
        !self.dragging_dirty
            && !self.was_focused
            && !self.input_dirty
            && self.pending_seq.is_none()
            && self
                .last_sent
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(450))
    }

    pub fn sync_from_f64(&mut self, n: f64) {
        if !n.is_finite() || !self.can_accept_external_sync() {
            return;
        }
        match self.spec.kind {
            GuiControlWidgetKind::Switch => {
                if let Some(on_n) = value_as_f64(&self.spec.on) {
                    self.bool_val = (n - on_n).abs() < 1e-6;
                } else {
                    self.bool_val = n != 0.0;
                }
            }
            GuiControlWidgetKind::Slider | GuiControlWidgetKind::Number => {
                self.num_val = n;
                self.input_text = format_num_clean(n);
            }
            GuiControlWidgetKind::Select => {
                if let Some(idx) = self.spec.options.iter().position(|opt| {
                    value_as_f64(&opt.value).is_some_and(|ov| (ov - n).abs() < 1e-6)
                }) {
                    self.selected_idx = idx;
                }
            }
        }
    }
}

fn value_as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|x| x.is_finite())
}

fn values_match(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    if let (Some(na), Some(nb)) = (value_as_f64(a), value_as_f64(b)) {
        return (na - nb).abs() < 1e-6;
    }
    value_to_short_text(a) == value_to_short_text(b)
}

#[derive(Clone, Debug)]
pub(crate) struct NewControlDraft {
    pub key: String,
    pub label: String,
    pub group: String,
    pub unit: String,
    pub kind: GuiControlWidgetKind,
    pub min_text: String,
    pub max_text: String,
    pub step_text: String,
    pub off_text: String,
    pub on_text: String,
    pub options_text: String,
    pub error: Option<String>,
}

impl Default for NewControlDraft {
    fn default() -> Self {
        Self {
            key: String::new(),
            label: String::new(),
            group: String::new(),
            unit: String::new(),
            kind: GuiControlWidgetKind::Slider,
            min_text: "0".into(),
            max_text: "10".into(),
            step_text: "0.1".into(),
            off_text: "0".into(),
            on_text: "1".into(),
            options_text: "0=关闭, 1=开启".into(),
            error: None,
        }
    }
}

impl NewControlDraft {
    pub fn build(&self) -> Result<GuiControlSpec, String> {
        let key = self.key.trim();
        if key.is_empty() {
            return Err("请填写目标变量名或对象键".into());
        }
        let label = if self.label.trim().is_empty() {
            key.to_owned()
        } else {
            self.label.trim().to_owned()
        };
        let group = (!self.group.trim().is_empty()).then(|| self.group.trim().to_owned());
        let unit = (!self.unit.trim().is_empty()).then(|| self.unit.trim().to_owned());
        match self.kind {
            GuiControlWidgetKind::Switch => Ok(GuiControlSpec {
                key: key.to_owned(),
                label,
                group,
                unit,
                kind: GuiControlWidgetKind::Switch,
                value: None,
                min: None,
                max: None,
                step: None,
                off: parse_scalar_token(&self.off_text),
                on: parse_scalar_token(&self.on_text),
                options: Vec::new(),
            }),
            GuiControlWidgetKind::Slider => {
                let min = self
                    .min_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("滑块最小值无效")?;
                let max = self
                    .max_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("滑块最大值无效")?;
                if max <= min {
                    return Err("滑块最大值必须大于最小值".into());
                }
                let step = self
                    .step_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or_else(|| ((max - min) / 100.0).max(0.001));
                Ok(GuiControlSpec {
                    key: key.to_owned(),
                    label,
                    group,
                    unit,
                    kind: GuiControlWidgetKind::Slider,
                    value: Some(json!(min)),
                    min: Some(min),
                    max: Some(max),
                    step: Some(step),
                    off: json!(false),
                    on: json!(true),
                    options: Vec::new(),
                })
            }
            GuiControlWidgetKind::Select => {
                let mut options = Vec::new();
                for pair in self.options_text.split([',', '|', '\n']) {
                    let pair = pair.trim();
                    if pair.is_empty() {
                        continue;
                    }
                    let (v, l) = pair.split_once('=').unwrap_or((pair, pair));
                    options.push(GuiControlOption {
                        value: parse_scalar_token(v),
                        label: l.trim().to_owned(),
                    });
                }
                if options.is_empty() {
                    return Err("请至少填写一个枚举项 (格式: 0=关, 1=开)".into());
                }
                Ok(GuiControlSpec {
                    key: key.to_owned(),
                    label,
                    group,
                    unit,
                    kind: GuiControlWidgetKind::Select,
                    value: options.first().map(|o| o.value.clone()),
                    min: None,
                    max: None,
                    step: None,
                    off: json!(false),
                    on: json!(true),
                    options,
                })
            }
            GuiControlWidgetKind::Number => {
                let min = self
                    .min_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite());
                let max = self
                    .max_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite());
                let step = self
                    .step_text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(0.1);
                Ok(GuiControlSpec {
                    key: key.to_owned(),
                    label,
                    group,
                    unit,
                    kind: GuiControlWidgetKind::Number,
                    value: Some(json!(0.0)),
                    min,
                    max,
                    step: Some(step),
                    off: json!(false),
                    on: json!(true),
                    options: Vec::new(),
                })
            }
        }
    }
}

fn parse_scalar_token(raw: &str) -> Value {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return json!(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return json!(false);
    }
    if let Ok(i) = t.parse::<i64>() {
        return json!(i);
    }
    if let Ok(f) = t.parse::<f64>()
        && f.is_finite()
    {
        return json!(f);
    }
    json!(t)
}

pub(crate) struct GuiBridgeState {
    pub host: Option<GuiBridgeHost>,
    pub online: bool,
    pub source: String,
    pub session_id: u64,
    pub variables: Vec<Arc<MemoryVariable>>,
    pub var_by_name: HashMap<String, usize>,
    pub channel_units: HashMap<String, String>,
    pub latest_values: HashMap<String, f64>,
    pub latest_sample: Sample,
    pub controls: Vec<GuiControlEntry>,
    pub logs: VecDeque<RuntimeEvent>,
    pub log_seq: u64,
    pub fault: Option<String>,
    pub warning: Option<String>,
    pub draft: NewControlDraft,
}

impl GuiBridgeState {
    pub fn start(register_discovery: bool, ctx: gui::Context) -> Self {
        let host = GuiBridgeHost::start(
            register_discovery,
            Arc::new(move || ctx.request_repaint()),
        )
        .ok();
        Self {
            host,
            online: false,
            source: String::new(),
            session_id: 0,
            variables: Vec::new(),
            var_by_name: HashMap::new(),
            channel_units: HashMap::new(),
            latest_values: HashMap::new(),
            latest_sample: empty_bridge_sample(0),
            controls: Vec::new(),
            logs: VecDeque::with_capacity(256),
            log_seq: 0,
            fault: None,
            warning: None,
            draft: NewControlDraft::default(),
        }
    }

    pub fn ensure_variable(&mut self, name: &str) -> Arc<MemoryVariable> {
        if let Some(&idx) = self.var_by_name.get(name) {
            return Arc::clone(&self.variables[idx]);
        }
        let idx = self.variables.len();
        let id = BRIDGE_VAR_ID_BASE | (idx as u64 + 1);
        let var = Arc::new(MemoryVariable {
            id,
            name: name.to_owned(),
            address: 0xE000_0000u32.wrapping_add((idx as u32) * 4),
            scalar: ScalarType::F64,
            little_endian: true,
        });
        self.variables.push(Arc::clone(&var));
        self.var_by_name.insert(name.to_owned(), idx);
        var
    }

    pub fn push_log(&mut self, level: EventLevel, message: impl Into<String>) -> RuntimeEvent {
        self.log_seq = self.log_seq.wrapping_add(1);
        let ev = RuntimeEvent {
            sequence: self.log_seq,
            timestamp: SystemTime::now(),
            level,
            message: message.into(),
        };
        if self.logs.len() >= 1000 {
            self.logs.pop_front();
        }
        self.logs.push_back(ev.clone());
        ev
    }

    pub fn signals(&self) -> Vec<Signal> {
        self.variables
            .iter()
            .cloned()
            .map(Signal::Memory)
            .collect()
    }

    pub fn unit_for(&self, signal: &Signal) -> Option<&str> {
        match signal {
            Signal::Memory(v) => self
                .channel_units
                .get(&v.name)
                .map(String::as_str)
                .filter(|u| !u.is_empty()),
            _ => None,
        }
    }
}

fn empty_bridge_sample(session: u64) -> Sample {
    Sample {
        captured_at: None,
        channels: Arc::default(),
        variables: Arc::default(),
        session,
        time: 0.0,
        iq_a: f64::NAN,
        speed_rpm: f64::NAN,
        target_rpm: f64::NAN,
        bus_v: f64::NAN,
        motor_position_rad: f64::NAN,
        output_position_rad: f64::NAN,
        ..Sample::default()
    }
}

fn parse_event_level(raw: &str) -> EventLevel {
    match raw.trim().to_ascii_lowercase().as_str() {
        "error" | "err" | "fault" => EventLevel::Error,
        "warning" | "warn" => EventLevel::Warning,
        "success" | "ok" => EventLevel::Success,
        _ => EventLevel::Info,
    }
}

impl Workbench {
    pub fn native_sampling(&self) -> bool {
        match self.runtime.transport {
            abd_core::TransportKind::Jlink => self.connected(),
            abd_core::TransportKind::Ethercat => self.runtime.ethercat.snapshot.running,
            abd_core::TransportKind::CanFd => false,
        }
    }

    pub fn gui_bridge_active(&self) -> bool {
        !self.native_sampling() && self.runtime.gui_bridge.online
    }

    pub fn gui_bridge_has_session(&self) -> bool {
        !self.native_sampling()
            && (self.runtime.gui_bridge.online
                || !self.runtime.gui_bridge.controls.is_empty()
                || !self.runtime.gui_bridge.variables.is_empty())
    }

    pub(crate) fn sync_gui_bridge_control_keys(&self) {
        if let Some(host) = &self.runtime.gui_bridge.host {
            let keys: Vec<String> = self
                .runtime
                .gui_bridge
                .controls
                .iter()
                .map(|c| c.spec.key.clone())
                .collect();
            host.set_control_keys(keys);
        }
    }

    pub(crate) fn send_gui_control_write(&mut self, index: usize, value: Value) {
        let Some(entry) = self.runtime.gui_bridge.controls.get_mut(index) else {
            return;
        };
        let key = entry.spec.key.clone();
        entry.last_sent = Some(Instant::now());
        entry.last_error = None;
        if let Some(host) = &self.runtime.gui_bridge.host {
            let seq = host.enqueue_write(key, value);
            entry.pending_seq = Some(seq);
        }
    }

    pub(crate) fn disconnect_gui_bridge(&mut self) {
        if let Some(host) = &self.runtime.gui_bridge.host {
            host.mark_disconnected();
        }
        if self.runtime.gui_bridge.online {
            self.runtime.gui_bridge.online = false;
            self.runtime
                .gui_bridge
                .push_log(EventLevel::Info, "已断开外部数据流会话");
        }
    }

    pub(crate) fn poll_gui_bridge(&mut self) -> Vec<Sample> {
        let Some(host) = &self.runtime.gui_bridge.host else {
            return Vec::new();
        };
        let events = host.drain_events();
        if events.is_empty() {
            return Vec::new();
        }
        let now = self.started.elapsed().as_secs_f64();
        let mut out_samples = Vec::new();
        let mut auto_seed_signals = false;
        let mut requested_panels: Option<Vec<Vec<String>>> = None;

        for event in events {
            match event {
                GuiBridgeEvent::SessionOpened {
                    source,
                    channels,
                    panels,
                    controls,
                    window_seconds,
                    focus_operate,
                } => {
                    if focus_operate && !self.native_sampling() {
                        self.mode = Mode::Operate;
                    }
                    if let Some(win) = window_seconds {
                        self.scope.view.window_seconds = win.clamp(0.01, 3600.0);
                    }
                    let gb = &mut self.runtime.gui_bridge;
                    gb.session_id = gb.session_id.wrapping_add(1).max(1_000_000);
                    gb.online = true;
                    gb.source = source.clone();
                    gb.fault = None;
                    gb.warning = None;
                    gb.variables.clear();
                    gb.var_by_name.clear();
                    gb.latest_values.clear();
                    gb.latest_sample = empty_bridge_sample(gb.session_id);
                    for GuiChannelSpec { name, unit } in channels {
                        gb.ensure_variable(&name);
                        if !unit.is_empty() {
                            gb.channel_units.insert(name, unit);
                        }
                    }
                    gb.controls = controls
                        .into_iter()
                        .map(|spec| {
                            if let Some(u) = &spec.unit
                                && !u.is_empty()
                            {
                                gb.channel_units.insert(spec.key.clone(), u.clone());
                            }
                            GuiControlEntry::from_spec(spec)
                        })
                        .collect();
                    gb.push_log(EventLevel::Success, format!("外部会话已接入: {source}"));
                    if !panels.is_empty() {
                        requested_panels = Some(panels);
                    } else {
                        auto_seed_signals = true;
                    }
                }
                GuiBridgeEvent::SessionClosed => {
                    self.runtime.gui_bridge.online = false;
                    self.runtime
                        .gui_bridge
                        .push_log(EventLevel::Info, "外部会话已结束");
                }
                GuiBridgeEvent::RowsBatch { columns, rows } => {
                    let gb = &mut self.runtime.gui_bridge;
                    if gb.session_id == 0 {
                        gb.session_id = 1_000_000;
                        auto_seed_signals = true;
                    }
                    gb.online = true;
                    if gb.source.is_empty() {
                        gb.source = "rtlink".into();
                    }
                    let had_no_vars = gb.variables.is_empty();
                    let col_vars: Vec<Arc<MemoryVariable>> = columns
                        .iter()
                        .map(|name| gb.ensure_variable(name))
                        .collect();
                    if had_no_vars && !col_vars.is_empty() {
                        auto_seed_signals = true;
                    }
                    let now_inst = Instant::now();
                    for row in rows {
                        let Some(&t_s) = row.first() else {
                            continue;
                        };
                        if !t_s.is_finite() {
                            continue;
                        }
                        for (c_idx, var) in col_vars.iter().enumerate() {
                            if let Some(&val) = row.get(c_idx + 1)
                                && val.is_finite()
                            {
                                gb.latest_values.insert(var.name.clone(), val);
                            }
                        }
                        let mut readings = Vec::with_capacity(gb.variables.len());
                        for var in &gb.variables {
                            let val = gb
                                .latest_values
                                .get(&var.name)
                                .copied()
                                .unwrap_or(f64::NAN);
                            readings.push(VariableReading {
                                variable: Arc::clone(var),
                                value: val,
                            });
                        }
                        let mut sample = empty_bridge_sample(gb.session_id);
                        sample.captured_at = Some(now_inst);
                        sample.time = t_s;
                        sample.variables = readings.into();
                        gb.latest_sample = sample.clone();
                        out_samples.push(sample);
                    }
                    for ctrl in &mut gb.controls {
                        if let Some(&v) = gb.latest_values.get(&ctrl.spec.key) {
                            ctrl.sync_from_f64(v);
                        }
                    }
                }
                GuiBridgeEvent::ControlsUpdated(specs) => {
                    let gb = &mut self.runtime.gui_bridge;
                    gb.controls = specs.into_iter().map(GuiControlEntry::from_spec).collect();
                    self.sync_gui_bridge_control_keys();
                }
                GuiBridgeEvent::ControlValues(map) => {
                    let gb = &mut self.runtime.gui_bridge;
                    for (k, v) in map {
                        for ctrl in &mut gb.controls {
                            if ctrl.spec.key.eq_ignore_ascii_case(&k)
                                && ctrl.can_accept_external_sync()
                            {
                                ctrl.sync_from_json(&v);
                            }
                        }
                    }
                }
                GuiBridgeEvent::WriteAck(ack) => {
                    let gb = &mut self.runtime.gui_bridge;
                    if let Some(ctrl) = gb.controls.iter_mut().find(|c| c.spec.key == ack.key) {
                        if ctrl.pending_seq == Some(ack.seq) {
                            ctrl.pending_seq = None;
                        }
                        if ack.ok {
                            ctrl.last_error = None;
                            if let Some(v) = &ack.value {
                                ctrl.sync_from_json(v);
                            }
                        } else {
                            ctrl.last_error = ack.message.clone();
                        }
                    }
                    if ack.ok {
                        let val_txt = ack
                            .value
                            .as_ref()
                            .map(value_to_short_text)
                            .unwrap_or_else(|| "OK".into());
                        gb.push_log(
                            EventLevel::Info,
                            format!("控制写入: {} = {val_txt}", ack.key),
                        );
                    } else {
                        let err = ack.message.unwrap_or_else(|| "写入失败".into());
                        gb.push_log(
                            EventLevel::Error,
                            format!("控制写入失败 ({}): {err}", ack.key),
                        );
                        self.runtime_notifications
                            .push(EventLevel::Error, format!("{}: {err}", ack.key), now);
                    }
                }
                GuiBridgeEvent::Log(entry) => {
                    let level = parse_event_level(&entry.level);
                    self.runtime
                        .gui_bridge
                        .push_log(level, entry.message.clone());
                    if matches!(level, EventLevel::Error | EventLevel::Warning) {
                        self.runtime_notifications.push(level, entry.message, now);
                    }
                }
                GuiBridgeEvent::Fault(msg) => {
                    self.runtime.gui_bridge.fault = msg.clone();
                    if let Some(m) = msg {
                        self.runtime
                            .gui_bridge
                            .push_log(EventLevel::Error, format!("故障: {m}"));
                        self.runtime_notifications
                            .push(EventLevel::Error, m, now);
                    } else {
                        self.runtime
                            .gui_bridge
                            .push_log(EventLevel::Info, "故障状态已清除");
                    }
                }
                GuiBridgeEvent::Warning(msg) => {
                    self.runtime.gui_bridge.warning = msg.clone();
                    if let Some(m) = msg {
                        self.runtime
                            .gui_bridge
                            .push_log(EventLevel::Warning, format!("警告: {m}"));
                        self.runtime_notifications
                            .push(EventLevel::Warning, m, now);
                    } else {
                        self.runtime
                            .gui_bridge
                            .push_log(EventLevel::Info, "警告状态已清除");
                    }
                }
            }
        }

        if !self.native_sampling() {
            if let Some(panels) = requested_panels {
                let mut next_signals = Signals::default();
                for group in panels {
                    let panel_id = next_signals.add_panel();
                    for ch_name in group {
                        let var = self.runtime.gui_bridge.ensure_variable(&ch_name);
                        next_signals.drop_on(Signal::Memory(var), Some(panel_id), false);
                    }
                }
                self.scope.signals = next_signals;
                self.scope.view.fit_y();
            } else if auto_seed_signals && self.scope.signals.items().is_empty() && !self.runtime.gui_bridge.variables.is_empty() {
                let panel_id = self.scope.signals.add_panel();
                for var in self.runtime.gui_bridge.variables.iter().take(6) {
                    self.scope
                        .signals
                        .drop_on(Signal::Memory(Arc::clone(var)), Some(panel_id), false);
                }
                self.scope.view.fit_y();
            }
        }

        out_samples
    }
}
