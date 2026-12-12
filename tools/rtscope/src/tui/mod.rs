use crate::hub::{
    HubState, RtlinkBridge, normalize_controls_json, parse_widget_spec, spawn_demo_generator,
    spawn_stdin_reader, spawn_tail_reader, spawn_udp_reader,
};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs,
        canvas::{Canvas, Line as CanvasLine},
    },
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{self, IsTerminal, Stdout},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const SERIES_COLORS: &[Color] = &[
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::Cyan,
    Color::LightMagenta,
    Color::LightBlue,
    Color::Yellow,
    Color::Green,
];

fn is_wide_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
    )
}

fn cell_width(s: &str) -> usize {
    s.chars().map(|c| if is_wide_cjk(c) { 2 } else { 1 }).sum()
}

fn rect_contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x.saturating_add(r.width) && row >= r.y && row < r.y.saturating_add(r.height)
}

fn clamp_time_window(start: f64, width: f64) -> (f64, f64) {
    let w = width.clamp(0.02, 3600.0);
    let s = if start.is_finite() { start.max(0.0) } else { 0.0 };
    (s, s + w)
}

fn nice_time_step(raw_step: f64) -> f64 {
    if !raw_step.is_finite() || raw_step <= 0.0 {
        return 0.5;
    }
    let exp = raw_step.log10().floor();
    let base = 10.0_f64.powf(exp);
    let frac = raw_step / base;
    let nice = if frac <= 1.2 {
        1.0
    } else if frac <= 2.2 {
        2.0
    } else if frac <= 5.5 {
        5.0
    } else {
        10.0
    };
    (nice * base).max(0.005)
}

fn compute_time_ticks(t0: f64, t1: f64, width: u16) -> (f64, Vec<f64>) {
    let lo = t0.max(0.0);
    let hi = t1.max(lo + 1e-4);
    let span = hi - lo;
    let target = ((width as usize) / 14).clamp(2, 7) as f64;
    let step = nice_time_step(span / target);
    let first_k = (lo / step).ceil() as i64;
    let last_k = (hi / step).floor() as i64;
    let mut ticks = Vec::new();
    for k in first_k..=last_k.min(first_k + 32) {
        let v = (k as f64 * step).max(0.0);
        if v >= lo - 1e-9 && v <= hi + 1e-9 {
            ticks.push((v * 1e6).round() / 1e6);
        }
    }
    if ticks.is_empty() {
        ticks.push(lo);
        ticks.push(hi);
    }
    (step, ticks)
}

fn format_time_label(t: f64, step: f64) -> String {
    let v = if t.abs() < 1e-9 { 0.0 } else { t.max(0.0) };
    if step < 0.05 {
        format!("{v:.3}s")
    } else if step < 1.0 {
        format!("{v:.2}s")
    } else if step < 10.0 {
        format!("{v:.1}s")
    } else {
        format!("{v:.0}s")
    }
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<(Self, Terminal<CrosstermBackend<Stdout>>), String> {
        enable_raw_mode().map_err(|e| format!("无法启用终端 Raw 模式: {e}"))?;
        let mut stdout = io::stdout();
        if let Err(e) = execute!(stdout, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(format!("无法切换终端缓冲区: {e}"));
        }
        let backend = CrosstermBackend::new(stdout);
        match Terminal::new(backend) {
            Ok(term) => Ok((Self, term)),
            Err(e) => {
                let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
                let _ = disable_raw_mode();
                Err(format!("初始化终端界面失败: {e}"))
            }
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
    }
}

pub struct TuiConfig {
    pub input: Option<PathBuf>,
    pub tail: Option<PathBuf>,
    pub udp: Option<u16>,
    pub stdin: bool,
    pub demo: bool,
    pub rate_hz: Option<f64>,
    pub window_s: f64,
    pub max_points: usize,
    pub title: String,
    pub panels: Vec<Vec<String>>,
    pub controls: Vec<Value>,
    pub rtlink_device: Option<String>,
    pub rtlink_elf: Option<String>,
    pub rtlink_profile: Option<String>,
    pub rtlink_udp_tx: Option<String>,
    pub rtlink_probe: Option<String>,
    pub rtlink_speed_khz: Option<u32>,
    pub rtlink_transport: Option<String>,
    pub rtlink_interface: Option<String>,
    pub rtlink_slave: Option<u16>,
    pub rtlink_confirm_core_halt: bool,
}

struct ScopePanel {
    title: String,
    channels: Vec<String>,
    hidden: HashSet<String>,
}

struct ScopePage {
    name: String,
    panels: Vec<ScopePanel>,
    active_panel: usize,
    next_panel_seq: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Stats,
    Control,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TopAction {
    NewPage,
    NewPanel,
    Pause,
    Follow,
    Clear,
    ToggleSide,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageBarAction {
    SelectPage(usize),
    ClosePage(usize),
    ScrollLeft,
    ScrollRight,
}

#[derive(Default)]
struct ScopeUiHits {
    top_buttons: Vec<(u16, u16, TopAction)>,
    page_buttons: Vec<(u16, u16, PageBarAction)>,
    panel_rects: Vec<(Rect, Rect)>,
    panel_close_rects: Vec<(Rect, usize)>,
    empty_add_panel_rect: Option<Rect>,
    side_tabs_rect: Option<Rect>,
    side_tab_split_x: u16,
    stats_table_rect: Option<Rect>,
    control_table_rect: Option<Rect>,
}

struct ChannelStats {
    name: String,
    color: Color,
    hidden: bool,
    latest: f64,
    mean: f64,
    max: f64,
    min: f64,
    rms: f64,
}

struct ScopeTuiApp {
    title: String,
    hub: Arc<Mutex<HubState>>,
    rtlink: Arc<RtlinkBridge>,
    pages: Vec<ScopePage>,
    active_page: usize,
    next_page_seq: usize,
    page_scroll: usize,
    follow_active_page: bool,
    auto_populated: bool,
    window_s: f64,
    follow: bool,
    paused: bool,
    pan_end_s: Option<f64>,
    frozen_rows: Option<(Vec<String>, Vec<Vec<f64>>)>,
    sidebar_open: bool,
    side_tab: SideTab,
    controls: Vec<Value>,
    control_table: TableState,
    stats_table: TableState,
    editing_control: bool,
    edit_buf: String,
    last_ingested: u64,
    last_data_at: Option<Instant>,
    measured_hz: f64,
    status_msg: String,
    status_err: bool,
    should_quit: bool,
    hits: ScopeUiHits,
    drag_pan: Option<(u16, f64, u16)>,
    drag_slider: Option<usize>,
    last_click: Option<(Instant, u16, u16)>,
}

fn fmt_val(v: f64) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let clean = if v.abs() < 1e-12 { 0.0 } else { v };
    let a = clean.abs();
    if a >= 1000.0 {
        format!("{clean:.1}")
    } else if a >= 10.0 {
        format!("{clean:.2}")
    } else {
        format!("{clean:.3}")
    }
}

impl ScopeTuiApp {
    fn set_status(&mut self, msg: impl Into<String>, err: bool) {
        self.status_msg = msg.into();
        self.status_err = err;
    }

    fn latest_hub_time(&self) -> f64 {
        self.hub
            .lock()
            .ok()
            .and_then(|g| g.buffer.back().and_then(|r| r.first().copied()))
            .unwrap_or(0.0)
            .max(0.0)
    }

    fn snapshot_data(&mut self) -> (Vec<String>, Vec<Vec<f64>>, Option<String>, Option<String>) {
        if self.paused
            && let Some((ch, rows)) = &self.frozen_rows
        {
            let (fault, warning) = self
                .hub
                .lock()
                .ok()
                .map(|g| (g.fault.clone(), g.warning.clone()))
                .unwrap_or((None, None));
            return (ch.clone(), rows.clone(), fault, warning);
        }
        let Ok(guard) = self.hub.lock() else {
            return (Vec::new(), Vec::new(), None, None);
        };
        let channels = guard.channels.clone();
        let rows: Vec<Vec<f64>> = guard.buffer.iter().cloned().collect();
        let fault = guard.fault.clone();
        let warning = guard.warning.clone();
        if self.paused {
            self.frozen_rows = Some((channels.clone(), rows.clone()));
        }
        (channels, rows, fault, warning)
    }

    fn current_page(&self) -> &ScopePage {
        &self.pages[self.active_page.min(self.pages.len().saturating_sub(1))]
    }

    fn current_page_mut(&mut self) -> &mut ScopePage {
        let idx = self.active_page.min(self.pages.len().saturating_sub(1));
        self.active_page = idx;
        &mut self.pages[idx]
    }

    fn sync_panels(&mut self, all_channels: &[String]) {
        if self.pages.is_empty() {
            self.pages.push(ScopePage {
                name: "示波器 1".into(),
                panels: vec![ScopePanel {
                    title: "子示波器 1".into(),
                    channels: all_channels.iter().take(6).cloned().collect(),
                    hidden: HashSet::new(),
                }],
                active_panel: 0,
                next_panel_seq: 2,
            });
            self.active_page = 0;
            self.auto_populated = !all_channels.is_empty();
        } else if !self.auto_populated && !all_channels.is_empty() {
            if let Some(first_panel) = self.pages[0].panels.first_mut()
                && first_panel.channels.is_empty()
            {
                first_panel.channels = all_channels.iter().take(6).cloned().collect();
            }
            self.auto_populated = true;
        }
        if self.active_page >= self.pages.len() {
            self.active_page = self.pages.len().saturating_sub(1);
        }
        let page = self.current_page_mut();
        if page.active_panel >= page.panels.len() {
            page.active_panel = page.panels.len().saturating_sub(1);
        }
    }

    fn compute_window(&self, rows: &[Vec<f64>]) -> (f64, f64) {
        let win = self.window_s.clamp(0.02, 3600.0);
        let last_t = rows
            .last()
            .and_then(|r| r.first().copied())
            .unwrap_or(0.0)
            .max(0.0);
        if self.follow {
            clamp_time_window(last_t - win, win)
        } else {
            let end_t = self.pan_end_s.unwrap_or(last_t).max(win);
            clamp_time_window(end_t - win, win)
        }
    }

    fn compute_stats(
        &self,
        channels: &[String],
        rows: &[Vec<f64>],
        t0: f64,
        t1: f64,
    ) -> Vec<ChannelStats> {
        let mut out = Vec::with_capacity(channels.len());
        let page = self.current_page();
        let active_hidden = page.panels.get(page.active_panel).map(|p| &p.hidden);
        for (idx, ch_name) in channels.iter().enumerate() {
            let col = idx + 1;
            let mut latest = f64::NAN;
            let mut sum = 0.0;
            let mut sq_sum = 0.0;
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut cnt = 0usize;
            for r in rows {
                let Some(&t) = r.first() else {
                    continue;
                };
                if t < t0 || t > t1 {
                    continue;
                }
                if let Some(&v) = r.get(col)
                    && v.is_finite()
                {
                    latest = v;
                    sum += v;
                    sq_sum += v * v;
                    min = min.min(v);
                    max = max.max(v);
                    cnt += 1;
                }
            }
            let (mean, rms) = if cnt > 0 {
                (sum / cnt as f64, (sq_sum / cnt as f64).sqrt())
            } else {
                (f64::NAN, f64::NAN)
            };
            let hidden = active_hidden.is_some_and(|h| h.contains(ch_name));
            out.push(ChannelStats {
                name: ch_name.clone(),
                color: SERIES_COLORS[idx % SERIES_COLORS.len()],
                hidden,
                latest,
                mean,
                max: if cnt > 0 { max } else { f64::NAN },
                min: if cnt > 0 { min } else { f64::NAN },
                rms,
            });
        }
        out
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if !self.paused {
            self.frozen_rows = None;
        }
        self.set_status(if self.paused { "波形显示已暂停" } else { "波形显示已恢复" }, false);
    }

    fn restore_follow(&mut self) {
        self.follow = true;
        self.pan_end_s = None;
        self.set_status("已恢复自动跟随最新数据", false);
    }

    fn add_new_panel(&mut self) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let page = self.current_page_mut();
        let seq = page.next_panel_seq;
        page.next_panel_seq += 1;
        let title = format!("子示波器 {seq}");
        page.panels.push(ScopePanel {
            title: title.clone(),
            channels: all_chs,
            hidden: HashSet::new(),
        });
        page.active_panel = page.panels.len() - 1;
        self.set_status(format!("已新建子示波器: {title}"), false);
    }

    fn remove_panel_at(&mut self, idx: usize) {
        let page = self.current_page_mut();
        if idx >= page.panels.len() {
            self.set_status("当前页面没有可删除的子示波器", true);
            return;
        }
        let removed = page.panels.remove(idx);
        if page.panels.is_empty() {
            page.active_panel = 0;
        } else if page.active_panel >= page.panels.len() {
            page.active_panel = page.panels.len() - 1;
        }
        self.set_status(format!("已删除子示波器: {}", removed.title), false);
    }

    fn remove_active_panel(&mut self) {
        let idx = self.current_page().active_panel;
        self.remove_panel_at(idx);
    }

    fn add_new_page(&mut self) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let seq = self.next_page_seq;
        self.next_page_seq += 1;
        let name = format!("示波器 {seq}");
        self.pages.push(ScopePage {
            name: name.clone(),
            panels: vec![ScopePanel {
                title: "子示波器 1".into(),
                channels: all_chs.into_iter().take(6).collect(),
                hidden: HashSet::new(),
            }],
            active_panel: 0,
            next_panel_seq: 2,
        });
        self.active_page = self.pages.len() - 1;
        self.follow_active_page = true;
        self.set_status(format!("已新建独立示波器页面: {name}"), false);
    }

    fn remove_page_at(&mut self, idx: usize) {
        if self.pages.len() <= 1 {
            self.set_status("至少保留一个示波器页面", true);
            return;
        }
        if idx >= self.pages.len() {
            return;
        }
        let removed = self.pages.remove(idx);
        if self.active_page >= self.pages.len() {
            self.active_page = self.pages.len() - 1;
        } else if idx < self.active_page {
            self.active_page = self.active_page.saturating_sub(1);
        }
        self.follow_active_page = true;
        self.set_status(format!("已关闭示波器页面: {}", removed.name), false);
    }

    fn clear_buffer(&mut self) {
        if let Ok(mut guard) = self.hub.lock() {
            guard.clear();
        }
        self.frozen_rows = None;
        self.pan_end_s = None;
        self.follow = true;
        self.last_ingested = 0;
        self.set_status("已清空缓冲区波形", false);
    }

    fn toggle_channel_at(&mut self, idx: usize, solo: bool) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let Some(ch_name) = all_chs.get(idx).cloned() else {
            return;
        };
        let page = self.current_page_mut();
        let Some(panel) = page.panels.get_mut(page.active_panel) else {
            return;
        };
        if !panel.channels.is_empty() && !panel.channels.contains(&ch_name) {
            panel.channels.push(ch_name.clone());
        }
        if solo {
            let candidates: Vec<String> = if panel.channels.is_empty() {
                all_chs
            } else {
                panel.channels.clone()
            };
            let already_solo = !panel.hidden.contains(&ch_name)
                && candidates.iter().filter(|c| *c != &ch_name).all(|c| panel.hidden.contains(c));
            panel.hidden.clear();
            if !already_solo {
                for c in candidates {
                    if c != ch_name {
                        panel.hidden.insert(c);
                    }
                }
            }
        } else if panel.hidden.contains(&ch_name) {
            panel.hidden.remove(&ch_name);
        } else {
            panel.hidden.insert(ch_name);
        }
    }

    fn apply_control_value(&mut self, idx: usize, new_val: Value) {
        let Some(ctrl) = self.controls.get(idx).cloned() else {
            return;
        };
        let key = ctrl["key"].as_str().unwrap_or("").to_owned();
        let label = ctrl["label"].as_str().unwrap_or(&key).to_owned();
        let started = Instant::now();
        let item = json!({
            "key": key,
            "value": new_val,
        });
        match self.rtlink.write_items(&[item], &json!({})) {
            Ok(_) => {
                self.controls[idx]["value"] = new_val.clone();
                self.set_status(
                    format!(
                        "已写入 {label} = {new_val} ({} ms)",
                        started.elapsed().as_millis()
                    ),
                    false,
                );
            }
            Err(err) => {
                self.set_status(format!("写入失败 ({label}): {err}"), true);
            }
        }
    }

    fn set_slider_ratio(&mut self, idx: usize, ratio: f64) {
        let Some(ctrl) = self.controls.get(idx) else {
            return;
        };
        let mn = ctrl["min"].as_f64().unwrap_or(0.0);
        let mx = ctrl["max"].as_f64().unwrap_or(1.0);
        let step = ctrl["step"].as_f64().unwrap_or(0.01).max(1e-6);
        let raw = mn + (mx - mn) * ratio.clamp(0.0, 1.0);
        let snapped = (((raw - mn) / step).round() * step + mn).clamp(mn.min(mx), mn.max(mx));
        let rounded = (snapped * 1e6).round() / 1e6;
        self.apply_control_value(idx, json!(rounded));
    }

    fn step_selected_control(&mut self, dir: f64) {
        let Some(idx) = self.control_table.selected().filter(|&i| i < self.controls.len()) else {
            return;
        };
        let widget = self.controls[idx]["widget"].as_str().unwrap_or("number");
        match widget {
            "switch" => {
                let on_val = self.controls[idx]
                    .get("on")
                    .cloned()
                    .unwrap_or_else(|| json!(true));
                let off_val = self.controls[idx]
                    .get("off")
                    .cloned()
                    .unwrap_or_else(|| json!(false));
                let cur = self.controls[idx].get("value").cloned().unwrap_or(off_val.clone());
                let next = if cur == on_val { off_val } else { on_val };
                self.apply_control_value(idx, next);
            }
            "select" => {
                let Some(opts) = self.controls[idx]["options"].as_array().cloned() else {
                    return;
                };
                if opts.is_empty() {
                    return;
                }
                let cur = self.controls[idx].get("value");
                let pos = opts
                    .iter()
                    .position(|o| Some(&o["value"]) == cur)
                    .unwrap_or(0);
                let next_pos = if dir >= 0.0 {
                    (pos + 1) % opts.len()
                } else {
                    (pos + opts.len() - 1) % opts.len()
                };
                let next_val = opts[next_pos]["value"].clone();
                self.apply_control_value(idx, next_val);
            }
            "slider" | "number" => {
                let step = self.controls[idx]["step"].as_f64().unwrap_or(0.1).max(1e-6);
                let cur = self.controls[idx]["value"]
                    .as_f64()
                    .or_else(|| self.controls[idx]["min"].as_f64())
                    .unwrap_or(0.0);
                let mut next = cur + dir * step;
                if let Some(mn) = self.controls[idx]["min"].as_f64() {
                    next = next.max(mn);
                }
                if let Some(mx) = self.controls[idx]["max"].as_f64() {
                    next = next.min(mx);
                }
                let rounded = (next * 1e6).round() / 1e6;
                self.apply_control_value(idx, json!(rounded));
            }
            _ => {}
        }
    }

    fn begin_edit_selected_control(&mut self) {
        if let Some(idx) = self.control_table.selected().filter(|&i| i < self.controls.len()) {
            let w = self.controls[idx]["widget"].as_str().unwrap_or("number");
            if w == "switch" || w == "select" {
                self.step_selected_control(1.0);
            } else {
                self.edit_buf = self.controls[idx]
                    .get("value")
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                self.editing_control = true;
            }
        }
    }

    fn sync_profile_params(&mut self) {
        match self.rtlink.fetch_params(&json!({})) {
            Ok(val) => {
                let Some(arr) = val.get("parameters").and_then(Value::as_array) else {
                    self.set_status("未读取到任何 Profile 参数", true);
                    return;
                };
                if arr.is_empty() {
                    self.set_status("当前未配置 --profile 或 Profile 参数为空", true);
                    return;
                }
                let mut added = 0usize;
                for p in arr {
                    if p["readOnly"].as_bool() == Some(true) {
                        continue;
                    }
                    let Some(id) = p["id"].as_str() else {
                        continue;
                    };
                    if let Some(existing) = self.controls.iter_mut().find(|c| c["key"].as_str() == Some(id)) {
                        existing["value"] = p["value"].clone();
                        continue;
                    }
                    let label = p["name"].as_str().unwrap_or(id);
                    let ctrl = if p["type"].as_str() == Some("bool") {
                        json!({
                            "key": id,
                            "label": label,
                            "widget": "switch",
                            "off": false,
                            "on": true,
                            "value": p["value"]
                        })
                    } else if let (Some(mn), Some(mx)) = (p["minimum"].as_f64(), p["maximum"].as_f64()) {
                        let step = ((mx - mn).abs() / 100.0).max(0.001);
                        json!({
                            "key": id,
                            "label": label,
                            "widget": "slider",
                            "min": mn,
                            "max": mx,
                            "step": step,
                            "value": p["value"]
                        })
                    } else {
                        json!({
                            "key": id,
                            "label": label,
                            "widget": "number",
                            "step": 0.1,
                            "value": p["value"]
                        })
                    };
                    self.controls.push(ctrl);
                    added += 1;
                }
                if !self.controls.is_empty() && self.control_table.selected().is_none() {
                    self.control_table.select(Some(0));
                }
                self.side_tab = SideTab::Control;
                self.sidebar_open = true;
                self.set_status(
                    format!("已同步 Profile 参数 (新增 {added} 个控件, 共 {} 个)", self.controls.len()),
                    false,
                );
            }
            Err(e) => self.set_status(format!("同步参数失败: {e}"), true),
        }
    }
}

fn draw_scope_ui(f: &mut Frame, app: &mut ScopeTuiApp) {
    let (channels, rows, fault, warning) = app.snapshot_data();
    app.sync_panels(&channels);
    let (t0, t1) = app.compute_window(&rows);
    let stats = app.compute_stats(&channels, &rows, t0, t1);

    let area = f.area();
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(7),
            Constraint::Length(2),
        ])
        .split(area);

    let flowing = app
        .last_data_at
        .is_some_and(|t| t.elapsed() <= Duration::from_millis(1200));
    let (status_badge, bar_bg) = if fault.is_some() {
        (" 故障 ", Color::Rgb(150, 24, 32))
    } else if warning.is_some() {
        (" 警告 ", Color::Rgb(146, 92, 16))
    } else if flowing {
        (" 在线 ", Color::Rgb(20, 102, 58))
    } else {
        (" 离线 ", Color::Rgb(30, 36, 48))
    };
    let follow_badge = if app.follow { "跟随" } else { "漫游" };
    let rate_str = if flowing && !app.paused {
        format!("{:.0} Hz", app.measured_hz)
    } else {
        "0 Hz".into()
    };
    let extra_diag = if let Some(msg) = &fault {
        format!(" | {msg}")
    } else if let Some(msg) = &warning {
        format!(" | {msg}")
    } else {
        String::new()
    };
    let compact_top = root[0].width < 126;
    let prefix = if compact_top {
        format!(
            " {} |{}| {:.2}s({follow_badge}) ",
            app.title, status_badge, app.window_s,
        )
    } else {
        format!(
            " {} |{}|  {}  |  样本: {}  |  时窗: {:.2}s ({follow_badge}){}  ",
            app.title,
            status_badge,
            rate_str,
            rows.len(),
            app.window_s,
            extra_diag,
        )
    };

    let buttons: [(&str, &str, TopAction, Color, Color); 7] = [
        (
            " [+示波器] ",
            "[+示波器]",
            TopAction::NewPage,
            Color::Cyan,
            Color::Rgb(34, 52, 74),
        ),
        (
            " [+子示波器] ",
            "[+子示波器]",
            TopAction::NewPanel,
            Color::LightGreen,
            Color::Rgb(28, 56, 44),
        ),
        (
            if app.paused { " [继续] " } else { " [暂停] " },
            if app.paused { "[继续]" } else { "[暂停]" },
            TopAction::Pause,
            if app.paused { Color::Black } else { Color::White },
            if app.paused { Color::Yellow } else { Color::Rgb(46, 60, 82) },
        ),
        (
            " [跟随] ",
            "[跟随]",
            TopAction::Follow,
            if app.follow { Color::Black } else { Color::White },
            if app.follow { Color::Cyan } else { Color::Rgb(46, 60, 82) },
        ),
        (" [清空] ", "[清空]", TopAction::Clear, Color::White, Color::Rgb(46, 60, 82)),
        (
            if app.sidebar_open { " [收起侧栏] " } else { " [展开侧栏] " },
            "[侧栏]",
            TopAction::ToggleSide,
            Color::White,
            Color::Rgb(46, 60, 82),
        ),
        (" [退出] ", "[退出]", TopAction::Quit, Color::White, Color::Rgb(92, 36, 44)),
    ];

    app.hits.top_buttons.clear();
    let mut cur_x = cell_width(&prefix) as u16;
    let mut spans = vec![Span::styled(
        prefix,
        Style::default().fg(Color::White).bg(bar_bg).add_modifier(Modifier::BOLD),
    )];
    for (wide_lbl, short_lbl, act, fg, bg) in buttons {
        let lbl = if compact_top { short_lbl } else { wide_lbl };
        let w = cell_width(lbl) as u16;
        if cur_x + w <= root[0].width {
            app.hits.top_buttons.push((cur_x, cur_x + w, act));
            spans.push(Span::styled(
                lbl,
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            ));
            cur_x += w;
            if cur_x < root[0].width {
                spans.push(Span::styled(" ", Style::default().bg(bar_bg)));
                cur_x += 1;
            }
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(bar_bg)), root[0]);

    app.hits.page_buttons.clear();
    let page_bar_bg = Color::Rgb(20, 25, 34);
    let tabs_avail = root[1].width.saturating_sub(1);
    let multi_pages = app.pages.len() > 1;
    let close_lbl = "× ";
    let close_w = if multi_pages { cell_width(close_lbl) as u16 } else { 0 };
    let tab_widths: Vec<u16> = app
        .pages
        .iter()
        .map(|pg| cell_width(&format!(" {} ", pg.name)) as u16 + close_w + 1)
        .collect();
    let total_tabs_w: u16 = tab_widths.iter().sum();

    let (vis_start, vis_end, overflowed) = if total_tabs_w <= tabs_avail || app.pages.is_empty() {
        app.page_scroll = 0;
        app.follow_active_page = false;
        (0usize, app.pages.len(), false)
    } else {
        let arrow_budget = 8u16;
        let inner_budget = tabs_avail.saturating_sub(arrow_budget).max(12);
        let pack_from = |s: usize| -> usize {
            let mut used = 0u16;
            let mut e = s;
            while e < tab_widths.len() {
                let w = tab_widths[e];
                if e > s && used + w > inner_budget {
                    break;
                }
                used += w;
                e += 1;
            }
            e.max((s + 1).min(tab_widths.len()))
        };
        let mut start = app.page_scroll.min(app.pages.len() - 1);
        let mut end = pack_from(start);
        if app.follow_active_page {
            if app.active_page < start {
                start = app.active_page;
                end = pack_from(start);
            }
            while app.active_page >= end && start + 1 < app.pages.len() {
                start += 1;
                end = pack_from(start);
            }
            app.follow_active_page = false;
        }
        while start > 0 {
            let used: u16 = tab_widths[start - 1..end].iter().sum();
            if used <= inner_budget {
                start -= 1;
            } else {
                break;
            }
        }
        end = pack_from(start);
        app.page_scroll = start;
        (start, end, true)
    };

    let mut page_spans: Vec<Span> = vec![Span::styled(" ", Style::default().bg(page_bar_bg))];
    let mut px = 1u16;

    if overflowed && vis_start > 0 {
        let left_arrow = " ‹ ";
        let aw = cell_width(left_arrow) as u16;
        if px + aw <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + aw, PageBarAction::ScrollLeft));
            page_spans.push(Span::styled(
                left_arrow,
                Style::default()
                    .fg(Color::Yellow)
                    .bg(Color::Rgb(42, 52, 68))
                    .add_modifier(Modifier::BOLD),
            ));
            px += aw;
            page_spans.push(Span::styled(" ", Style::default().bg(page_bar_bg)));
            px += 1;
        }
    }

    for idx in vis_start..vis_end {
        let pg = &app.pages[idx];
        let active = idx == app.active_page;
        let tab_fg = if active { Color::Black } else { Color::Gray };
        let tab_bg = if active { Color::Cyan } else { Color::Rgb(36, 44, 58) };
        let name_lbl = format!(" {} ", pg.name);
        let nw = cell_width(&name_lbl) as u16;
        if px + nw + close_w <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + nw, PageBarAction::SelectPage(idx)));
            page_spans.push(Span::styled(
                name_lbl,
                Style::default().fg(tab_fg).bg(tab_bg).add_modifier(Modifier::BOLD),
            ));
            px += nw;
            if multi_pages {
                app.hits
                    .page_buttons
                    .push((px, px + close_w, PageBarAction::ClosePage(idx)));
                page_spans.push(Span::styled(
                    close_lbl,
                    Style::default()
                        .fg(if active { Color::Rgb(120, 16, 24) } else { Color::LightRed })
                        .bg(tab_bg)
                        .add_modifier(Modifier::BOLD),
                ));
                px += close_w;
            }
            if px < root[1].width {
                page_spans.push(Span::styled(" ", Style::default().bg(page_bar_bg)));
                px += 1;
            }
        }
    }

    if overflowed && vis_end < app.pages.len() {
        let right_arrow = " › ";
        let aw = cell_width(right_arrow) as u16;
        if px + aw <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + aw, PageBarAction::ScrollRight));
            page_spans.push(Span::styled(
                right_arrow,
                Style::default()
                    .fg(Color::Yellow)
                    .bg(Color::Rgb(42, 52, 68))
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(page_spans)).style(Style::default().bg(page_bar_bg)),
        root[1],
    );

    let side_w = if root[2].width >= 98 {
        Some(56u16)
    } else if root[2].width >= 86 {
        Some(53u16)
    } else {
        None
    };
    let body_areas = if app.sidebar_open
        && let Some(sw) = side_w
    {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(33), Constraint::Length(sw)])
            .split(root[2]);
        (cols[0], Some(cols[1]))
    } else {
        app.hits.side_tabs_rect = None;
        app.hits.stats_table_rect = None;
        app.hits.control_table_rect = None;
        (root[2], None)
    };

    draw_panels(f, app, &channels, &rows, t0, t1, body_areas.0);
    if let Some(side_rect) = body_areas.1 {
        draw_sidebar(f, app, &stats, side_rect);
    }

    let status_line = if app.editing_control {
        Line::from(vec![
            Span::styled(
                " 输入控制值 (Enter 写入设备, Esc 取消): ",
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.edit_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ])
    } else {
        let color = if app.status_err {
            Color::LightRed
        } else {
            Color::LightGreen
        };
        Line::from(vec![Span::styled(
            format!(" {} ", app.status_msg),
            Style::default().fg(color),
        )])
    };
    let help = " 鼠标: 点击 [+示波器]/[+子示波器]/[×] 增删页面与子窗 | 滚轮缩放 | 拖拽漫游 | 键盘: t/w 增删页面 | ,/. 切页 | n/x 增删子窗 | Space 暂停 | q 退出";
    let bot = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(root[3]);
    f.render_widget(Paragraph::new(status_line), bot[0]);
    f.render_widget(
        Paragraph::new(help).style(Style::default().fg(Color::DarkGray)),
        bot[1],
    );
}

fn build_time_axis_line(width: u16, t0: f64, x_hi: f64, step: f64, ticks: &[f64]) -> Line<'static> {
    let w = width as usize;
    if w == 0 {
        return Line::default();
    }
    let mut chars = vec!['─'; w];
    let span = (x_hi - t0).max(1e-6);
    let mut label_ranges: Vec<(usize, String)> = Vec::new();
    for &tk in ticks {
        let ratio = ((tk - t0) / span).clamp(0.0, 1.0);
        let pos = ((ratio * (w.saturating_sub(1) as f64)).round() as usize).min(w - 1);
        chars[pos] = '┴';
        let lbl = format_time_label(tk, step);
        let lw = lbl.len();
        if lw > w {
            continue;
        }
        let start = pos.saturating_sub(lw / 2).min(w - lw);
        let overlaps = label_ranges
            .iter()
            .any(|(prev_s, prev_l)| start < prev_s + prev_l.len() + 2 && start + lw + 2 > *prev_s);
        if !overlaps {
            label_ranges.push((start, lbl));
        }
    }
    for (start, lbl) in label_ranges {
        for (i, ch) in lbl.chars().enumerate() {
            if start + i < w {
                chars[start + i] = ch;
            }
        }
    }
    let text: String = chars.into_iter().collect();
    Line::from(Span::styled(text, Style::default().fg(Color::Gray)))
}

fn render_y_axis_gutter(f: &mut Frame, area: Rect, y_min: f64, y_max: f64) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let w = area.width.saturating_sub(1) as usize;
    let h = area.height as usize;
    let mut lines: Vec<Line> = (0..h)
        .map(|_| {
            Line::from(Span::styled(
                format!("{:>width$}│", "", width = w),
                Style::default().fg(Color::DarkGray),
            ))
        })
        .collect();
    let put_label = |lines: &mut [Line], row_idx: usize, val: f64, color: Color| {
        if row_idx < lines.len() {
            let mut s = fmt_val(val);
            if s.len() > w {
                s.truncate(w);
            }
            lines[row_idx] = Line::from(vec![
                Span::styled(format!("{s:>width$}", width = w), Style::default().fg(color)),
                Span::styled("┤", Style::default().fg(Color::DarkGray)),
            ]);
        }
    };
    put_label(&mut lines, 0, y_max, Color::Gray);
    if h >= 3 {
        put_label(&mut lines, h - 1, y_min, Color::Gray);
    }
    if h >= 5 {
        if y_min < 0.0 && y_max > 0.0 && (y_max - y_min).abs() > 1e-9 {
            let zero_ratio = (y_max - 0.0) / (y_max - y_min);
            let zero_row = ((zero_ratio * (h - 1) as f64).round() as usize).clamp(1, h - 2);
            if zero_row > 0 && zero_row + 1 < h {
                put_label(&mut lines, zero_row, 0.0, Color::Cyan);
            }
        } else {
            let mid = 0.5 * (y_min + y_max);
            put_label(&mut lines, h / 2, mid, Color::DarkGray);
        }
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_panels(
    f: &mut Frame,
    app: &mut ScopeTuiApp,
    channels: &[String],
    rows: &[Vec<f64>],
    t0: f64,
    t1: f64,
    area: Rect,
) {
    app.hits.panel_rects.clear();
    app.hits.panel_close_rects.clear();
    app.hits.empty_add_panel_rect = None;

    let page_idx = app.active_page.min(app.pages.len().saturating_sub(1));
    let panel_count = app.pages.get(page_idx).map(|p| p.panels.len()).unwrap_or(0);
    if panel_count == 0 {
        let empty_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(" 暂无子示波器 ");
        let inner = empty_block.inner(area);
        f.render_widget(empty_block, area);
        if inner.height >= 2 {
            let mid_y = inner.y + inner.height / 2;
            let msg_rect = Rect::new(inner.x, mid_y, inner.width, 1);
            app.hits.empty_add_panel_rect = Some(area);
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "  当前示波器页面暂无子示波器, 点击此处或 [+子示波器] (快捷键 n) 新建",
                    Style::default().fg(Color::Gray),
                ))),
                msg_rect,
            );
        }
        return;
    }

    let active_panel = app.pages[page_idx].active_panel;
    let panels_snapshot: Vec<(String, Vec<String>, HashSet<String>)> = app.pages[page_idx]
        .panels
        .iter()
        .map(|p| (p.title.clone(), p.channels.clone(), p.hidden.clone()))
        .collect();

    let constraints: Vec<Constraint> = (0..panel_count)
        .map(|_| Constraint::Ratio(1, panel_count as u32))
        .collect();
    let rects = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let t0 = t0.max(0.0);
    let x_hi = if t1 > t0 { t1 } else { t0 + 1.0 };

    for (p_idx, (p_title, p_channels, p_hidden)) in panels_snapshot.iter().enumerate() {
        let rect = rects[p_idx];
        let is_active = p_idx == active_panel;
        let active_chs: Vec<(usize, String, Color)> = if p_channels.is_empty() {
            channels
                .iter()
                .enumerate()
                .filter(|(_, c)| !p_hidden.contains(*c))
                .map(|(i, c)| (i + 1, c.clone(), SERIES_COLORS[i % SERIES_COLORS.len()]))
                .collect()
        } else {
            p_channels
                .iter()
                .filter(|c| !p_hidden.contains(*c))
                .filter_map(|c| {
                    channels
                        .iter()
                        .position(|x| x == c)
                        .map(|i| (i + 1, c.clone(), SERIES_COLORS[i % SERIES_COLORS.len()]))
                })
                .collect()
        };

        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        let max_buckets = (rect.width.saturating_sub(10) as usize * 2).max(64);
        let mut series_segments: Vec<(Color, Vec<(f64, f64)>)> = Vec::new();

        let start_row = rows.partition_point(|r| r.first().copied().unwrap_or(0.0) < t0);
        let end_row = rows.partition_point(|r| r.first().copied().unwrap_or(0.0) <= x_hi);
        let slice = &rows[start_row.min(rows.len())..end_row.min(rows.len())];

        for &(col, _, color) in &active_chs {
            let mut pts = Vec::new();
            if slice.len() <= max_buckets {
                for r in slice {
                    if let (Some(&t), Some(&v)) = (r.first(), r.get(col))
                        && t.is_finite()
                        && v.is_finite()
                        && t >= 0.0
                    {
                        y_min = y_min.min(v);
                        y_max = y_max.max(v);
                        pts.push((t, v));
                    }
                }
            } else {
                let step = (slice.len() / (max_buckets / 2).max(1)).max(1);
                for chunk in slice.chunks(step) {
                    let mut c_min: Option<(f64, f64)> = None;
                    let mut c_max: Option<(f64, f64)> = None;
                    for r in chunk {
                        if let (Some(&t), Some(&v)) = (r.first(), r.get(col))
                            && t.is_finite()
                            && v.is_finite()
                            && t >= 0.0
                        {
                            y_min = y_min.min(v);
                            y_max = y_max.max(v);
                            if c_min.is_none_or(|(_, mv)| v < mv) {
                                c_min = Some((t, v));
                            }
                            if c_max.is_none_or(|(_, mv)| v > mv) {
                                c_max = Some((t, v));
                            }
                        }
                    }
                    match (c_min, c_max) {
                        (Some(a), Some(b)) => {
                            if a.0 <= b.0 {
                                pts.push(a);
                                if (b.0 - a.0).abs() > 1e-12 || (b.1 - a.1).abs() > 1e-12 {
                                    pts.push(b);
                                }
                            } else {
                                pts.push(b);
                                pts.push(a);
                            }
                        }
                        (Some(a), None) | (None, Some(a)) => pts.push(a),
                        (None, None) => {}
                    }
                }
            }
            if !pts.is_empty() {
                series_segments.push((color, pts));
            }
        }

        if !y_min.is_finite() || !y_max.is_finite() {
            y_min = -1.2;
            y_max = 1.2;
        } else if (y_max - y_min).abs() < 1e-9 {
            let pad = y_max.abs().max(1.0) * 0.2;
            y_min -= pad;
            y_max += pad;
        } else {
            let pad = (y_max - y_min) * 0.08;
            y_min -= pad;
            y_max += pad;
        }

        let legend = if active_chs.is_empty() {
            "无激活通道".to_owned()
        } else {
            active_chs
                .iter()
                .map(|(_, name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let border_style = if is_active {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let title = format!(" {} [{}] ", p_title, legend);
        let outer_block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title);
        let inner = outer_block.inner(rect);
        f.render_widget(outer_block, rect);

        if rect.width >= 16 {
            let close_rect = Rect::new(rect.x + rect.width - 6, rect.y, 5, 1);
            app.hits.panel_close_rects.push((close_rect, p_idx));
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [×] ",
                    Style::default()
                        .fg(Color::LightRed)
                        .bg(Color::Rgb(42, 28, 34))
                        .add_modifier(Modifier::BOLD),
                ))),
                close_rect,
            );
        }

        if inner.width < 10 || inner.height < 3 {
            app.hits.panel_rects.push((rect, inner));
            continue;
        }

        let has_x_axis = inner.height >= 4;
        let (plot_row, x_axis_row) = if has_x_axis {
            let v = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(3), Constraint::Length(1)])
                .split(inner);
            (v[0], Some(v[1]))
        } else {
            (inner, None)
        };

        let y_gutter_w = if plot_row.width >= 28 { 8u16 } else { 0u16 };
        let (y_gutter_rect, canvas_rect) = if y_gutter_w > 0 {
            let h = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(y_gutter_w), Constraint::Min(10)])
                .split(plot_row);
            (Some(h[0]), h[1])
        } else {
            (None, plot_row)
        };

        app.hits.panel_rects.push((rect, canvas_rect));

        if let Some(yg) = y_gutter_rect {
            render_y_axis_gutter(f, yg, y_min, y_max);
        }

        let (tick_step, ticks) = compute_time_ticks(t0, x_hi, canvas_rect.width);
        let grid_ticks = ticks.clone();

        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .x_bounds([t0, x_hi])
            .y_bounds([y_min, y_max])
            .paint(move |ctx| {
                for &gt in &grid_ticks {
                    ctx.draw(&CanvasLine {
                        x1: gt,
                        y1: y_min,
                        x2: gt,
                        y2: y_max,
                        color: Color::Rgb(36, 44, 58),
                    });
                }
                if y_min <= 0.0 && y_max >= 0.0 {
                    ctx.draw(&CanvasLine {
                        x1: t0,
                        y1: 0.0,
                        x2: x_hi,
                        y2: 0.0,
                        color: Color::Rgb(62, 74, 94),
                    });
                }
                for (color, pts) in &series_segments {
                    for w in pts.windows(2) {
                        ctx.draw(&CanvasLine {
                            x1: w[0].0,
                            y1: w[0].1,
                            x2: w[1].0,
                            y2: w[1].1,
                            color: *color,
                        });
                    }
                }
            });
        f.render_widget(canvas, canvas_rect);

        if let Some(xr) = x_axis_row {
            if y_gutter_w > 0 {
                let x_cols = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Length(y_gutter_w), Constraint::Min(10)])
                    .split(xr);
                let unit_lbl = format!("{:>width$}┘", "t(s)", width = (y_gutter_w - 1) as usize);
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        unit_lbl,
                        Style::default().fg(Color::DarkGray),
                    ))),
                    x_cols[0],
                );
                let axis_line = build_time_axis_line(x_cols[1].width, t0, x_hi, tick_step, &ticks);
                f.render_widget(Paragraph::new(axis_line), x_cols[1]);
            } else {
                let axis_line = build_time_axis_line(xr.width, t0, x_hi, tick_step, &ticks);
                f.render_widget(Paragraph::new(axis_line), xr);
            }
        }
    }
}

fn draw_sidebar(f: &mut Frame, app: &mut ScopeTuiApp, stats: &[ChannelStats], area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(5)])
        .split(area);

    let tab_idx = match app.side_tab {
        SideTab::Stats => 0,
        SideTab::Control => 1,
    };
    let stat_tab_title = format!(" 统计 ({}) ", stats.len());
    let ctrl_tab_title = format!(" 控制 ({}) ", app.controls.len());
    app.hits.side_tabs_rect = Some(chunks[0]);
    app.hits.side_tab_split_x = chunks[0].x + cell_width(&stat_tab_title) as u16 + 2;

    let tabs = Tabs::new(vec![stat_tab_title, ctrl_tab_title])
        .select(tab_idx)
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(tabs, chunks[0]);

    match app.side_tab {
        SideTab::Stats => {
            app.hits.stats_table_rect = Some(chunks[1]);
            app.hits.control_table_rect = None;
            let rows: Vec<Row> = stats
                .iter()
                .map(|s| {
                    let style = if s.hidden {
                        Style::default().fg(Color::DarkGray)
                    } else {
                        Style::default().fg(s.color).add_modifier(Modifier::BOLD)
                    };
                    let marker = if s.hidden { "○ " } else { "● " };
                    Row::new(vec![
                        Cell::from(format!("{marker}{}", s.name)).style(style),
                        Cell::from(fmt_val(s.latest)),
                        Cell::from(fmt_val(s.mean)),
                        Cell::from(fmt_val(s.max)),
                        Cell::from(fmt_val(s.min)),
                        Cell::from(fmt_val(s.rms)),
                    ])
                })
                .collect();
            let table = Table::new(
                rows,
                [
                    Constraint::Min(11),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                ],
            )
            .column_spacing(1)
            .header(
                Row::new(vec!["通道", "最新", "平均值", "最大值", "最小值", "有效值"])
                    .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            )
            .block(Block::default().borders(Borders::ALL).title(" 统计 (左键显隐, 右键独显) "));
            f.render_stateful_widget(table, chunks[1], &mut app.stats_table);
        }
        SideTab::Control => {
            app.hits.stats_table_rect = None;
            app.hits.control_table_rect = Some(chunks[1]);
            if app.controls.is_empty() {
                let hint = Paragraph::new(
                    "  尚未配置控制项.\n\n  可通过 --widget / --controls 传入控件,\n  或配置 --profile 后按 p 同步参数.",
                )
                .block(Block::default().borders(Borders::ALL).title(" 控制 "));
                f.render_widget(hint, chunks[1]);
                return;
            }
            let rows: Vec<Row> = app
                .controls
                .iter()
                .map(|c| {
                    let label = c["label"]
                        .as_str()
                        .or_else(|| c["key"].as_str())
                        .unwrap_or("-");
                    let widget = c["widget"].as_str().unwrap_or("number");
                    let disp = match widget {
                        "switch" => {
                            let on_v = c.get("on").cloned().unwrap_or_else(|| json!(true));
                            let is_on = c.get("value") == Some(&on_v);
                            if is_on {
                                "[ ON ]".to_owned()
                            } else {
                                "[ OFF ]".to_owned()
                            }
                        }
                        "select" => {
                            let cur = c.get("value");
                            let lbl = c["options"]
                                .as_array()
                                .and_then(|arr| arr.iter().find(|o| Some(&o["value"]) == cur))
                                .and_then(|o| o["label"].as_str())
                                .unwrap_or("-");
                            format!("< {lbl} >")
                        }
                        "slider" => {
                            let mn = c["min"].as_f64().unwrap_or(0.0);
                            let mx = c["max"].as_f64().unwrap_or(1.0);
                            let v = c["value"].as_f64().unwrap_or(mn);
                            let ratio = if (mx - mn).abs() > 1e-9 {
                                ((v - mn) / (mx - mn)).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let filled = (ratio * 10.0).round() as usize;
                            let bar = format!(
                                "{}{}",
                                "#".repeat(filled),
                                "-".repeat(10usize.saturating_sub(filled))
                            );
                            format!("[{bar}] {}", fmt_val(v))
                        }
                        _ => c
                            .get("value")
                            .and_then(Value::as_f64)
                            .map(fmt_val)
                            .unwrap_or_else(|| "0".into()),
                    };
                    Row::new(vec![
                        Cell::from(label.to_owned()),
                        Cell::from(disp).style(
                            Style::default()
                                .fg(Color::LightYellow)
                                .add_modifier(Modifier::BOLD),
                        ),
                    ])
                })
                .collect();
            let table = Table::new(rows, [Constraint::Percentage(44), Constraint::Percentage(56)])
                .header(
                    Row::new(vec!["名称", "当前值 / 控件"])
                        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                )
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" 控制 (点击/拖拽调节, 双击输入) "),
                )
                .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
                .highlight_symbol("> ");
            f.render_stateful_widget(table, chunks[1], &mut app.control_table);
        }
    }
}

fn handle_scope_mouse(app: &mut ScopeTuiApp, mouse: MouseEvent) {
    if app.editing_control {
        return;
    }
    let col = mouse.column;
    let row = mouse.row;

    match mouse.kind {
        MouseEventKind::Up(_) => {
            app.drag_pan = None;
            app.drag_slider = None;
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some((start_col, start_end_t, canvas_w)) = app.drag_pan {
                let w = canvas_w.max(10) as f64;
                let dx_cols = col as f64 - start_col as f64;
                let dt = -dx_cols / w * app.window_s;
                let win = app.window_s.clamp(0.02, 3600.0);
                let last_t = app.latest_hub_time();
                let next_end = (start_end_t + dt).max(win);
                if last_t > win && next_end >= last_t {
                    app.follow = true;
                    app.pan_end_s = None;
                } else {
                    app.follow = false;
                    app.pan_end_s = Some(next_end.min(last_t.max(win)));
                }
                return;
            }
            if let Some(ctrl_idx) = app.drag_slider
                && let Some(tbl) = app.hits.control_table_rect
            {
                let val_x0 = tbl.x + (tbl.width * 44) / 100 + 2;
                let bar_w = 12.0_f64;
                let ratio = ((col as f64 - val_x0 as f64) / bar_w).clamp(0.0, 1.0);
                app.set_slider_ratio(ctrl_idx, ratio);
            }
        }
        MouseEventKind::ScrollUp => {
            if row == 1 {
                app.page_scroll = app.page_scroll.saturating_sub(1);
                app.follow_active_page = false;
                return;
            }
            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                app.step_selected_control(1.0);
                return;
            }
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let i = app.stats_table.selected().unwrap_or(0).saturating_sub(1);
                app.stats_table.select(Some(i));
                return;
            }
            app.window_s = (app.window_s * 0.82).clamp(0.02, 3600.0);
            if !app.follow
                && let Some(end_t) = app.pan_end_s
            {
                app.pan_end_s = Some(end_t.max(app.window_s));
            }
            app.set_status(format!("时间窗缩放至 {:.3} s", app.window_s), false);
        }
        MouseEventKind::ScrollDown => {
            if row == 1 {
                if !app.pages.is_empty() {
                    app.page_scroll = (app.page_scroll + 1).min(app.pages.len() - 1);
                    app.follow_active_page = false;
                }
                return;
            }
            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                app.step_selected_control(-1.0);
                return;
            }
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let total = app.hub.lock().map(|g| g.channels.len()).unwrap_or(0);
                if total > 0 {
                    let i = (app.stats_table.selected().unwrap_or(0) + 1).min(total - 1);
                    app.stats_table.select(Some(i));
                }
                return;
            }
            app.window_s = (app.window_s * 1.22).clamp(0.02, 3600.0);
            if !app.follow
                && let Some(end_t) = app.pan_end_s
            {
                app.pan_end_s = Some(end_t.max(app.window_s));
            }
            app.set_status(format!("时间窗缩放至 {:.3} s", app.window_s), false);
        }
        MouseEventKind::Down(MouseButton::Right) => {
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.stats_table.offset() + (row - data_y) as usize;
                    app.toggle_channel_at(idx, true);
                }
                return;
            }
            for (p_idx, (outer, _)) in app.hits.panel_rects.iter().enumerate() {
                if rect_contains(*outer, col, row) {
                    app.current_page_mut().active_panel = p_idx;
                    app.restore_follow();
                    return;
                }
            }
        }
        MouseEventKind::Down(MouseButton::Middle) => {
            if row == 1 {
                let page_acts = app.hits.page_buttons.clone();
                for (x0, x1, act) in page_acts {
                    if col >= x0 && col < x1 {
                        if let PageBarAction::SelectPage(idx) | PageBarAction::ClosePage(idx) = act {
                            app.remove_page_at(idx);
                            return;
                        }
                    }
                }
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            let is_double = app.last_click.is_some_and(|(t, lc, lr)| {
                t.elapsed() <= Duration::from_millis(380) && lc.abs_diff(col) <= 2 && lr == row
            });
            app.last_click = Some((Instant::now(), col, row));

            if row == 0 {
                let actions = app.hits.top_buttons.clone();
                for (x0, x1, act) in actions {
                    if col >= x0 && col < x1 {
                        match act {
                            TopAction::NewPage => app.add_new_page(),
                            TopAction::NewPanel => app.add_new_panel(),
                            TopAction::Pause => app.toggle_pause(),
                            TopAction::Follow => app.restore_follow(),
                            TopAction::Clear => app.clear_buffer(),
                            TopAction::ToggleSide => app.sidebar_open = !app.sidebar_open,
                            TopAction::Quit => app.should_quit = true,
                        }
                        return;
                    }
                }
            }

            if row == 1 {
                let page_acts = app.hits.page_buttons.clone();
                for (x0, x1, act) in page_acts {
                    if col >= x0 && col < x1 {
                        match act {
                            PageBarAction::SelectPage(idx) => {
                                if idx < app.pages.len() {
                                    app.active_page = idx;
                                    app.follow_active_page = true;
                                }
                            }
                            PageBarAction::ClosePage(idx) => app.remove_page_at(idx),
                            PageBarAction::ScrollLeft => {
                                app.page_scroll = app.page_scroll.saturating_sub(2);
                                app.follow_active_page = false;
                            }
                            PageBarAction::ScrollRight => {
                                if !app.pages.is_empty() {
                                    app.page_scroll = (app.page_scroll + 2).min(app.pages.len() - 1);
                                    app.follow_active_page = false;
                                }
                            }
                        }
                        return;
                    }
                }
            }

            for (close_rect, p_idx) in app.hits.panel_close_rects.clone() {
                if rect_contains(close_rect, col, row) {
                    app.remove_panel_at(p_idx);
                    return;
                }
            }

            if let Some(empty_r) = app.hits.empty_add_panel_rect
                && rect_contains(empty_r, col, row)
            {
                app.add_new_panel();
                return;
            }

            if let Some(tr) = app.hits.side_tabs_rect
                && rect_contains(tr, col, row)
            {
                app.side_tab = if col < app.hits.side_tab_split_x {
                    SideTab::Stats
                } else {
                    SideTab::Control
                };
                return;
            }

            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.stats_table.offset() + (row - data_y) as usize;
                    app.stats_table.select(Some(idx));
                    app.toggle_channel_at(idx, is_double);
                }
                return;
            }

            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.control_table.offset() + (row - data_y) as usize;
                    if idx < app.controls.len() {
                        app.control_table.select(Some(idx));
                        let widget = app.controls[idx]["widget"].as_str().unwrap_or("number");
                        if is_double && (widget == "slider" || widget == "number") {
                            app.begin_edit_selected_control();
                        } else if widget == "switch" || widget == "select" {
                            app.step_selected_control(1.0);
                        } else if widget == "slider" {
                            let val_x0 = tbl.x + (tbl.width * 44) / 100 + 2;
                            if col >= val_x0 {
                                let ratio = ((col as f64 - val_x0 as f64) / 12.0).clamp(0.0, 1.0);
                                app.set_slider_ratio(idx, ratio);
                                app.drag_slider = Some(idx);
                            }
                        }
                    }
                }
                return;
            }

            for (p_idx, (outer, canvas)) in app.hits.panel_rects.iter().copied().enumerate() {
                if rect_contains(outer, col, row) {
                    app.current_page_mut().active_panel = p_idx;
                    if is_double {
                        app.restore_follow();
                    } else if rect_contains(canvas, col, row) {
                        let win = app.window_s.clamp(0.02, 3600.0);
                        let last_t = app.latest_hub_time();
                        let cur_end = if app.follow {
                            last_t.max(win)
                        } else {
                            app.pan_end_s.unwrap_or(last_t).max(win)
                        };
                        app.drag_pan = Some((col, cur_end, canvas.width));
                    }
                    return;
                }
            }
        }
        _ => {}
    }
}

pub fn run_tui(config: TuiConfig) -> Result<Value, String> {
    let hub = Arc::new(Mutex::new(HubState::new(
        config.max_points,
        config.rate_hz,
        config.controls.clone(),
    )));
    let running = Arc::new(AtomicBool::new(true));

    if let Some(input_path) = &config.input {
        let content = std::fs::read_to_string(input_path)
            .map_err(|e| format!("无法读取波形文件 {}: {e}", input_path.display()))?;
        if let Ok(mut guard) = hub.lock() {
            for line in content.lines() {
                guard.ingest_line(line);
            }
        }
    }
    let static_ingested = if config.input.is_some()
        && !config.demo
        && config.tail.is_none()
        && config.udp.is_none()
        && !config.stdin
    {
        hub.lock().map(|g| g.total_ingested).unwrap_or(0)
    } else {
        0
    };

    if let Some(tail_path) = config.tail.clone() {
        spawn_tail_reader(tail_path, Arc::clone(&hub), Arc::clone(&running));
    }
    if let Some(udp_port) = config.udp {
        spawn_udp_reader(udp_port, Arc::clone(&hub), Arc::clone(&running))?;
    }
    if config.stdin {
        spawn_stdin_reader(Arc::clone(&hub), Arc::clone(&running));
    }
    if config.demo {
        spawn_demo_generator(Arc::clone(&hub), Arc::clone(&running));
    }

    let rtlink = Arc::new(RtlinkBridge::new(
        json!({
            "device": config.rtlink_device,
            "elf": config.rtlink_elf,
            "profile": config.rtlink_profile,
            "udpTx": config.rtlink_udp_tx,
            "probe": config.rtlink_probe,
            "speedKhz": config.rtlink_speed_khz,
            "transport": config.rtlink_transport,
            "interface": config.rtlink_interface,
            "slave": config.rtlink_slave,
        }),
        config.rtlink_confirm_core_halt,
    ));

    let init_panels: Vec<ScopePanel> = if config.panels.is_empty() {
        vec![ScopePanel {
            title: "子示波器 1".into(),
            channels: Vec::new(),
            hidden: HashSet::new(),
        }]
    } else {
        config
            .panels
            .iter()
            .enumerate()
            .map(|(i, chs)| ScopePanel {
                title: format!("子示波器 {}", i + 1),
                channels: chs.clone(),
                hidden: HashSet::new(),
            })
            .collect()
    };
    let has_explicit_panels = !config.panels.is_empty();
    let next_panel_seq = init_panels.len() + 1;
    let init_page = ScopePage {
        name: "示波器 1".into(),
        panels: init_panels,
        active_panel: 0,
        next_panel_seq,
    };
    let has_controls = !config.controls.is_empty();

    let mut app = ScopeTuiApp {
        title: config.title,
        hub: Arc::clone(&hub),
        rtlink,
        pages: vec![init_page],
        active_page: 0,
        next_page_seq: 2,
        page_scroll: 0,
        follow_active_page: true,
        auto_populated: has_explicit_panels,
        window_s: config.window_s.max(0.05),
        follow: true,
        paused: false,
        pan_end_s: None,
        frozen_rows: None,
        sidebar_open: true,
        side_tab: if has_controls { SideTab::Control } else { SideTab::Stats },
        controls: config.controls,
        control_table: TableState::default(),
        stats_table: TableState::default(),
        editing_control: false,
        edit_buf: String::new(),
        last_ingested: static_ingested,
        last_data_at: if config.demo { Some(Instant::now()) } else { None },
        measured_hz: if config.demo { 200.0 } else { 0.0 },
        status_msg: "就绪".into(),
        status_err: false,
        should_quit: false,
        hits: ScopeUiHits::default(),
        drag_pan: None,
        drag_slider: None,
        last_click: None,
    };
    if !app.controls.is_empty() {
        app.control_table.select(Some(0));
    }

    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut rate_check_at = Instant::now();
    let mut rate_base_idx = static_ingested;

    loop {
        if app.should_quit {
            break;
        }
        if let Ok(guard) = app.hub.lock() {
            if guard.total_ingested > app.last_ingested {
                app.last_ingested = guard.total_ingested;
                app.last_data_at = Some(Instant::now());
            }
            let dt = rate_check_at.elapsed().as_secs_f64();
            if dt >= 0.4 {
                let delta = guard.total_ingested.saturating_sub(rate_base_idx);
                app.measured_hz = delta as f64 / dt;
                rate_base_idx = guard.total_ingested;
                rate_check_at = Instant::now();
            }
        }

        terminal
            .draw(|f| draw_scope_ui(f, &mut app))
            .map_err(|e| format!("绘制终端波形失败: {e}"))?;

        if !event::poll(Duration::from_millis(33)).map_err(|e| e.to_string())? {
            continue;
        }
        match event::read().map_err(|e| e.to_string())? {
            Event::Mouse(mouse) => {
                handle_scope_mouse(&mut app, mouse);
                continue;
            }
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    break;
                }

                if app.editing_control {
                    match key.code {
                        KeyCode::Esc => {
                            app.editing_control = false;
                            app.edit_buf.clear();
                        }
                        KeyCode::Enter => {
                            let raw = app.edit_buf.trim().to_owned();
                            app.editing_control = false;
                            app.edit_buf.clear();
                            if let Some(idx) = app.control_table.selected() {
                                let parsed = if raw.eq_ignore_ascii_case("true") {
                                    json!(true)
                                } else if raw.eq_ignore_ascii_case("false") {
                                    json!(false)
                                } else if let Ok(i) = raw.parse::<i64>() {
                                    json!(i)
                                } else if let Ok(v) = raw.parse::<f64>() {
                                    json!(v)
                                } else {
                                    json!(raw)
                                };
                                app.apply_control_value(idx, parsed);
                            }
                        }
                        KeyCode::Backspace => {
                            app.edit_buf.pop();
                        }
                        KeyCode::Char(c) => {
                            app.edit_buf.push(c);
                        }
                        _ => {}
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('q') => break,
                    KeyCode::Char(' ') => {
                        if app.sidebar_open
                            && app.side_tab == SideTab::Control
                            && app
                                .control_table
                                .selected()
                                .and_then(|i| app.controls.get(i))
                                .is_some_and(|c| c["widget"].as_str() == Some("switch"))
                        {
                            app.step_selected_control(1.0);
                        } else {
                            app.toggle_pause();
                        }
                    }
                    KeyCode::Char('+') | KeyCode::Char('=') => {
                        app.window_s = (app.window_s * 0.8).clamp(0.02, 3600.0);
                        if !app.follow
                            && let Some(end_t) = app.pan_end_s
                        {
                            app.pan_end_s = Some(end_t.max(app.window_s));
                        }
                        app.set_status(format!("时间窗缩放至 {:.3} s", app.window_s), false);
                    }
                    KeyCode::Char('-') => {
                        app.window_s = (app.window_s * 1.25).clamp(0.02, 3600.0);
                        if !app.follow
                            && let Some(end_t) = app.pan_end_s
                        {
                            app.pan_end_s = Some(end_t.max(app.window_s));
                        }
                        app.set_status(format!("时间窗缩放至 {:.3} s", app.window_s), false);
                    }
                    KeyCode::Char('f') | KeyCode::Home => {
                        app.restore_follow();
                    }
                    KeyCode::Char('c') => {
                        app.clear_buffer();
                    }
                    KeyCode::Char('s') => {
                        app.sidebar_open = !app.sidebar_open;
                    }
                    KeyCode::Tab => {
                        app.sidebar_open = true;
                        app.side_tab = match app.side_tab {
                            SideTab::Stats => SideTab::Control,
                            SideTab::Control => SideTab::Stats,
                        };
                    }
                    KeyCode::Char('p') => {
                        app.sync_profile_params();
                    }
                    KeyCode::Char('[') => {
                        let page = app.current_page_mut();
                        if !page.panels.is_empty() {
                            page.active_panel =
                                (page.active_panel + page.panels.len() - 1) % page.panels.len();
                        }
                    }
                    KeyCode::Char(']') => {
                        let page = app.current_page_mut();
                        if !page.panels.is_empty() {
                            page.active_panel = (page.active_panel + 1) % page.panels.len();
                        }
                    }
                    KeyCode::Char('n') => {
                        app.add_new_panel();
                    }
                    KeyCode::Char('x') => {
                        app.remove_active_panel();
                    }
                    KeyCode::Char('t') => {
                        app.add_new_page();
                    }
                    KeyCode::Char('w') => {
                        let cur = app.active_page;
                        app.remove_page_at(cur);
                    }
                    KeyCode::Char(',') | KeyCode::Char('{') => {
                        if !app.pages.is_empty() {
                            app.active_page =
                                (app.active_page + app.pages.len() - 1) % app.pages.len();
                            app.follow_active_page = true;
                        }
                    }
                    KeyCode::Char('.') | KeyCode::Char('}') => {
                        if !app.pages.is_empty() {
                            app.active_page = (app.active_page + 1) % app.pages.len();
                            app.follow_active_page = true;
                        }
                    }
                    KeyCode::Char(d @ '1'..='9') => {
                        let idx = (d as usize) - ('1' as usize);
                        app.toggle_channel_at(idx, false);
                    }
                    KeyCode::Up | KeyCode::Char('k')
                        if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
                    {
                        let i = app.control_table.selected().unwrap_or(0).saturating_sub(1);
                        app.control_table.select(Some(i));
                    }
                    KeyCode::Down | KeyCode::Char('j')
                        if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
                    {
                        let i = (app.control_table.selected().unwrap_or(0) + 1)
                            .min(app.controls.len() - 1);
                        app.control_table.select(Some(i));
                    }
                    KeyCode::Left => {
                        if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() {
                            app.step_selected_control(-1.0);
                        } else {
                            let win = app.window_s.clamp(0.02, 3600.0);
                            let last_t = app.latest_hub_time();
                            let cur_end = app.pan_end_s.unwrap_or(last_t).max(win);
                            app.follow = false;
                            app.pan_end_s = Some((cur_end - win * 0.2).max(win));
                        }
                    }
                    KeyCode::Right => {
                        if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() {
                            app.step_selected_control(1.0);
                        } else {
                            let win = app.window_s.clamp(0.02, 3600.0);
                            let last_t = app.latest_hub_time();
                            let cur_end = app.pan_end_s.unwrap_or(last_t).max(win);
                            let next_end = cur_end + win * 0.2;
                            if next_end >= last_t.max(win) {
                                app.follow = true;
                                app.pan_end_s = None;
                            } else {
                                app.follow = false;
                                app.pan_end_s = Some(next_end);
                            }
                        }
                    }
                    KeyCode::Enter
                        if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
                    {
                        app.begin_edit_selected_control();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    running.store(false, Ordering::Relaxed);
    let total_rows = hub.lock().map(|g| g.buffer.len()).unwrap_or(0);
    Ok(json!({
        "status": "tui_closed",
        "bufferedRows": total_rows
    }))
}

fn find_opt(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(val) = rest.strip_prefix('=')
        {
            return Some(val.to_owned());
        }
        index += 1;
    }
    None
}

fn collect_opts(args: &[String], name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            if let Some(v) = args.get(i + 1) {
                out.push(v.clone());
                i += 2;
                continue;
            }
        } else if let Some(rest) = args[i].strip_prefix(name)
            && let Some(v) = rest.strip_prefix('=')
        {
            out.push(v.to_owned());
        }
        i += 1;
    }
    out
}

pub fn run_cli(args: &[String]) -> Result<Value, String> {
    let input = find_opt(args, "--input").map(PathBuf::from);
    let tail = find_opt(args, "--tail").map(PathBuf::from);
    let udp = match find_opt(args, "--udp") {
        Some(raw) => Some(
            raw.trim()
                .parse::<u16>()
                .map_err(|_| format!("--udp \"{raw}\"不是有效端口号"))?,
        ),
        None => None,
    };
    let demo = args.iter().any(|a| a == "--demo");
    let explicit_stdin = args.iter().any(|a| a == "--stdin");
    let stdin = explicit_stdin
        || (input.is_none()
            && tail.is_none()
            && udp.is_none()
            && !demo
            && !io::stdin().is_terminal());
    if stdin && !io::stdout().is_terminal() {
        return Err(crate::tr(
            "rtscope tui requires an interactive terminal",
            "rtscope tui 需要交互式终端窗口",
        )
        .into());
    }
    let rate_hz = match find_opt(args, "--rate-hz") {
        Some(raw) => Some(
            raw.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0)
                .ok_or_else(|| format!("--rate-hz \"{raw}\"无效"))?,
        ),
        None => None,
    };
    let window_s = match find_opt(args, "--window-s") {
        Some(raw) => raw
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(|| format!("--window-s \"{raw}\"无效"))?,
        None => {
            if demo {
                3.0
            } else {
                10.0
            }
        }
    };
    let max_points = match find_opt(args, "--max-points") {
        Some(raw) => raw
            .trim()
            .parse::<usize>()
            .map_err(|_| format!("--max-points \"{raw}\"无效"))?,
        None => 20_000,
    };
    let title = find_opt(args, "--title").unwrap_or_else(|| "rtscope TUI".into());
    let panels: Vec<Vec<String>> = collect_opts(args, "--panel")
        .into_iter()
        .map(|spec| {
            spec.split(',')
                .map(|s| s.split(':').next().unwrap_or(s).trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|l| !l.is_empty())
        .collect();
    let mut controls = Vec::new();
    if let Some(ctrl_path) = find_opt(args, "--controls") {
        let text = std::fs::read_to_string(&ctrl_path)
            .map_err(|e| format!("无法读取 --controls 文件 {ctrl_path}: {e}"))?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| format!("--controls JSON 格式错误: {e}"))?;
        controls.extend(normalize_controls_json(&parsed)?);
    }
    for spec in collect_opts(args, "--widget") {
        controls.push(parse_widget_spec(&spec)?);
    }
    let rtlink_speed_khz = match find_opt(args, "--speed-khz") {
        Some(raw) => Some(
            raw.trim()
                .parse::<u32>()
                .map_err(|_| format!("--speed-khz \"{raw}\"无效"))?,
        ),
        None => None,
    };
    let rtlink_slave = match find_opt(args, "--slave") {
        Some(raw) => Some(
            raw.trim()
                .parse::<u16>()
                .map_err(|_| format!("--slave \"{raw}\"无效"))?,
        ),
        None => None,
    };
    run_tui(TuiConfig {
        input,
        tail,
        udp,
        stdin,
        demo,
        rate_hz,
        window_s,
        max_points,
        title,
        panels,
        controls,
        rtlink_device: find_opt(args, "--device"),
        rtlink_elf: find_opt(args, "--elf"),
        rtlink_profile: find_opt(args, "--profile"),
        rtlink_udp_tx: find_opt(args, "--udp-tx"),
        rtlink_probe: find_opt(args, "--probe").or_else(|| find_opt(args, "--serial")),
        rtlink_speed_khz,
        rtlink_transport: find_opt(args, "--transport"),
        rtlink_interface: find_opt(args, "--interface"),
        rtlink_slave,
        rtlink_confirm_core_halt: args.iter().any(|a| a == "--confirm-core-halt"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    #[test]
    fn time_window_and_ticks_never_negative() {
        let (t0, t1) = clamp_time_window(-2.8, 3.0);
        assert_eq!(t0, 0.0);
        assert!((t1 - 3.0).abs() < 1e-9);

        let (step, ticks) = compute_time_ticks(0.0, 3.0, 80);
        assert!(step > 0.0);
        assert!(!ticks.is_empty());
        for tk in &ticks {
            assert!(*tk >= 0.0);
            let lbl = format_time_label(*tk, step);
            assert!(!lbl.starts_with('-'));
        }
    }

    #[test]
    fn tui_renders_full_headers_time_axis_canonical_status_and_rgb_colors() {
        let hub = Arc::new(Mutex::new(HubState::new(1000, None, Vec::new())));
        let running = Arc::new(AtomicBool::new(true));
        spawn_demo_generator(Arc::clone(&hub), Arc::clone(&running));
        running.store(false, Ordering::Relaxed);

        let rtlink = Arc::new(RtlinkBridge::new(json!({}), false));
        let mut app = ScopeTuiApp {
            title: "rtscope TUI".into(),
            hub,
            rtlink,
            pages: Vec::new(),
            active_page: 0,
            next_page_seq: 2,
            page_scroll: 0,
            follow_active_page: true,
            auto_populated: false,
            window_s: 3.0,
            follow: true,
            paused: false,
            pan_end_s: None,
            frozen_rows: None,
            sidebar_open: true,
            side_tab: SideTab::Stats,
            controls: Vec::new(),
            control_table: TableState::default(),
            stats_table: TableState::default(),
            editing_control: false,
            edit_buf: String::new(),
            last_ingested: 1,
            last_data_at: Some(Instant::now()),
            measured_hz: 200.0,
            status_msg: "就绪".into(),
            status_err: false,
            should_quit: false,
            hits: ScopeUiHits::default(),
            drag_pan: None,
            drag_slider: None,
            last_click: None,
        };

        for width in [88u16, 120u16] {
            let backend = TestBackend::new(width, 26);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| draw_scope_ui(f, &mut app)).unwrap();
            let buf = terminal.backend().buffer();
            let mut screen = String::new();
            for y in 0..buf.area.height {
                let mut x = 0u16;
                while x < buf.area.width {
                    let sym = buf[(x, y)].symbol();
                    screen.push_str(sym);
                    let adv = cell_width(sym).max(1) as u16;
                    x = x.saturating_add(adv);
                }
                screen.push('\n');
            }
            assert!(screen.contains("| 在线 |"), "missing canonical online status:\n{screen}");
            assert!(!screen.contains("待机"), "must never contain standby:\n{screen}");
            assert!(!screen.contains("保持跟随"), "must not contain keep-follow:\n{screen}");
            assert!(screen.contains("最大值"), "max header truncated at width {width}:\n{screen}");
            assert!(screen.contains("最小值"), "min header truncated at width {width}:\n{screen}");
            assert!(screen.contains("平均值"), "mean header truncated at width {width}:\n{screen}");
            assert!(screen.contains("有效值"), "rms header truncated at width {width}:\n{screen}");
            assert!(screen.contains("t(s)"), "missing time axis unit:\n{screen}");
            assert!(
                screen.contains("0.00s") || screen.contains("0.0s"),
                "missing 0s tick:\n{screen}"
            );
            assert!(screen.contains("示波器 1"), "missing page tab:\n{screen}");
            assert!(screen.contains("[+示波器]"), "missing add page button:\n{screen}");
            assert!(screen.contains("[+子示波器]"), "missing add panel button:\n{screen}");
            assert!(!screen.contains("[-子示波器]"), "redundant delete panel button must not exist:\n{screen}");
            assert!(screen.contains("[×]"), "missing per-panel close button:\n{screen}");
        }

        app.add_new_panel();
        assert_eq!(app.current_page().panels.len(), 2);
        app.remove_active_panel();
        assert_eq!(app.current_page().panels.len(), 1);
        app.remove_active_panel();
        assert_eq!(app.current_page().panels.len(), 0);
        app.add_new_page();
        assert_eq!(app.pages.len(), 2);
        assert_eq!(app.active_page, 1);
        app.remove_page_at(1);
        assert_eq!(app.pages.len(), 1);

        for _ in 0..24 {
            app.add_new_page();
        }
        assert_eq!(app.pages.len(), 25);
        for width in [88u16, 140u16] {
            let backend = TestBackend::new(width, 26);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| draw_scope_ui(f, &mut app)).unwrap();
            let buf = terminal.backend().buffer();
            let mut row0 = String::new();
            let mut x0 = 0u16;
            while x0 < buf.area.width {
                let sym = buf[(x0, 0)].symbol();
                row0.push_str(sym);
                x0 = x0.saturating_add(cell_width(sym).max(1) as u16);
            }
            let mut row1 = String::new();
            let mut x = 0u16;
            while x < buf.area.width {
                let sym = buf[(x, 1)].symbol();
                row1.push_str(sym);
                x = x.saturating_add(cell_width(sym).max(1) as u16);
            }
            assert!(row0.contains("[+示波器]"), "add page missing in top bar at width {width}: {row0}");
            assert!(row0.contains("[+子示波器]"), "add panel missing in top bar at width {width}: {row0}");
            assert!(!row1.contains("[+示波器]"), "add page should not be in page tabs row: {row1}");
            assert!(row1.contains("示波器 25"), "active page 25 not visible at width {width}: {row1}");
            assert!(row1.contains("‹"), "left overflow arrow missing at width {width}: {row1}");
        }

        assert_eq!(SERIES_COLORS[0], Color::LightRed);
        assert_eq!(SERIES_COLORS[1], Color::LightGreen);
        assert_eq!(SERIES_COLORS[2], Color::LightYellow);
    }
}
