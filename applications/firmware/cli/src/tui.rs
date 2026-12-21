use crate::cli::{self, find_option};
use crate::terminal::{tr, tr_format};
use crate::terminal_ui::{ACCENT, DIM, Help, PANEL, TEXT, TerminalGuard, footer};
use actuator_firmware::paths;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListState, Paragraph, Tabs, Wrap},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

enum Update {
    Message(String),
    Finish(Result<Value, String>),
}

struct Task {
    action: &'static str,
    start: Instant,
    receiver: Receiver<Update>,
}

struct App {
    root: PathBuf,
    paths: Vec<PathBuf>,
    output: Option<PathBuf>,
    selected: usize,
    page: usize,
    offset: u16,
    inspection: Value,
    messages: Vec<String>,
    job: Option<Task>,
    status: String,
    error: bool,
    help: Help,
}

fn project_list(root: &Path, explicit: Option<String>) -> Result<Vec<PathBuf>, String> {
    if let Some(path) = explicit {
        let p = paths::resolve_project_file(Path::new(&path));
        if !p.is_file() {
            return Err(tr_format!(
                "Project file not found: {}",
                "工程文件不存在, {}",
                p.display()
            ));
        }
        return Ok(vec![p]);
    }
    let mut list: Vec<_> = std::fs::read_dir(root.join("projects"))
        .map_err(|e| {
            tr_format!(
                "Cannot read project directory: {e}",
                "读取工程目录失败, {e}"
            )
        })?
        .flatten()
        .map(|item| paths::resolve_project_file(&item.path()))
        .filter(|p| p.is_file() && p.to_string_lossy().ends_with(".rtcode.json"))
        .collect();
    list.sort();
    if list.is_empty() {
        return Err(tr(
            "No projects found. Specify a project with --project.",
            "没有找到工程, 请使用 --project 指定工程文件",
        )
        .into());
    }
    Ok(list)
}

fn basename(path: &Path) -> &str {
    path.file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("project")
        .trim_end_matches(".rtcode.json")
}

impl App {
    fn new(args: &[String]) -> Result<Self, String> {
        let root = cli::resolve_root(args)?;
        let paths = project_list(&root, find_option(args, "--project"))?;
        Ok(Self {
            root,
            paths,
            output: find_option(args, "--output").map(PathBuf::from),
            selected: 0,
            page: 0,
            offset: 0,
            inspection: Value::Null,
            messages: vec![],
            job: None,
            status: String::new(),
            error: false,
            help: Help::default(),
        })
    }
    fn output_dir(&self) -> PathBuf {
        let file = &self.paths[self.selected];
        self.output
            .clone()
            .unwrap_or_else(|| paths::project_output(basename(file), Some(file)))
    }
    fn start(&mut self, action: &'static str) {
        if self.job.is_some() {
            return;
        }
        let mut args = vec![
            action.into(),
            "--root".into(),
            self.root.display().to_string(),
            "--project".into(),
            self.paths[self.selected].display().to_string(),
            "--quiet".into(),
        ];
        if action != "inspect" {
            args.extend(["--output".into(), self.output_dir().display().to_string()]);
            self.page = 2;
        } else {
            self.inspection = Value::Null;
        }
        self.messages.clear();
        self.offset = 0;
        self.error = false;
        self.status = match action {
            "build" => tr("Building firmware", "正在编译固件"),
            "generate" => tr("Generating sources", "正在生成源码"),
            _ => tr("Checking project", "正在检查工程"),
        }
        .into();
        let (sender, receiver) = mpsc::channel();
        self.job = Some(Task {
            action,
            receiver,
            start: Instant::now(),
        });
        std::thread::spawn(move || {
            let result = cli::run(
                &args,
                Some(&|line| {
                    let _ = sender.send(Update::Message(line.into()));
                }),
            );
            let _ = sender.send(Update::Finish(result));
        });
    }
    fn poll(&mut self) {
        while let Some(job) = &self.job {
            let update = match job.receiver.try_recv() {
                Ok(v) => v,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    Update::Finish(Err(tr("Task stopped unexpectedly", "任务提前结束").into()))
                }
            };
            match update {
                Update::Message(line) => {
                    self.messages.push(line);
                    if self.messages.len() > 500 {
                        self.messages.drain(..100);
                    }
                }
                Update::Finish(result) => {
                    let action = job.action;
                    let duration = job.start.elapsed().as_secs_f32();
                    self.job = None;
                    match result {
                        Ok(doc) if action == "inspect" => {
                            self.error = doc["supported"] != true || doc["firmwareReady"] != true;
                            self.status = if self.error {
                                tr("Review diagnostics", "请检查诊断信息")
                            } else {
                                tr("Project validation passed", "工程检查通过")
                            }
                            .into();
                            self.inspection = doc;
                        }
                        Ok(_) => {
                            self.status = tr_format!(
                                "{} complete  ·  {duration:.1} s",
                                "{}完成  ·  {duration:.1} s",
                                if action == "build" {
                                    tr("Firmware build", "固件编译")
                                } else {
                                    tr("Source generation", "源码生成")
                                }
                            );
                            self.messages.push(tr_format!(
                                "Output directory  {}",
                                "输出目录  {}",
                                self.output_dir().display()
                            ));
                        }
                        Err(e) => {
                            self.error = true;
                            let detail = crate::terminal::build_diagnostics::message(
                                &e,
                                crate::terminal::lang(),
                            );
                            self.status = detail
                                .lines()
                                .next()
                                .unwrap_or(tr("Operation failed", "操作失败"))
                                .to_owned();
                            self.page = 2;
                            self.offset = self.messages.len().min(u16::MAX as usize) as u16;
                            self.messages.extend(detail.lines().map(str::to_string));
                        }
                    }
                }
            }
        }
    }
    fn lines(&self) -> Vec<String> {
        let doc = &self.inspection;
        let cfg = &doc["parameters"]["config"];
        if self.page == 2 {
            return if self.messages.is_empty() {
                vec![tr("No log entries", "暂无任务日志").into()]
            } else {
                self.messages.clone()
            };
        }
        if doc.is_null() {
            return vec![self.status.clone()];
        }
        if self.page == 1 {
            let mut lines: Vec<_> = crate::terminal::build_diagnostics::issues(doc)
                .iter()
                .map(|issue| issue.describe(crate::terminal::lang()))
                .collect();
            if lines.is_empty() {
                lines.push(tr("No configuration problems found", "未发现配置问题").into());
            }
            return lines;
        }
        let ready = |key: &str| {
            if doc[key] == true {
                tr("Ready", "就绪")
            } else {
                tr("Review", "待检查")
            }
        };
        let val = |key: &str| {
            cfg[key]
                .as_f64()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into())
        };
        vec![
            tr_format!(
                "Project        {}",
                "工程      {}",
                basename(&self.paths[self.selected])
            ),
            tr_format!(
                "Platform       {}",
                "平台      {}",
                doc["adapter"]["platformId"]
                    .as_str()
                    .or_else(|| doc["adapter"]["id"].as_str())
                    .unwrap_or("—")
            ),
            tr_format!(
                "Template       {}",
                "模板      {}",
                doc["template"].as_str().unwrap_or("—")
            ),
            String::new(),
            tr_format!(
                "Sources        {}      Firmware  {}",
                "源码      {}      固件      {}",
                ready("sourceReady"),
                ready("firmwareReady")
            ),
            tr_format!(
                "Sample period  {} µs",
                "采样周期  {} µs",
                val("sample_period_us")
            ),
            tr_format!(
                "Pole pairs     {}      Gear ratio  {}",
                "极对数    {}      减速比    {}",
                val("pole_pairs"),
                val("ratio")
            ),
            tr_format!(
                "DC bus         {} – {} V",
                "母线范围  {} – {} V",
                val("bus_min_v"),
                val("bus_max_v")
            ),
            String::new(),
            tr_format!(
                "Input          {}",
                "输入      {}",
                self.paths[self.selected].display()
            ),
            tr_format!(
                "Output         {}",
                "输出      {}",
                self.output_dir().display()
            ),
        ]
    }
    fn handle(&mut self, key: KeyCode) -> bool {
        if self.help.handle(key, false) {
            return false;
        }
        match key {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Tab | KeyCode::Right => {
                self.page = (self.page + 1) % 3;
                self.offset = 0;
            }
            KeyCode::BackTab | KeyCode::Left => {
                self.page = (self.page + 2) % 3;
                self.offset = 0;
            }
            KeyCode::Char(d @ '1'..='3') => {
                self.page = (d as u8 - b'1') as usize;
                self.offset = 0;
            }
            KeyCode::Up | KeyCode::Down | KeyCode::Char('j' | 'k') if self.job.is_none() => {
                let down = matches!(key, KeyCode::Down | KeyCode::Char('j'));
                let n = self.paths.len();
                self.selected = (self.selected + if down { 1 } else { n - 1 }) % n;
                self.page = 0;
                self.start("inspect");
            }
            KeyCode::PageDown => self.offset = self.offset.saturating_add(6),
            KeyCode::PageUp => self.offset = self.offset.saturating_sub(6),
            KeyCode::Enter | KeyCode::Char('r') | KeyCode::F(5) => self.start("inspect"),
            KeyCode::Char('g') => self.start("generate"),
            KeyCode::Char('b') => self.start("build"),
            _ => {}
        }
        false
    }
    fn draw(&mut self, f: &mut Frame) {
        let [top, body, status, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(f.area());
        let [left, right] = Layout::horizontal([
            Constraint::Length(if body.width > 70 { 25 } else { 0 }),
            Constraint::Min(0),
        ])
        .areas(body);
        f.render_widget(
            Tabs::new([
                tr("Overview", "概览"),
                tr("Diagnostics", "诊断"),
                tr("Task log", "任务日志"),
            ])
            .select(self.page)
            .style(Style::default().fg(DIM).bg(PANEL))
            .highlight_style(Style::default().bg(ACCENT).fg(Color::Black)),
            top,
        );
        if left.width > 0 {
            let mut selection = ListState::default().with_selected(Some(self.selected));
            f.render_stateful_widget(
                List::new(self.paths.iter().map(|p| basename(p)))
                    .block(panel(tr(" Projects ", " 工程 ")))
                    .highlight_symbol("› ")
                    .highlight_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
                left,
                &mut selection,
            );
        }
        let lines = self.lines();
        let height = right.height.saturating_sub(2).max(1);
        let count = lines.len().min(u16::MAX as usize) as u16;
        if self.page == 2 && self.job.is_some() {
            self.offset = count.saturating_sub(height);
        }
        self.offset = self.offset.min(count.saturating_sub(1));
        f.render_widget(
            Paragraph::new(lines.join("\n"))
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(TEXT))
                .block(panel(" rtcode "))
                .scroll((self.offset, 0)),
            right,
        );
        let note = if let Some(job) = &self.job {
            format!(" {}  ·  {} s", self.status, job.start.elapsed().as_secs())
        } else {
            format!(" {}", self.status)
        };
        f.render_widget(
            Paragraph::new(note).style(Style::default().fg(if self.error {
                Color::LightRed
            } else {
                ACCENT
            })),
            status,
        );
        footer(
            f,
            keys,
            tr(
                "↑↓ Project  ·  Enter Inspect  ·  g Generate  ·  b Build  ·  PgUp/PgDn Scroll",
                "↑↓ 工程  ·  Enter 检查  ·  g 生成  ·  b 编译  ·  PgUp/PgDn 滚动",
            ),
        );
        self.help.draw(
            f,
            "rtcode",
            &[
                (
                    "Enter / r / F5",
                    tr("Inspect the current project", "重新检查当前工程"),
                ),
                (
                    "1 / 2 / 3",
                    tr("Overview, diagnostics, task log", "概览, 诊断, 任务日志"),
                ),
                ("g", tr("Generate firmware sources", "生成源码到输出目录")),
                ("b", tr("Generate and build firmware", "生成并编译固件")),
                ("PgUp / PgDn", tr("Scroll details", "滚动详情")),
            ],
        );
    }
}

fn panel(title: &'static str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(DIM))
}

pub fn run(args: &[String]) -> Result<Value, String> {
    TerminalGuard::check()?;
    let mut app = App::new(args)?;
    let (_guard, mut terminal) = TerminalGuard::enter()?;
    app.start("inspect");
    loop {
        app.poll();
        terminal.draw(|f| app.draw(f)).map_err(|e| e.to_string())?;
        if !event::poll(Duration::from_millis(if app.job.is_some() {
            70
        } else {
            350
        }))
        .map_err(|e| e.to_string())?
        {
            continue;
        }
        let key = match event::read().map_err(|e| e.to_string())? {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                    KeyCode::Char('q')
                } else {
                    k.code
                }
            }
            Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => KeyCode::PageUp,
            Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => KeyCode::PageDown,
            _ => continue,
        };
        if app.handle(key) {
            if app
                .job
                .as_ref()
                .is_some_and(|task| task.action != "inspect")
            {
                app.status = tr(
                    "Writing build artifacts. Wait for completion before quitting.",
                    "正在写入构建产物, 完成后可退出",
                )
                .into();
            } else {
                break;
            }
        }
    }
    Ok(json!({"status":"tui_closed","project":app.paths[app.selected]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_overview_tabs_and_help_render_in_narrow_and_wide_terminals() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut app = App::new(&["--root".into(), root.display().to_string()]).unwrap();
        app.start("inspect");
        let limit = Instant::now() + Duration::from_secs(20);
        while app.job.is_some() && Instant::now() < limit {
            app.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!app.inspection.is_null(), "{:?}", app.messages);
        for width in [50, 110] {
            let mut term =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 22)).unwrap();
            for key in [
                KeyCode::Char('1'),
                KeyCode::Tab,
                KeyCode::Tab,
                KeyCode::F(1),
                KeyCode::Esc,
            ] {
                assert!(!app.handle(key));
                term.draw(|f| app.draw(f)).unwrap();
            }
            assert_eq!(app.page, 2);
            assert!(!app.help.open);
        }
    }
}
