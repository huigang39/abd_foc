pub use rtstudio_ui::ui;
mod characteristic_view;
mod runner;
mod spec;
mod view;
mod zhifang_view;

use crate::ui::state::StudioCtx;
use crate::ui::{shell::capture, state::collect_layout_panels};
use nsh_base::dock::{DockAreaApi, DockAreaLayout, PanelId};
use nsh_core::prelude::*;
use nsh_core::{
    PasteEvent,
    access::file_url_path,
    element::{FileDropEvent, SignalEquals, blocking, pick_paths, pick_save_path, signal_with},
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
};
use runner::{
    CaseRecord, CaseStatus, CharacteristicRecord, NoteAttachment, NoteAttachmentKind,
    PowerCycleStage,
};
use serde_json::{Value, json};
use spec::{
    BenchInterfaceKind, BenchPreset, BenchRigConfig, CharacteristicDefaults,
    CompanionDriveTransport, LoadRigMode, PowerSourceKind, SuiteDefaults, TestCaseSpec, TestMode,
    TestSuiteKind, TestSuiteSpec, TorqueSourceKind,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct DatabaseHooks {
    pub open_image_preview: fn(PathBuf, String),
    pub refresh: fn(&StudioCtx),
    pub allocate_test_report_stem: fn(&Path, u64) -> Result<(PathBuf, String), String>,
    pub save_test_report_with_stem:
        fn(&Path, &str, &Value, &str) -> Result<(PathBuf, PathBuf), String>,
}

static DATABASE_HOOKS: OnceLock<DatabaseHooks> = OnceLock::new();

pub fn install_database_hooks(hooks: DatabaseHooks) {
    let _ = DATABASE_HOOKS.set(hooks);
}

pub const TEST_WORKSPACE_ID: &str = "test";
pub const TEST_DETAIL_PANEL: &str = "test::detail";
pub const ZHIFANG_BENCH_DOCK_ID: &str = "op::bench";
pub const ENCODER_VARIANTS: &[(&str, &str)] = &[
    ("all", "全部校准"),
    ("motor", "电机轴校准"),
    ("output", "输出轴校准"),
];
pub const FRICTION_VARIANTS: &[(&str, &str)] = &[
    ("all", "全部辨识"),
    ("30", "30 °C"),
    ("50", "50 °C"),
    ("70", "70 °C"),
];

pub fn default_test_dock_layout() -> DockAreaLayout {
    DockAreaLayout::default()
}

pub fn normalize_char_case_id(id: &str) -> &str {
    match id {
        "char_no_load" => "char_peak_speed",
        "char_kt_linearity" => "char_kt",
        "char_tn_efficiency" => "char_tn",
        "char_peak_overload" => "char_overload",
        other => other,
    }
}

pub fn is_comm_case(id: &str) -> bool {
    matches!(id, "comm_pdo_link" | "comm_sdo_fast" | "comm_sdo_defense")
}

pub fn is_calibration_case(id: &str) -> bool {
    matches!(
        id,
        "cal_encoder"
            | "cal_electrical_zero"
            | "cal_friction_id"
            | "cal_harmonic_reducer_torque_ripple"
            | "cal_torque_zero"
    )
}

fn apply_comm_transport_outcome(
    rec: &mut CaseRecord,
    transport: &str,
    verdict: CaseStatus,
    seconds: f64,
    detail: String,
    metrics: Value,
) {
    if runner::COMM_TRANSPORTS.iter().any(|&(k, _)| k == transport) {
        rec.transport_results.insert(
            transport.to_owned(),
            runner::TransportResult {
                status: verdict,
                seconds: seconds,
                detail: detail.clone(),
                metrics: metrics.clone(),
            },
        );
    }
    let rollup = if rec.transport_results.is_empty() {
        verdict
    } else if rec
        .transport_results
        .values()
        .any(|t| t.status == CaseStatus::Fail)
    {
        CaseStatus::Fail
    } else if rec
        .transport_results
        .values()
        .any(|t| t.status == CaseStatus::Pass)
    {
        CaseStatus::Pass
    } else {
        verdict
    };
    let tr_label = runner::COMM_TRANSPORTS
        .iter()
        .find(|&&(k, _)| k == transport)
        .map(|&(_, lbl)| lbl.to_owned());
    rec.push_log(verdict, seconds, detail.clone(), tr_label);
    rec.status = rollup;
    rec.auto_verdict = Some(rollup);
    rec.overridden = false;
    rec.seconds = seconds;
    rec.detail = detail;
    rec.metrics = metrics;
}

#[derive(Clone, Copy)]
pub struct HardwareTestState {
    pub suite: Signal<Rc<TestSuiteSpec>>,
    pub suite_kind: Signal<TestSuiteKind>,
    pub thresholds: Signal<Rc<SuiteDefaults>>,
    pub criteria_overrides: Signal<Rc<BTreeMap<String, String>>>,
    pub release_records: Signal<Rc<BTreeMap<String, CaseRecord>>>,
    pub factory_records: Signal<Rc<BTreeMap<String, CaseRecord>>>,
    pub char_records: Signal<Rc<BTreeMap<String, CharacteristicRecord>>>,
    pub bench_rig: Signal<Rc<BenchRigConfig>>,
    pub char_config: Signal<Rc<CharacteristicDefaults>>,
    pub selected_char_id: Signal<String>,
    pub active_group: Signal<String>,
    pub collapsed_groups: Signal<Rc<BTreeSet<String>>>,
    pub filter: Signal<String>,
    pub expanded_id: Signal<Option<String>>,
    pub note_preview: Signal<bool>,
    pub running_id: Signal<Option<String>>,
    pub running_transport: Signal<Option<String>>,
    pub comm_transport: Signal<String>,
    pub encoder_variant: Signal<String>,
    pub friction_variant: Signal<String>,
    pub batch_running: Signal<bool>,
    pub power_cycle: Signal<Option<Rc<PowerCycleStage>>>,
    pub zhifang_bench: zhifang_view::ZhifangBenchState,
    cancel: Signal<Rc<RefCell<Option<Arc<AtomicBool>>>>>,
}

impl HardwareTestState {
    fn get(ctx: &StudioCtx) -> Self {
        ctx.app_owner
            .run(use_context::<Self>)
            .expect("hardware_test bound at startup")
    }

    pub fn records_for(&self, kind: TestSuiteKind) -> Signal<Rc<BTreeMap<String, CaseRecord>>> {
        match kind {
            TestSuiteKind::Factory => self.factory_records,
            _ => self.release_records,
        }
    }

    pub fn current_records(&self) -> Rc<BTreeMap<String, CaseRecord>> {
        self.records_for(self.suite_kind.get()).get()
    }

    pub fn current_records_untracked(&self) -> Rc<BTreeMap<String, CaseRecord>> {
        self.records_for(self.suite_kind.get_untracked())
            .get_untracked()
    }

    pub fn effective_thresholds_untracked(&self, kind: TestSuiteKind) -> SuiteDefaults {
        match kind {
            TestSuiteKind::Factory => self.suite.get_untracked().defaults.clone(),
            _ => (*self.thresholds.get_untracked()).clone(),
        }
    }

    pub fn set_suite_kind(&self, kind: TestSuiteKind) {
        if self.suite_kind.get_untracked() != kind {
            self.suite_kind.set(kind);
            self.active_group.set("all".into());
            self.filter.set("all".into());
            self.expanded_id.set(None);
        }
    }

    pub fn applicable_cases(
        suite: &TestSuiteSpec,
        suite_kind: TestSuiteKind,
        code: &Value,
    ) -> Vec<TestCaseSpec> {
        suite
            .cases
            .iter()
            .filter(|case| case.is_visible_in(suite_kind, code))
            .cloned()
            .collect()
    }

    pub fn visible_cases(
        suite: &TestSuiteSpec,
        suite_kind: TestSuiteKind,
        code: &Value,
        recs: &BTreeMap<String, CaseRecord>,
        active_group: &str,
        filter: &str,
    ) -> Vec<TestCaseSpec> {
        suite
            .cases
            .iter()
            .filter(|case| case.is_visible_in(suite_kind, code))
            .filter(|case| active_group == "all" || case.group == active_group)
            .filter(|case| {
                let status = recs
                    .get(&case.id)
                    .map(|r| r.status)
                    .unwrap_or(CaseStatus::Pending);
                match filter {
                    "auto" => case.mode == TestMode::Auto,
                    "manual" => case.mode == TestMode::Manual,
                    "failed" => status == CaseStatus::Fail,
                    _ => true,
                }
            })
            .cloned()
            .collect()
    }

    pub fn jump_to_configure_page(&self, ctx: &StudioCtx, page_id: &str) {
        let mut pages = ctx.active_pages.get_untracked();
        pages.insert("configure".into(), page_id.to_owned());
        ctx.active_pages.set(pages);
        if ctx.workspace_allowed("configure") {
            ctx.active_workspace.set("configure".into());
            ctx.save_view_state();
        } else if ctx.headless {
            ctx.set_developer_mode(true);
            ctx.active_workspace.set("configure".into());
        } else {
            ctx.request_developer_mode(true);
        }
    }

    pub fn toggle_group(&self, group_id: &str) {
        let mut set = (*self.collapsed_groups.get_untracked()).clone();
        if !set.remove(group_id) {
            set.insert(group_id.to_owned());
        }
        self.collapsed_groups.set(Rc::new(set));
    }

    pub fn open_dock(&self, ctx: &StudioCtx, panel_id: &str) {
        if panel_id == TEST_DETAIL_PANEL {
            return;
        }
        ctx.focus_or_open_dock_panel(Some(TEST_WORKSPACE_ID), panel_id);
    }

    pub fn close_dock(&self, ctx: &StudioCtx, panel_id: &str) {
        if panel_id == TEST_DETAIL_PANEL {
            return;
        }
        if let Some(api) = ctx.dock_ref.api::<DockAreaApi>() {
            api.remove_panel(PanelId::new(panel_id.to_owned()));
        }
    }

    pub fn toggle_dock(&self, ctx: &StudioCtx, panel_id: &str) {
        if ctx.is_panel_floating(panel_id) {
            ctx.focus_or_open_dock_panel(Some(TEST_WORKSPACE_ID), panel_id);
            return;
        }
        let is_open = ctx
            .dock_layouts
            .get_untracked()
            .get(TEST_WORKSPACE_ID)
            .is_some_and(|l| crate::ui::state::layout_has_panel(l, panel_id));
        if is_open {
            self.close_dock(ctx, panel_id);
        } else {
            self.open_dock(ctx, panel_id);
        }
    }

    pub fn open_dock_ids(&self, ctx: &StudioCtx) -> Vec<String> {
        ctx.dock_layouts
            .get_untracked()
            .get(TEST_WORKSPACE_ID)
            .map(collect_layout_panels)
            .unwrap_or_default()
            .into_iter()
            .filter(|id| id != TEST_DETAIL_PANEL)
            .collect()
    }

    pub fn update_threshold(&self, f: impl FnOnce(&mut SuiteDefaults)) {
        if self.suite_kind.get_untracked() == TestSuiteKind::Factory {
            return;
        }
        let mut next = (*self.thresholds.get_untracked()).clone();
        f(&mut next);
        self.thresholds.set(Rc::new(next));
    }

    pub fn reset_thresholds(&self) {
        let defaults = self.suite.get_untracked().defaults.clone();
        self.thresholds.set(Rc::new(defaults));
    }

    pub fn update_bench_rig(&self, f: impl FnOnce(&mut BenchRigConfig)) {
        let mut next = (*self.bench_rig.get_untracked()).clone();
        f(&mut next);
        self.bench_rig.set(Rc::new(next));
    }

    pub fn update_char_config(&self, f: impl FnOnce(&mut CharacteristicDefaults)) {
        let mut next = (*self.char_config.get_untracked()).clone();
        f(&mut next);
        self.char_config.set(Rc::new(next));
    }

    pub fn reset_char_config(&self) {
        let defaults = self.suite.get_untracked().characteristic_defaults.clone();
        self.char_config.set(Rc::new(defaults));
    }

    pub fn set_criteria_override(&self, case_id: &str, text: String) {
        let mut map = (*self.criteria_overrides.get_untracked()).clone();
        let trimmed = text.trim().to_owned();
        if trimmed.is_empty() {
            map.remove(case_id);
        } else {
            map.insert(case_id.to_owned(), trimmed);
        }
        self.criteria_overrides.set(Rc::new(map));
    }

    pub fn select_case(&self, id: String) {
        self.expanded_id.set(Some(id));
    }

    pub fn step_case(&self, ctx: &StudioCtx, delta: isize) {
        let suite = self.suite.get_untracked();
        let kind = self.suite_kind.get_untracked();
        let code = ctx.code_state.get_untracked();
        let recs = self.current_records_untracked();
        let group = self.active_group.get_untracked();
        let filter = self.filter.get_untracked();
        let visible = Self::visible_cases(&suite, kind, &code, &recs, &group, &filter);
        if visible.is_empty() {
            return;
        }
        let cur = self.expanded_id.get_untracked();
        let idx = cur
            .as_deref()
            .and_then(|id| visible.iter().position(|c| c.id == id))
            .unwrap_or(0);
        let next = (idx as isize + delta).clamp(0, visible.len() as isize - 1) as usize;
        self.expanded_id.set(Some(visible[next].id.clone()));
    }

    fn fresh_cancel(&self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancel.with_untracked(|slot| {
            if let Some(prev) = slot.borrow_mut().replace(Arc::clone(&flag)) {
                prev.store(true, Ordering::Relaxed);
            }
        });
        flag
    }

    fn cancel_running(&self) {
        self.cancel.with_untracked(|slot| {
            if let Some(prev) = slot.borrow_mut().take() {
                prev.store(true, Ordering::Relaxed);
            }
        });
    }

    fn update_record_in(&self, kind: TestSuiteKind, id: &str, f: impl FnOnce(&mut CaseRecord)) {
        let sig = self.records_for(kind);
        let mut map = (*sig.get_untracked()).clone();
        let entry = map.entry(id.to_owned()).or_default();
        f(entry);
        sig.set(Rc::new(map));
    }

    fn update_record(&self, id: &str, f: impl FnOnce(&mut CaseRecord)) {
        self.update_record_in(self.suite_kind.get_untracked(), id, f);
    }

    fn update_char_record(&self, id: &str, f: impl FnOnce(&mut CharacteristicRecord)) {
        let mut map = (*self.char_records.get_untracked()).clone();
        let entry = map.entry(id.to_owned()).or_default();
        f(entry);
        self.char_records.set(Rc::new(map));
    }

    pub fn stop_active(&self, ctx: &StudioCtx) {
        self.cancel_running();
        self.batch_running.set(false);
        if let Some(id) = self.running_id.get_untracked() {
            if id.starts_with("char_") {
                self.update_char_record(&id, |r| {
                    if r.status == CaseStatus::Running {
                        r.status = CaseStatus::Pending;
                        r.detail = "已停止测试".into();
                        r.push_log(CaseStatus::WaitingJudge, 0.0, "已停止测试");
                    }
                });
            } else {
                for kind in [TestSuiteKind::Release, TestSuiteKind::Factory] {
                    self.update_record_in(kind, &id, |r| {
                        if r.status == CaseStatus::Running {
                            r.status = CaseStatus::Pending;
                            r.detail = "已停止执行".into();
                            r.push_log(CaseStatus::WaitingJudge, 0.0, "已停止执行", None);
                        }
                    });
                }
            }
            self.running_id.set(None);
        }
        self.running_transport.set(None);
        let fast = ctx.link_fast.get_untracked();
        if fast["connected"] == true {
            ctx.call_rtlink("waveform.toggle", json!({"running": false}), None);
            ctx.call_rtlink("trajectory.toggle", json!({"running": false}), None);
            ctx.call_rtlink("device.disable", json!({}), None);
            ctx.call_rtlink("bench.release", json!({}), None);
            if fast["sound"]["playing"] == true {
                ctx.call_rtlink("sound.stop", json!({}), None);
            }
        }
        let zf = self.zhifang_bench.status.get_untracked();
        if zf.connected && zf.feedback.as_ref().is_some_and(|f| f.load_running) {
            self.zhifang_bench.invoke_async(
                ctx,
                "bench.zhifang_stop_load",
                json!({}),
                "停止台架负载",
                true,
            );
        }
    }

    pub fn reset_all(&self, ctx: &StudioCtx) {
        self.stop_active(ctx);
        match self.suite_kind.get_untracked() {
            TestSuiteKind::Characteristic => {
                self.char_records.set(Rc::new(BTreeMap::new()));
                ctx.push_toast("info", "已重置特性测试结果", "");
            }
            kind => {
                self.records_for(kind).set(Rc::new(BTreeMap::new()));
                self.power_cycle.set(None);
                self.expanded_id.set(None);
                ctx.push_toast("info", format!("已重置{}全部状态", kind.label()), "");
            }
        }
    }

    pub fn reload_catalog(&self, ctx: &StudioCtx) {
        let loaded = spec::load_suite();
        let defaults = loaded.defaults.clone();
        let char_defs = loaded.characteristic_defaults.clone();
        self.suite.set(Rc::new(loaded));
        self.thresholds.set(Rc::new(defaults));
        self.char_config.set(Rc::new(char_defs));
        ctx.push_toast("info", "已重新加载测试清单", "");
    }

    pub fn set_note(&self, id: &str, note: String) {
        if id.starts_with("char_") {
            self.update_char_record(id, |r| r.note = note);
        } else {
            self.update_record(id, |r| r.note = note);
        }
    }

    pub fn add_note_attachments(&self, id: &str, items: Vec<NoteAttachment>) {
        if items.is_empty() {
            return;
        }
        self.update_record(id, |r| {
            for item in items {
                if !r
                    .attachments
                    .iter()
                    .any(|existing| existing.path == item.path)
                {
                    r.attachments.push(item);
                }
            }
        });
    }

    pub fn remove_note_attachment(&self, id: &str, index: usize) {
        self.update_record(id, |r| {
            if index < r.attachments.len() {
                r.attachments.remove(index);
            }
        });
    }

    pub fn open_note_attachment(&self, att: &NoteAttachment) {
        let path = PathBuf::from(&att.path);
        match att.kind {
            NoteAttachmentKind::Image => {
                if let Some(hooks) = DATABASE_HOOKS.get() {
                    (hooks.open_image_preview)(path, att.file_name.clone());
                } else {
                    capture::open_file(&path);
                }
            }
            NoteAttachmentKind::Video | NoteAttachmentKind::File => {
                capture::open_file(&path);
            }
        }
    }

    pub fn pick_note_attachments(&self, ctx: &StudioCtx, case_id: String) {
        let state = *self;
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let dialog = OpenDialog::files()
                .multiple(true)
                .title("添加备注附件 (图片 / 视频 / 文件)");
            match pick_paths(dialog).await {
                Ok(Some(paths)) if !paths.is_empty() => {
                    let added = blocking(move || build_attachments_from_paths(&paths))
                        .await
                        .unwrap_or_default();
                    let count = added.len();
                    if count > 0 {
                        state.add_note_attachments(&case_id, added);
                        c.push_toast("success", format!("已添加 {count} 个备注附件"), "");
                    }
                }
                Ok(_) => {}
                Err(err) => c.push_toast(
                    "warning",
                    "打开文件对话框失败",
                    rt_shared::diagnostics::with_detail("未能打开文件选择对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn drop_note_attachments(&self, ctx: &StudioCtx, case_id: String, event: &FileDropEvent) {
        let mut paths: Vec<PathBuf> = event
            .uris
            .iter()
            .filter_map(|uri| file_url_path(uri))
            .collect();
        let mem_files: Vec<(String, Vec<u8>)> = if paths.is_empty() {
            event
                .files
                .iter()
                .map(|f| (f.name.clone(), f.data.bytes().to_vec()))
                .collect()
        } else {
            Vec::new()
        };
        if paths.is_empty() && mem_files.is_empty() {
            return;
        }
        let state = *self;
        let c = ctx.clone();
        let cid = case_id.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || {
                let mut out = build_attachments_from_paths(&paths);
                paths.clear();
                for (name, bytes) in mem_files {
                    if let Ok(att) = stage_memory_attachment(&cid, &name, &bytes) {
                        out.push(att);
                    }
                }
                out
            })
            .await
            .unwrap_or_default();
            let count = res.len();
            if count > 0 {
                state.add_note_attachments(&case_id, res);
                c.push_toast("success", format!("已添加 {count} 个备注附件"), "");
            }
        });
    }

    pub fn paste_note_attachments(&self, ctx: &StudioCtx, case_id: String, event: &PasteEvent) {
        if event.uris.is_empty() && event.files.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = event
            .uris
            .iter()
            .filter_map(|uri| file_url_path(uri))
            .collect();
        let mem_files: Vec<(String, Vec<u8>)> = if paths.is_empty() {
            event
                .files
                .iter()
                .map(|f| (f.name.clone(), f.data.clone()))
                .collect()
        } else {
            Vec::new()
        };
        if paths.is_empty() && mem_files.is_empty() {
            return;
        }
        let state = *self;
        let c = ctx.clone();
        let cid = case_id.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || {
                let mut out = build_attachments_from_paths(&paths);
                for (name, bytes) in mem_files {
                    if let Ok(att) = stage_memory_attachment(&cid, &name, &bytes) {
                        out.push(att);
                    }
                }
                out
            })
            .await
            .unwrap_or_default();
            let count = res.len();
            if count > 0 {
                state.add_note_attachments(&case_id, res);
                c.push_toast("success", format!("已粘贴 {count} 个备注附件"), "");
            }
        });
    }

    pub fn clear_history(&self, id: &str) {
        self.update_record(id, |r| {
            r.history.clear();
            if r.status != CaseStatus::Running {
                r.detail.clear();
                r.metrics = Value::Null;
            }
        });
    }

    pub fn judge(&self, ctx: &StudioCtx, id: &str, verdict: CaseStatus) {
        if !matches!(
            verdict,
            CaseStatus::Pass | CaseStatus::Fail | CaseStatus::Skip
        ) {
            return;
        }
        if matches!(
            id,
            "sched_sound_synthesis"
                | "state_mode_hm"
                | "state_mode_asc"
                | "ctrl_factory_direction"
                | "mod_vf_open_loop"
                | "mod_if_open_loop"
        ) {
            let fast = ctx.link_fast.get_untracked();
            if fast["connected"] == true {
                if id == "sched_sound_synthesis" && fast["sound"]["playing"] == true {
                    ctx.call_rtlink("sound.stop", json!({}), None);
                }
                if fast["enabled"] == true {
                    ctx.call_rtlink("device.disable", json!({}), None);
                }
            }
        }
        self.update_record(id, |r| {
            r.overridden = r.auto_verdict.is_some_and(|auto| auto != verdict);
            r.status = verdict;
            let note_msg = match verdict {
                CaseStatus::Pass => "人工判定通过",
                CaseStatus::Fail => "人工判定失败",
                CaseStatus::Skip => "已标记跳过",
                _ => "",
            };
            if r.detail.is_empty() {
                r.detail = note_msg.into();
            }
            r.push_log(verdict, 0.0, note_msg, None);
        });
    }

    pub fn start_case(&self, ctx: &StudioCtx, id: &str) {
        if id.starts_with("char_") {
            self.start_characteristic(ctx, id);
            return;
        }
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            ctx.push_toast(
                "warning",
                "当前已有测试项正在运行, 请等待完成或先点击停止",
                "",
            );
            return;
        }
        let suite = self.suite.get_untracked();
        let kind = self.suite_kind.get_untracked();
        let code = ctx.code_state.get_untracked();
        let Some(case) = suite.cases.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.expanded_id.set(Some(case.id.clone()));

        if let Some(gap) = case.config_gap(&code) {
            let msg = format!("当前工程未启用: {}", gap.reason);
            self.update_record(&case.id, |r| {
                r.status = CaseStatus::Skip;
                r.detail = msg.clone();
                r.push_log(CaseStatus::Skip, 0.0, msg, None);
            });
            ctx.push_toast("warning", "当前工程未启用该配置项", &gap.reason);
            return;
        }

        if case.requires_connected && ctx.link_fast.get_untracked()["connected"] != true {
            let st = if case.mode == TestMode::Auto {
                CaseStatus::Fail
            } else {
                CaseStatus::WaitingJudge
            };
            let msg = "尚未连接设备, 请先在顶部连接设备后再开始";
            self.update_record(&case.id, |r| {
                r.status = st;
                r.detail = msg.into();
                r.push_log(st, 0.0, msg, None);
            });
            ctx.push_toast("warning", "请先连接设备后再开始测试", "");
            return;
        }

        let defaults = self.effective_thresholds_untracked(kind);
        if is_comm_case(&case.id) {
            let selected = self.comm_transport.get_untracked();
            let live = ctx.link_fast.get_untracked()["transport"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            if runner::COMM_TRANSPORTS.iter().any(|&(k, _)| k == selected) && selected != live {
                self.start_comm_transport(ctx, &case.id, &selected);
                return;
            }
        }
        match case.mode {
            TestMode::Auto => self.start_auto_case(ctx, kind, case, defaults),
            TestMode::Manual => self.start_manual_case(ctx, kind, case, defaults),
        }
    }

    pub fn start_comm_transport(&self, ctx: &StudioCtx, id: &str, transport: &str) {
        if !is_comm_case(id) || !runner::COMM_TRANSPORTS.iter().any(|&(k, _)| k == transport) {
            return;
        }
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            ctx.push_toast(
                "warning",
                "当前已有测试项正在运行, 请等待完成或先点击停止",
                "",
            );
            return;
        }
        let suite = self.suite.get_untracked();
        let kind = self.suite_kind.get_untracked();
        let Some(case) = suite.cases.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.expanded_id.set(Some(case.id.clone()));
        self.comm_transport.set(transport.to_owned());

        let defaults = self.effective_thresholds_untracked(kind);
        let cancel = self.fresh_cancel();
        let case_id = case.id.clone();
        let tr = transport.to_owned();
        let tr_label = runner::transport_label(transport).to_owned();
        self.running_id.set(Some(case_id.clone()));
        self.running_transport.set(Some(tr.clone()));
        let running_detail = match case.duration_s {
            Some(def_dur) => {
                let dur = defaults.duration_for(&case_id, def_dur);
                format!("正在切换至 {tr_label} 并执行检测 (持续 {dur:.1} s)...")
            }
            None => format!("正在切换至 {tr_label} 并执行检测..."),
        };
        self.update_record_in(kind, &case_id, |r| {
            r.status = CaseStatus::Running;
            r.detail = running_detail.clone();
            r.overridden = false;
            r.transport_results.insert(
                tr.clone(),
                runner::TransportResult {
                    status: CaseStatus::Running,
                    seconds: 0.0,
                    detail: running_detail,
                    metrics: Value::Null,
                },
            );
        });

        let state = *self;
        let orch = Arc::clone(&ctx.orch);
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let cid = case_id.clone();
            let tr_run = tr.clone();
            let (outcome, link_state) = blocking(move || {
                let outcome =
                    runner::run_comm_case_for_transport(&orch, &cid, &tr_run, &defaults, &cancel);
                let st = orch.call("rtlink", "device.query", json!({})).ok();
                (outcome, st)
            })
            .await
            .unwrap_or_else(|_| {
                (
                    runner::AutoOutcome {
                        passed: false,
                        seconds: 0.0,
                        detail: "后台测试任务异常中断".into(),
                        metrics: json!({"transport": tr.clone()}),
                    },
                    None,
                )
            });
            if let Some(st) = link_state {
                c.apply_rtlink_payload(st, None);
            }
            let verdict = if outcome.passed {
                CaseStatus::Pass
            } else {
                CaseStatus::Fail
            };
            state.update_record_in(kind, &case_id, |r| {
                apply_comm_transport_outcome(
                    r,
                    &tr,
                    verdict,
                    outcome.seconds,
                    outcome.detail.clone(),
                    outcome.metrics,
                );
            });
            if state.running_id.get_untracked().as_deref() == Some(case_id.as_str()) {
                state.running_id.set(None);
                state.running_transport.set(None);
            }
            c.push_toast(
                if outcome.passed { "success" } else { "danger" },
                format!("{} ({tr_label}) · {}", case.title, verdict.label()),
                &outcome.detail,
            );
        });
    }

    fn start_auto_case(
        &self,
        ctx: &StudioCtx,
        kind: TestSuiteKind,
        case: TestCaseSpec,
        defaults: SuiteDefaults,
    ) {
        let cancel = self.fresh_cancel();
        let case_id = case.id.clone();
        let code_val = (*ctx.code_state.get_untracked()).clone();
        let active_transport = ctx.link_fast.get_untracked()["transport"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        self.running_id.set(Some(case_id.clone()));
        if is_comm_case(&case_id)
            && runner::COMM_TRANSPORTS
                .iter()
                .any(|&(k, _)| k == active_transport)
        {
            self.running_transport.set(Some(active_transport.clone()));
            self.comm_transport.set(active_transport.clone());
        }
        let running_detail = match case.duration_s {
            Some(def_dur) => {
                let dur = defaults.duration_for(&case_id, def_dur);
                format!("正在自动执行检测 (持续 {dur:.1} s)...")
            }
            None => "正在自动执行检测...".into(),
        };
        self.update_record_in(kind, &case_id, |r| {
            r.status = CaseStatus::Running;
            r.detail = running_detail;
            r.overridden = false;
            r.auto_verdict = None;
        });

        let state = *self;
        let orch = Arc::clone(&ctx.orch);
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let cid = case_id.clone();
            let outcome = blocking(move || {
                runner::run_auto_case(&orch, &cid, kind, &code_val, &defaults, &cancel)
            })
            .await
            .unwrap_or_else(|_| runner::AutoOutcome {
                passed: false,
                seconds: 0.0,
                detail: "后台测试任务异常中断".into(),
                metrics: Value::Null,
            });
            let verdict = if outcome.passed {
                CaseStatus::Pass
            } else {
                CaseStatus::Fail
            };
            state.update_record_in(kind, &case_id, |r| {
                if is_comm_case(&case_id) {
                    let tr = outcome.metrics["transport"]
                        .as_str()
                        .unwrap_or(&active_transport)
                        .to_owned();
                    apply_comm_transport_outcome(
                        r,
                        &tr,
                        verdict,
                        outcome.seconds,
                        outcome.detail.clone(),
                        outcome.metrics,
                    );
                } else {
                    r.status = verdict;
                    r.auto_verdict = Some(verdict);
                    r.overridden = false;
                    r.seconds = outcome.seconds;
                    r.detail = outcome.detail.clone();
                    r.metrics = outcome.metrics;
                    r.push_log(verdict, outcome.seconds, outcome.detail.clone(), None);
                }
            });
            if state.running_id.get_untracked().as_deref() == Some(case_id.as_str()) {
                state.running_id.set(None);
                state.running_transport.set(None);
            }
            c.push_toast(
                if outcome.passed { "success" } else { "danger" },
                format!("{} · {}", case.title, verdict.label()),
                &outcome.detail,
            );
        });
    }

    fn start_manual_case(
        &self,
        ctx: &StudioCtx,
        kind: TestSuiteKind,
        case: TestCaseSpec,
        defaults: SuiteDefaults,
    ) {
        let case_id = case.id.clone();
        let assist = case.assist.clone().unwrap_or_else(|| case.id.clone());
        self.update_record_in(kind, &case_id, |r| {
            r.status = CaseStatus::WaitingJudge;
            r.overridden = false;
            r.detail = "已进入人工核验, 请按步骤操作后点击\"通过\"或\"失败\"".into();
        });

        let record_hint = |msg: &str| {
            self.update_record_in(kind, &case_id, |r| {
                r.detail = msg.to_owned();
                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
            });
        };

        match assist.as_str() {
            "cal_encoder" => {
                let variant = self.encoder_variant.get_untracked();
                self.start_calibration_workflow(ctx, "cal_encoder", Some(&variant));
            }
            "cal_electrical_zero" => {
                self.start_calibration_workflow(ctx, "cal_electrical_zero", None);
            }
            "cal_friction_id" => {
                let variant = self.friction_variant.get_untracked();
                self.start_calibration_workflow(ctx, "cal_friction_id", Some(&variant));
            }
            "cal_harmonic_reducer_torque_ripple" => {
                self.start_calibration_workflow(ctx, "cal_harmonic_reducer_torque_ripple", None);
            }
            "cal_torque_zero" => {
                self.start_calibration_workflow(ctx, "cal_torque_zero", None);
            }
            "cal_cogging" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 133}}),
                    None,
                );
                record_hint("已下发齿槽独立辨识指令 (133), 完成后点击\"确认写入\"并核对完成标志");
            }
            "cal_output_zero" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 16}}),
                    None,
                );
                record_hint("已在失能态下发输出轴标零指令 (16), 请确认输出轴位置归零后判定");
            }
            "direction_jog" => {
                record_hint("请使用下方\"正转试转 / 反转试转\"目视转向极性并听辨机械平顺度");
            }
            "sysid" => {
                self.open_dock(ctx, "op::sysid");
                self.open_dock(ctx, "op::scope");
                record_hint("已弹出系统辨识与示波器面板, 请执行扫频并核对幅相频响裕度");
            }
            "state_mode_hm" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": 6}}), None);
                record_hint("已切入 HM (6) 回零模式, 确认行程安全后点击\"使能回零\"");
            }
            "state_mode_asc" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -124, "rxpdo.target": 100.0}}),
                    None,
                );
                record_hint(
                    "已切入 ASC (-124) 主动短路模式, 请使能手转确认电磁制动阻尼后点击\"失能\"",
                );
            }
            "power_cycle" => {
                let cancel = self.fresh_cancel();
                let orch = Arc::clone(&ctx.orch);
                let state = *self;
                self.running_id.set(Some(case_id.clone()));
                self.update_record_in(kind, &case_id, |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在写入冷启动验证标记并保存到 Flash, 随后断开连接...".into();
                });
                ctx.spawn_task(async move {
                    let res =
                        blocking(move || runner::stage_power_cycle_sdo(&orch, &defaults, &cancel))
                            .await
                            .unwrap_or_else(|_| Err("任务中断".into()));
                    state.running_id.set(None);
                    match res {
                        Ok((stage, msg)) => {
                            state.power_cycle.set(Some(Rc::new(stage)));
                            state.update_record_in(kind, &case_id, |r| {
                                r.status = CaseStatus::WaitingJudge;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
                            });
                        }
                        Err(err) => {
                            let msg = format!("前置写入失败: {err}");
                            state.update_record_in(kind, &case_id, |r| {
                                r.status = CaseStatus::Fail;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::Fail, 0.0, msg, None);
                            });
                        }
                    }
                });
            }
            "sound" => {
                ctx.call_rtlink("sound.demo", json!({}), None);
                record_hint("已加载示例曲目, 请点击下方\"播放 / 暂停\"试听并发实时性");
            }
            "gravity" => {
                self.open_dock(ctx, "op::gravity");
                let orch = Arc::clone(&ctx.orch);
                let state = *self;
                ctx.spawn_task(async move {
                    let res = blocking(move || {
                        let cap = orch.call("rtlink", "gravity.capture_ref", json!({}))?;
                        let chk = orch.call("rtlink", "gravity.check_id", json!({}))?;
                        let ref_rad = cap["gravity"]["referenceRad"].as_f64();
                        let ready = chk["ready"] == true;
                        let reason = chk["reason"].as_str().unwrap_or("");
                        Ok::<String, String>(format!(
                            "已采集基准位置 {} | 辨识前置检查: {}{}",
                            ref_rad
                                .map(|v| format!("{:.1}° ({v:.3} rad)", v.to_degrees()))
                                .unwrap_or_else(|| "-".into()),
                            if ready { "就绪" } else { "待调整" },
                            if reason.is_empty() {
                                String::new()
                            } else {
                                format!(" ({reason})")
                            }
                        ))
                    })
                    .await
                    .unwrap_or_else(|_| Err("重力基准采集任务中断".into()));
                    state.update_record_in(kind, &case_id, |r| {
                        let (st, msg) = match res {
                            Ok(msg) => (CaseStatus::WaitingJudge, msg),
                            Err(err) => (CaseStatus::Fail, format!("前置检查失败: {err}")),
                        };
                        r.detail = msg.clone();
                        r.push_log(st, 0.0, msg, None);
                    });
                });
            }
            _ => {
                record_hint("已进入人工核验, 请按步骤操作后点击\"通过\"或\"失败\"");
            }
        }
    }

    pub fn run_all_auto(&self, ctx: &StudioCtx) {
        if self.suite_kind.get_untracked() == TestSuiteKind::Characteristic {
            self.run_all_characteristics(ctx);
            return;
        }
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            return;
        }
        if ctx.link_fast.get_untracked()["connected"] != true {
            ctx.push_toast("warning", "请先连接设备后再运行自动测试项", "");
            return;
        }
        let suite = self.suite.get_untracked();
        let kind = self.suite_kind.get_untracked();
        let code = (*ctx.code_state.get_untracked()).clone();
        let auto_cases: Vec<TestCaseSpec> = Self::applicable_cases(&suite, kind, &code)
            .into_iter()
            .filter(|c| c.mode == TestMode::Auto)
            .collect();
        if auto_cases.is_empty() {
            return;
        }

        let cancel = self.fresh_cancel();
        self.batch_running.set(true);
        let state = *self;
        let orch = Arc::clone(&ctx.orch);
        let defaults = self.effective_thresholds_untracked(kind);
        let c = ctx.clone();

        ctx.spawn_task(async move {
            let mut pass_n = 0usize;
            let mut fail_n = 0usize;
            let mut skip_n = 0usize;
            for case in auto_cases {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let cid = case.id.clone();
                if let Some(gap) = case.config_gap(&code) {
                    skip_n += 1;
                    let msg = format!("当前工程未启用: {}", gap.reason);
                    state.update_record_in(kind, &cid, |r| {
                        r.status = CaseStatus::Skip;
                        r.detail = msg.clone();
                        r.push_log(CaseStatus::Skip, 0.0, msg, None);
                    });
                    continue;
                }
                state.running_id.set(Some(cid.clone()));
                state.expanded_id.set(Some(cid.clone()));
                state.update_record_in(kind, &cid, |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在自动执行检测...".into();
                    r.overridden = false;
                    r.auto_verdict = None;
                });

                let o = Arc::clone(&orch);
                let d = defaults.clone();
                let fl = Arc::clone(&cancel);
                let run_id = cid.clone();
                let code_run = code.clone();
                let outcome =
                    blocking(move || runner::run_auto_case(&o, &run_id, kind, &code_run, &d, &fl))
                        .await
                        .unwrap_or_else(|_| runner::AutoOutcome {
                            passed: false,
                            seconds: 0.0,
                            detail: "后台测试任务异常中断".into(),
                            metrics: Value::Null,
                        });
                if cancel.load(Ordering::Relaxed) {
                    state.update_record_in(kind, &cid, |r| {
                        r.status = CaseStatus::Pending;
                        r.detail = "已被用户中止".into();
                        r.push_log(CaseStatus::WaitingJudge, 0.0, "已被用户中止", None);
                    });
                    break;
                }
                let verdict = if outcome.passed {
                    pass_n += 1;
                    CaseStatus::Pass
                } else {
                    fail_n += 1;
                    CaseStatus::Fail
                };
                state.update_record_in(kind, &cid, |r| {
                    if is_comm_case(&cid) {
                        let tr = outcome.metrics["transport"]
                            .as_str()
                            .unwrap_or("")
                            .to_owned();
                        apply_comm_transport_outcome(
                            r,
                            &tr,
                            verdict,
                            outcome.seconds,
                            outcome.detail,
                            outcome.metrics,
                        );
                    } else {
                        r.status = verdict;
                        r.auto_verdict = Some(verdict);
                        r.overridden = false;
                        r.seconds = outcome.seconds;
                        r.detail = outcome.detail.clone();
                        r.metrics = outcome.metrics;
                        r.push_log(verdict, outcome.seconds, outcome.detail, None);
                    }
                });
            }
            state.running_id.set(None);
            state.batch_running.set(false);
            if !cancel.load(Ordering::Relaxed) {
                let skip_txt = if skip_n > 0 {
                    format!(" / {skip_n} 未配置跳过")
                } else {
                    String::new()
                };
                c.push_toast(
                    if fail_n == 0 { "success" } else { "warning" },
                    format!(
                        "{}自动项完成: {pass_n} 通过 / {fail_n} 失败{skip_txt}",
                        kind.label()
                    ),
                    "可继续核验人工点检项或归档报告",
                );
            }
        });
    }

    pub fn start_characteristic(&self, ctx: &StudioCtx, id: &str) {
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            ctx.push_toast("warning", "当前已有测试正在运行, 请先停止或等待完成", "");
            return;
        }
        if ctx.link_fast.get_untracked()["connected"] != true {
            ctx.push_toast("warning", "请先连接被测设备后再开始测试", "");
            return;
        }
        let target_id = normalize_char_case_id(id);
        let suite = self.suite.get_untracked();
        let Some(case) = suite
            .characteristic_cases
            .iter()
            .find(|c| c.id == target_id)
            .cloned()
        else {
            return;
        };
        self.selected_char_id.set(case.id.clone());
        let cancel = self.fresh_cancel();
        let cid = case.id.clone();
        self.running_id.set(Some(cid.clone()));

        let code = (*ctx.code_state.get_untracked()).clone();
        let rig = (*self.bench_rig.get_untracked()).clone();
        let cfg = (*self.char_config.get_untracked()).clone();
        let orch = Arc::clone(&ctx.orch);
        let state = *self;
        let c = ctx.clone();

        self.update_char_record(&cid, |r| {
            r.status = CaseStatus::Running;
            r.detail = "正在准备测试...".into();
            r.points.clear();
            r.curves.clear();
            r.kpis.clear();
        });

        ctx.spawn_task(async move {
            let (tx, rx) = std::sync::mpsc::channel::<CharacteristicRecord>();
            let cid_prog = cid.clone();
            let case_run = case.clone();
            let state_poll = state;
            let worker = blocking(move || {
                runner::run_characteristic_case(
                    &orch,
                    &case_run,
                    &code,
                    &rig,
                    &cfg,
                    |snap| {
                        let _ = tx.send(snap.clone());
                    },
                    &cancel,
                )
            });

            let cid_live = cid_prog.clone();
            c.spawn_task(async move {
                loop {
                    let mut latest = None;
                    while let Ok(item) = rx.try_recv() {
                        latest = Some(item);
                    }
                    if let Some(snap) = latest {
                        state_poll.update_char_record(&cid_live, |r| {
                            let prev_hist = std::mem::take(&mut r.history);
                            let prev_note = std::mem::take(&mut r.note);
                            *r = snap;
                            r.history = prev_hist;
                            r.note = prev_note;
                        });
                    }
                    if state_poll.running_id.get_untracked().as_deref() != Some(cid_live.as_str()) {
                        break;
                    }
                    let _ =
                        blocking(|| std::thread::sleep(std::time::Duration::from_millis(60))).await;
                }
            });

            let final_rec = worker.await.unwrap_or_else(|_| CharacteristicRecord {
                status: CaseStatus::Fail,
                detail: "特性测试后台任务异常中断".into(),
                ..Default::default()
            });
            let passed = final_rec.status == CaseStatus::Pass;
            let summary = final_rec.detail.clone();
            state.update_char_record(&cid, |r| {
                let mut hist = std::mem::take(&mut r.history);
                let prev_note = std::mem::take(&mut r.note);
                for h in final_rec.history.iter().rev() {
                    hist.insert(0, h.clone());
                }
                hist.truncate(30);
                *r = final_rec;
                r.history = hist;
                r.note = prev_note;
            });
            if state.running_id.get_untracked().as_deref() == Some(cid.as_str()) {
                state.running_id.set(None);
            }
            c.push_toast(
                if passed { "success" } else { "danger" },
                format!("{} · {}", case.title, if passed { "完成" } else { "失败" }),
                &summary,
            );
        });
    }

    pub fn run_all_characteristics(&self, ctx: &StudioCtx) {
        self.run_characteristics_stage(ctx, None);
    }

    pub fn run_characteristics_stage(&self, ctx: &StudioCtx, stage: Option<&str>) {
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            return;
        }
        let stage_label = match stage {
            Some("no_load") => "空载测试",
            Some("bench") => "台架测试",
            Some("pendulum") => "单摆测试",
            _ => "特性测试",
        };
        if ctx.link_fast.get_untracked()["connected"] != true {
            ctx.push_toast("warning", format!("请先连接设备后再启动{stage_label}"), "");
            return;
        }
        let cases: Vec<_> = self
            .suite
            .get_untracked()
            .characteristic_cases
            .iter()
            .filter(|c| match stage {
                Some(s) if !s.is_empty() => c.stage == s,
                _ => true,
            })
            .cloned()
            .collect();
        if cases.is_empty() {
            return;
        }
        let cancel = self.fresh_cancel();
        self.batch_running.set(true);
        let code = (*ctx.code_state.get_untracked()).clone();
        let rig = (*self.bench_rig.get_untracked()).clone();
        let cfg = (*self.char_config.get_untracked()).clone();
        let orch = Arc::clone(&ctx.orch);
        let state = *self;
        let c = ctx.clone();
        let done_title = stage_label.to_owned();

        ctx.spawn_task(async move {
            let mut pass_n = 0usize;
            let mut fail_n = 0usize;
            for case in cases {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let cid = case.id.clone();
                state.selected_char_id.set(cid.clone());
                state.running_id.set(Some(cid.clone()));
                state.update_char_record(&cid, |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在执行测试...".into();
                    r.points.clear();
                    r.curves.clear();
                });

                let o = Arc::clone(&orch);
                let code_run = code.clone();
                let rig_run = rig.clone();
                let cfg_run = cfg.clone();
                let fl = Arc::clone(&cancel);
                let case_run = case.clone();
                let final_rec = blocking(move || {
                    runner::run_characteristic_case(
                        &o,
                        &case_run,
                        &code_run,
                        &rig_run,
                        &cfg_run,
                        |_| {},
                        &fl,
                    )
                })
                .await
                .unwrap_or_else(|_| CharacteristicRecord {
                    status: CaseStatus::Fail,
                    detail: "特性测试后台任务异常中断".into(),
                    ..Default::default()
                });
                if final_rec.status == CaseStatus::Pass {
                    pass_n += 1;
                } else {
                    fail_n += 1;
                }
                state.update_char_record(&cid, |r| {
                    let prev_note = std::mem::take(&mut r.note);
                    *r = final_rec;
                    r.note = prev_note;
                });
            }
            state.running_id.set(None);
            state.batch_running.set(false);
            if !cancel.load(Ordering::Relaxed) {
                c.push_toast(
                    if fail_n == 0 { "success" } else { "warning" },
                    format!("{done_title}完成: {pass_n} 完成 / {fail_n} 失败"),
                    "可在各子项查看测试曲线并回填工程或归档数据库",
                );
            }
        });
    }

    pub fn apply_characteristic_writeback(&self, ctx: &StudioCtx, case_id: &str) {
        let norm_id = normalize_char_case_id(case_id);
        let Some(rec) = self.char_records.get_untracked().get(norm_id).cloned() else {
            return;
        };
        let wb = &rec.writeback;
        match wb["kind"].as_str() {
            Some("torque_calibration") => {
                let Some(ptr) = wb["pointer"].as_str() else {
                    return;
                };
                let rows = wb["rows"].clone();
                ctx.call_rtcode(
                    "project.mutate",
                    json!({
                        "op": "set_pointer",
                        "pointer": ptr,
                        "value": rows,
                    }),
                    Some("已将实测电流-力矩曲线回填至工程标定表"),
                );
            }
            Some("peak_torque") => {
                if let Some(ptr) = wb["maxTorquePointer"].as_str()
                    && let Some(peak_t) = wb["peakTorqueNm"].as_f64().filter(|v| *v > 0.1)
                {
                    ctx.call_rtcode(
                        "project.mutate",
                        json!({
                            "op": "set_pointer",
                            "pointer": ptr,
                            "value": peak_t,
                        }),
                        Some("已回填实测峰值转矩"),
                    );
                }
            }
            Some("stall_and_peak") => {
                if let Some(ptr) = wb["stallPointer"].as_str()
                    && wb["stallRows"].is_array()
                {
                    ctx.call_rtcode(
                        "project.mutate",
                        json!({
                            "op": "set_pointer",
                            "pointer": ptr,
                            "value": wb["stallRows"],
                        }),
                        None,
                    );
                }
                if let Some(ptr) = wb["maxTorquePointer"].as_str()
                    && let Some(peak_t) = wb["peakTorqueNm"].as_f64().filter(|v| *v > 0.1)
                {
                    ctx.call_rtcode(
                        "project.mutate",
                        json!({
                            "op": "set_pointer",
                            "pointer": ptr,
                            "value": peak_t,
                        }),
                        Some("已回填实测峰值输出力矩与过载堵转表"),
                    );
                }
            }
            Some("rated_envelope") => {
                ctx.push_toast(
                    "success",
                    "已校验外特性包络指标",
                    format!(
                        "最大机械功率 {} W, 峰值效率 {}%",
                        wb["maxMechPowerW"], wb["peakEfficiencyPct"]
                    ),
                );
            }
            _ => return,
        }
        self.update_char_record(norm_id, |r| r.writeback_applied = true);
    }

    pub fn start_calibration_workflow(
        &self,
        ctx: &StudioCtx,
        case_id: &str,
        variant: Option<&str>,
    ) {
        let Some((wf_id, default_title, verb, requires_confirm)) = (match case_id {
            "cal_encoder" => Some(("encoder_joint", "编码器校准", "校准", false)),
            "cal_electrical_zero" => Some(("electrical_zero", "电角度零位校准", "校准", true)),
            "cal_friction_id" => Some(("friction_id", "摩擦与齿槽辨识", "辨识", true)),
            "cal_harmonic_reducer_torque_ripple" => Some((
                "harmonic_reducer_torque_ripple",
                "谐波减速机力矩倍频辨识",
                "辨识",
                true,
            )),
            "cal_torque_zero" => Some(("load_torque_zero", "力矩传感器零位校准", "校准", true)),
            _ => None,
        }) else {
            return;
        };

        let resolved_variant: Option<(String, String)> = match case_id {
            "cal_encoder" => {
                let raw = variant.unwrap_or("all");
                let &(vid, vlbl) = ENCODER_VARIANTS
                    .iter()
                    .find(|&&(k, _)| k == raw)
                    .unwrap_or(&ENCODER_VARIANTS[0]);
                self.encoder_variant.set(vid.to_owned());
                Some((vid.to_owned(), vlbl.to_owned()))
            }
            "cal_friction_id" => {
                let raw = variant.unwrap_or("");
                if raw.is_empty() {
                    None
                } else {
                    let &(vid, vlbl) = FRICTION_VARIANTS
                        .iter()
                        .find(|&&(k, _)| k == raw)
                        .unwrap_or(&FRICTION_VARIANTS[0]);
                    self.friction_variant.set(vid.to_owned());
                    Some((vid.to_owned(), vlbl.to_owned()))
                }
            }
            _ => variant
                .filter(|v| !v.is_empty())
                .map(|v| (v.to_owned(), v.to_owned())),
        };

        let label = resolved_variant
            .as_ref()
            .map(|(_, l)| l.as_str())
            .unwrap_or(default_title);

        if ctx.link_fast.get_untracked()["connected"] != true {
            let msg = format!("尚未连接设备, 请先在顶部连接设备后再开始{verb}");
            self.update_record(case_id, |r| {
                r.status = CaseStatus::WaitingJudge;
                r.detail = msg.clone();
                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
            });
            ctx.push_toast("warning", format!("请先连接设备后再开始{verb}"), "");
            return;
        }

        ctx.call_rtlink("device.disable", json!({}), None);
        let mut params = json!({"id": wf_id});
        if let Some((ref vid, _)) = resolved_variant {
            params["variant"] = json!(vid);
        }
        ctx.call_rtlink("workflow.start", params, None);

        let msg = if requires_confirm {
            format!("已触发\"{label}\", 请观察进度与结果, 待确认后点击\"确认写入\"或\"放弃\"")
        } else {
            format!("已触发\"{label}\", 请观察{verb}进度并在完成后判定")
        };
        self.update_record(case_id, |r| {
            r.status = CaseStatus::WaitingJudge;
            r.overridden = false;
            r.detail = msg.clone();
            r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
        });
    }

    pub fn confirm_calibration_workflow(&self, ctx: &StudioCtx, case_id: &str, wf_id: &str) {
        ctx.call_rtlink(
            "workflow.confirm",
            json!({"id": wf_id}),
            Some("校准结果已写入"),
        );
        let msg = "已提交确认写入校准结果";
        self.update_record(case_id, |r| {
            r.detail = msg.into();
            r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
        });
    }

    pub fn discard_calibration_workflow(&self, ctx: &StudioCtx, case_id: &str, wf_id: &str) {
        ctx.call_rtlink("workflow.discard", json!({"id": wf_id}), None);
        let msg = "已中止或放弃本次校准流程";
        self.update_record(case_id, |r| {
            r.detail = msg.into();
            r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
        });
    }

    pub fn assist_action(&self, ctx: &StudioCtx, kind: &str) {
        let vel = self
            .effective_thresholds_untracked(self.suite_kind.get_untracked())
            .low_velocity_rad_s
            .abs()
            .clamp(0.15, 2.0);
        match kind {
            "jog_forward" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
                    None,
                );
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("pdo.enable_neutral", json!({"expectedMode": 9}), None);
                }
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": vel}}),
                    None,
                );
            }
            "jog_reverse" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
                    None,
                );
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("pdo.enable_neutral", json!({"expectedMode": 9}), None);
                }
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": -vel}}),
                    None,
                );
            }
            "cal_cogging_start" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 133}}),
                    None,
                );
            }
            "cal_cogging_confirm" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 130}}),
                    Some("已确认写入齿槽辨识表"),
                );
            }
            "cal_cogging_discard" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 131}}),
                    None,
                );
            }
            "cal_output_zero_exec" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.cal_command": 16}}),
                    Some("已执行输出轴机械标零"),
                );
            }
            "mode_hm_enable" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": 6}}), None);
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "mode_asc_enable" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -124, "rxpdo.target": 100.0}}),
                    None,
                );
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "disable" => {
                ctx.call_rtlink("device.disable", json!({}), None);
            }
            "power_cycle_verify" => {
                let Some(stage) = self.power_cycle.get_untracked() else {
                    ctx.push_toast("warning", "请先点击\"开始\"执行第 1 步写入并断连", "");
                    return;
                };
                let cancel = self.fresh_cancel();
                let orch = Arc::clone(&ctx.orch);
                let state = *self;
                let suite_k = self.suite_kind.get_untracked();
                let st_clone = (*stage).clone();
                self.running_id.set(Some("build_power_cycle".into()));
                self.update_record_in(suite_k, "build_power_cycle", |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在重连并回读冷启动 Flash 参数...".into();
                });
                ctx.spawn_task(async move {
                    let res =
                        blocking(move || runner::verify_power_cycle_sdo(&orch, &st_clone, &cancel))
                            .await
                            .unwrap_or_else(|_| Err("任务中断".into()));
                    state.running_id.set(None);
                    match res {
                        Ok(msg) => {
                            state.power_cycle.set(None);
                            state.update_record_in(suite_k, "build_power_cycle", |r| {
                                r.status = CaseStatus::WaitingJudge;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
                            });
                        }
                        Err(err) => {
                            let msg = format!("核验异常: {err}");
                            state.update_record_in(suite_k, "build_power_cycle", |r| {
                                r.status = CaseStatus::WaitingJudge;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::Fail, 0.0, msg, None);
                            });
                        }
                    }
                });
            }
            "fault_enable" => {
                ctx.call_rtlink("device.enable", json!({}), None);
            }
            "fault_clear" => {
                ctx.call_rtlink("device.clear_fault", json!({}), None);
            }
            "midi_demo" => {
                ctx.call_rtlink("sound.demo", json!({}), None);
            }
            "midi_toggle" => {
                ctx.call_rtlink("sound.toggle_play", json!({}), None);
            }
            "midi_stop" => {
                ctx.call_rtlink("sound.stop", json!({}), None);
            }
            "gravity_capture" => {
                ctx.call_rtlink("gravity.capture_ref", json!({}), None);
            }
            "open_sysid" => self.open_dock(ctx, "op::sysid"),
            "open_scope" => self.open_dock(ctx, "op::scope"),
            "open_control" => self.open_dock(ctx, "op::control"),
            "open_pdo" => self.open_dock(ctx, "op::pdo"),
            "open_sdo" => self.open_dock(ctx, "op::sdo"),
            "open_gravity" => self.open_dock(ctx, "op::gravity"),
            "open_midi" => self.open_dock(ctx, "op::sound"),
            "open_logs" => self.open_dock(ctx, "op::logs"),
            "open_stats" => self.open_dock(ctx, "op::stats"),
            "open_connection" => {
                ctx.connection_prompt.set(None);
                ctx.show_remote_collab.set(false);
                ctx.show_connection_settings.set(true);
            }
            _ => {}
        }
    }

    fn report_context(&self, ctx: &StudioCtx) -> (String, String, String, String) {
        let code = ctx.code_state.get_untracked();
        let fast = ctx.link_fast.get_untracked();
        let project = code["projectName"].as_str().unwrap_or("ABD-FOC").to_owned();
        let mcu = code["project"]["board"]["mcu"]
            .as_str()
            .or_else(|| code["configuration"]["target"]["mcu"].as_str())
            .unwrap_or("unknown")
            .to_owned();
        let transport = fast["transport"].as_str().unwrap_or("offline").to_owned();
        let sn = fast["deviceSn"].as_str().unwrap_or("").to_owned();
        (project, mcu, transport, sn)
    }

    pub fn export_report_to_path(
        &self,
        ctx: &StudioCtx,
        md_path: PathBuf,
    ) -> Result<(PathBuf, PathBuf), String> {
        let suite = self.suite.get_untracked();
        let kind = self.suite_kind.get_untracked();
        let code = ctx.code_state.get_untracked();
        let (project, mcu, transport, sn) = self.report_context(ctx);
        let json_path = md_path.with_extension("json");
        let base_dir = md_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(base_dir).map_err(|e| e.to_string())?;
        let stem = md_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("report");

        let (md, json_val) = if kind == TestSuiteKind::Characteristic {
            let crecs = self.char_records.get_untracked();
            let rig = self.bench_rig.get_untracked();
            let cfg = self.char_config.get_untracked();
            let md = runner::render_characteristic_report_markdown(
                &suite.characteristic_cases,
                &crecs,
                &rig,
                &cfg,
                &project,
                &mcu,
                &transport,
                &sn,
            );
            let jv = runner::build_characteristic_report_json(
                &suite.characteristic_cases,
                &crecs,
                &rig,
                &cfg,
                &project,
                &mcu,
                &transport,
                &sn,
            );
            (md, jv)
        } else {
            let active_cases = Self::applicable_cases(&suite, kind, &code);
            let recs = self.records_for(kind).get_untracked();
            let thresholds = self.effective_thresholds_untracked(kind);
            let criteria = self.criteria_overrides.get_untracked();
            let bundled =
                bundle_report_attachments(&recs, base_dir, &format!("{stem}_attachments"))?;
            let md = runner::render_report_markdown(
                &suite,
                kind,
                &active_cases,
                &bundled,
                &thresholds,
                &criteria,
                &project,
                &mcu,
                &transport,
                &sn,
            );
            let jv = runner::build_report_json(
                &suite,
                kind,
                &active_cases,
                &bundled,
                &thresholds,
                &criteria,
                &project,
                &mcu,
                &transport,
                &sn,
            );
            (md, jv)
        };

        std::fs::write(&md_path, md).map_err(|e| e.to_string())?;
        let pretty = serde_json::to_string_pretty(&json_val).map_err(|e| e.to_string())?;
        std::fs::write(&json_path, format!("{pretty}\n")).map_err(|e| e.to_string())?;
        Ok((md_path, json_path))
    }

    pub fn export_report_dialog(&self, ctx: &StudioCtx) {
        let state = *self;
        let c = ctx.clone();
        let kind = self.suite_kind.get_untracked();
        let project = ctx.code_state.get_untracked()["projectName"]
            .as_str()
            .unwrap_or("ABD-FOC")
            .to_owned();
        ctx.spawn_task(async move {
            let dialog = SaveDialog::new()
                .title(format!("导出{}报告", kind.label()))
                .file_name(format!("{project}-{}-report.md", kind.as_str()))
                .filter(FileFilter::new("Markdown 报告", ["md"]));
            match pick_save_path(dialog).await {
                Ok(Some(path)) => match state.export_report_to_path(&c, path) {
                    Ok((md_p, json_p)) => c.push_toast(
                        "success",
                        format!("{}报告已导出", kind.label()),
                        format!(
                            "已保存 {} 与 {}",
                            md_p.display(),
                            json_p.file_name().and_then(|n| n.to_str()).unwrap_or("")
                        ),
                    ),
                    Err(err) => c.push_toast("danger", "导出测试报告失败", err),
                },
                Ok(None) => {}
                Err(err) => c.push_toast(
                    "danger",
                    "打开保存对话框失败",
                    rt_shared::diagnostics::with_detail("未能打开文件保存对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn save_report_to_database(&self, ctx: &StudioCtx) {
        let kind = self.suite_kind.get_untracked();
        let code = ctx.code_state.get_untracked();
        let fast = ctx.link_fast.get_untracked();
        let full = ctx.link_full.get_untracked();
        let raw_sn = fast["deviceSn"].as_str().unwrap_or("");
        let sn = rt_shared::device_sn::normalize(raw_sn)
            .ok()
            .flatten()
            .unwrap_or(rt_shared::device_sn::UNASSIGNED)
            .to_owned();
        let connected = fast["connected"] == true;
        let project_bound = full["deviceProjectBound"] != false;
        let (unit_dir, label) = if connected
            && let Some(session_dir) = fast["sessionDir"].as_str().filter(|s| !s.is_empty())
        {
            let target = if !project_bound {
                full["deviceTargetName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("外部设备")
            } else {
                code["projectName"].as_str().unwrap_or("当前工程")
            };
            (PathBuf::from(session_dir), target.to_owned())
        } else if !project_bound
            && let Some(device_root) = full["deviceRoot"].as_str().filter(|s| !s.is_empty())
        {
            let target = full["deviceTargetName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("外部设备");
            (PathBuf::from(device_root).join(&sn), target.to_owned())
        } else if let Some(project_dir) = code["projectPath"]
            .as_str()
            .filter(|s| !s.is_empty())
            .and_then(|p| std::path::Path::new(p).parent())
        {
            let project = code["projectName"]
                .as_str()
                .unwrap_or("当前工程")
                .to_owned();
            (project_dir.join("devices").join(&sn), project)
        } else if let Some(device_root) = full["deviceRoot"].as_str().filter(|s| !s.is_empty()) {
            let project = code["projectName"].as_str().unwrap_or("New FOC").to_owned();
            (PathBuf::from(device_root).join(&sn), project)
        } else {
            ctx.push_toast("warning", "当前工程尚未保存, 无法归档到数据库", "");
            return;
        };
        match save_current_report_to_dir(ctx, &unit_dir, &sn) {
            Ok((json_p, _)) => {
                ctx.push_toast(
                    "success",
                    format!("{}报告已存入数据库 ({label} / {sn})", kind.label()),
                    json_p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                );
                if let Some(hooks) = DATABASE_HOOKS.get() {
                    (hooks.refresh)(ctx);
                }
            }
            Err(err) => ctx.push_toast("danger", "存入数据库失败", err),
        }
    }
}

pub fn save_current_report_to_dir(
    ctx: &StudioCtx,
    unit_dir: &std::path::Path,
    sn_override: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let state = HardwareTestState::get(ctx);
    let suite = state.suite.get_untracked();
    let kind = state.suite_kind.get_untracked();
    let code = ctx.code_state.get_untracked();
    let (project, mcu, transport, current_sn) = state.report_context(ctx);
    let sn = if !sn_override.is_empty() && sn_override != rt_shared::device_sn::UNASSIGNED {
        sn_override.to_owned()
    } else {
        current_sn
    };
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hooks = DATABASE_HOOKS
        .get()
        .ok_or_else(|| "数据库报告存储服务尚未初始化".to_owned())?;
    let (tests_dir, stem) = (hooks.allocate_test_report_stem)(unit_dir, ts)?;

    let (json_val, md) = if kind == TestSuiteKind::Characteristic {
        let crecs = state.char_records.get_untracked();
        let rig = state.bench_rig.get_untracked();
        let cfg = state.char_config.get_untracked();
        let jv = runner::build_characteristic_report_json(
            &suite.characteristic_cases,
            &crecs,
            &rig,
            &cfg,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        let md = runner::render_characteristic_report_markdown(
            &suite.characteristic_cases,
            &crecs,
            &rig,
            &cfg,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        (jv, md)
    } else {
        let active_cases = HardwareTestState::applicable_cases(&suite, kind, &code);
        let recs = state.records_for(kind).get_untracked();
        let thresholds = state.effective_thresholds_untracked(kind);
        let criteria = state.criteria_overrides.get_untracked();
        let bundled = bundle_report_attachments(&recs, &tests_dir, &format!("{stem}_attachments"))?;
        let md = runner::render_report_markdown(
            &suite,
            kind,
            &active_cases,
            &bundled,
            &thresholds,
            &criteria,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        let jv = runner::build_report_json(
            &suite,
            kind,
            &active_cases,
            &bundled,
            &thresholds,
            &criteria,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        (jv, md)
    };
    (hooks.save_test_report_with_stem)(&tests_dir, &stem, &json_val, &md)
}

fn sanitize_attachment_name(raw: &str, fallback_ext: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim();
    if cleaned.is_empty() {
        format!("attachment.{fallback_ext}")
    } else if Path::new(cleaned).extension().is_none() && !fallback_ext.is_empty() {
        format!("{cleaned}.{fallback_ext}")
    } else {
        cleaned.to_owned()
    }
}

fn build_attachments_from_paths(paths: &[PathBuf]) -> Vec<NoteAttachment> {
    let mut out = Vec::new();
    for path in paths {
        let Ok(meta) = std::fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment")
            .to_owned();
        out.push(NoteAttachment {
            file_name,
            path: path.to_string_lossy().into_owned(),
            kind: NoteAttachmentKind::from_path(path),
            bytes: meta.len(),
        });
    }
    out
}

fn stage_memory_attachment(
    case_id: &str,
    raw_name: &str,
    bytes: &[u8],
) -> Result<NoteAttachment, String> {
    let dir = std::env::temp_dir()
        .join("abd-foc-note-attachments")
        .join(sanitize_attachment_name(case_id, ""));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let fallback_ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "bin"
    };
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let raw = if raw_name.trim().is_empty() {
        format!("paste-{ts}.{fallback_ext}")
    } else {
        raw_name.to_owned()
    };
    let clean = sanitize_attachment_name(&raw, fallback_ext);
    let stem = Path::new(&clean)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment");
    let ext = Path::new(&clean)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback_ext);
    let mut target = dir.join(&clean);
    let mut seq = 1u32;
    while target.exists() {
        target = dir.join(format!("{stem}-{seq}.{ext}"));
        seq += 1;
    }
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&clean)
        .to_owned();
    Ok(NoteAttachment {
        file_name,
        path: target.to_string_lossy().into_owned(),
        kind: NoteAttachmentKind::from_path(&target),
        bytes: bytes.len() as u64,
    })
}

pub fn bundle_report_attachments(
    records: &BTreeMap<String, CaseRecord>,
    base_dir: &Path,
    folder_name: &str,
) -> Result<BTreeMap<String, CaseRecord>, String> {
    let has_any = records.values().any(|r| !r.attachments.is_empty());
    if !has_any {
        return Ok(records.clone());
    }
    let mut out = records.clone();
    let root = base_dir.join(folder_name);
    for (case_id, rec) in &mut out {
        if rec.attachments.is_empty() {
            continue;
        }
        let safe_case = sanitize_attachment_name(case_id, "");
        let case_dir = root.join(&safe_case);
        let mut next_atts = Vec::with_capacity(rec.attachments.len());
        for att in &rec.attachments {
            let src = PathBuf::from(&att.path);
            if !src.is_file() {
                next_atts.push(att.clone());
                continue;
            }
            std::fs::create_dir_all(&case_dir).map_err(|e| e.to_string())?;
            let clean = sanitize_attachment_name(&att.file_name, "");
            let stem = Path::new(&clean)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("attachment");
            let ext = Path::new(&clean).extension().and_then(|s| s.to_str());
            let mut dest_name = clean.clone();
            let mut dest = case_dir.join(&dest_name);
            let mut seq = 1u32;
            while dest.exists() {
                dest_name = match ext {
                    Some(e) if !e.is_empty() => format!("{stem}-{seq}.{e}"),
                    _ => format!("{stem}-{seq}"),
                };
                dest = case_dir.join(&dest_name);
                seq += 1;
            }
            std::fs::copy(&src, &dest).map_err(|e| format!("复制备注附件失败: {e}"))?;
            let bytes = std::fs::metadata(&dest)
                .map(|m| m.len())
                .unwrap_or(att.bytes);
            next_atts.push(NoteAttachment {
                file_name: dest_name.clone(),
                path: format!("{folder_name}/{safe_case}/{dest_name}"),
                kind: att.kind,
                bytes,
            });
        }
        rec.attachments = next_atts;
    }
    Ok(out)
}

pub fn bind(ctx: &StudioCtx) {
    let loaded = spec::load_suite();
    let defaults = loaded.defaults.clone();
    let char_defs = loaded.characteristic_defaults.clone();
    let first_char = loaded
        .characteristic_cases
        .first()
        .map(|c| c.id.clone())
        .unwrap_or_else(|| "char_speed_ripple".into());
    let mut layouts = ctx.dock_layouts.get_untracked();
    layouts
        .entry(TEST_WORKSPACE_ID.to_owned())
        .or_insert_with(default_test_dock_layout);
    ctx.dock_layouts.set(layouts);
    ctx.app_owner.run(|| {
        let zhifang_bench = zhifang_view::ZhifangBenchState::new();
        zhifang_view::start_poller(ctx, zhifang_bench);
        provide_context(HardwareTestState {
            suite: signal(Rc::new(loaded)),
            suite_kind: signal(TestSuiteKind::Release),
            thresholds: signal(Rc::new(defaults)),
            criteria_overrides: signal(Rc::new(BTreeMap::new())),
            release_records: signal(Rc::new(BTreeMap::new())),
            factory_records: signal(Rc::new(BTreeMap::new())),
            char_records: signal(Rc::new(BTreeMap::new())),
            bench_rig: signal(Rc::new(BenchRigConfig::default())),
            char_config: signal(Rc::new(char_defs)),
            selected_char_id: signal(first_char),
            active_group: signal("all".into()),
            collapsed_groups: signal(Rc::new(BTreeSet::new())),
            filter: signal(String::from("all")),
            expanded_id: signal(None),
            note_preview: signal(false),
            running_id: signal(None),
            running_transport: signal(None),
            comm_transport: signal(String::new()),
            encoder_variant: signal("all".into()),
            friction_variant: signal("all".into()),
            batch_running: signal(false),
            power_cycle: signal(None),
            zhifang_bench,
            cancel: signal_with(Rc::new(RefCell::new(None)), SignalEquals::Never),
        });
    });
}

pub fn render(ctx: &StudioCtx, _spec: &Value) -> AnyElement {
    view::render(ctx, HardwareTestState::get(ctx))
}

pub fn render_zhifang_panel(ctx: &StudioCtx, _spec: &Value) -> AnyElement {
    zhifang_view::render_zhifang_dock_panel(ctx, HardwareTestState::get(ctx))
}

pub fn snapshot(ctx: &StudioCtx) -> Value {
    let state = HardwareTestState::get(ctx);
    let suite = state.suite.get_untracked();
    let kind = state.suite_kind.get_untracked();
    let code = ctx.code_state.get_untracked();
    let active_cases = HardwareTestState::applicable_cases(&suite, kind, &code);
    let recs = state.records_for(kind).get_untracked();
    let thresholds = state.effective_thresholds_untracked(kind);
    let criteria = state.criteria_overrides.get_untracked();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut waiting = 0usize;
    let mut running = 0usize;
    let mut pending = 0usize;
    let mut required_pending = 0usize;
    let mut optional_pending = 0usize;
    let mut cases = Vec::with_capacity(active_cases.len());

    for c in &active_cases {
        let rec = recs.get(&c.id).cloned().unwrap_or_default();
        let gap = c.config_gap(&code);
        let is_opt = c.optional || gap.is_some();
        match rec.status {
            CaseStatus::Pass => passed += 1,
            CaseStatus::Fail => failed += 1,
            CaseStatus::Skip => skipped += 1,
            CaseStatus::WaitingJudge => {
                waiting += 1;
                if is_opt {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
            CaseStatus::Running => {
                running += 1;
                if is_opt {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
            CaseStatus::Pending => {
                pending += 1;
                if is_opt {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
        }
        cases.push(json!({
            "id": c.id,
            "group": c.group,
            "title": c.title,
            "mode": c.mode,
            "optional": c.optional,
            "executable": gap.is_none(),
            "configGap": gap.map(|g| json!({"reason": g.reason, "pageId": g.page_id})),
            "status": rec.status,
            "overridden": rec.overridden,
            "seconds": rec.seconds,
            "detail": rec.detail,
            "note": rec.note,
            "criteriaOverride": criteria.get(&c.id),
            "transports": rec.transport_results,
            "history": rec.history,
        }));
    }

    let crecs = state.char_records.get_untracked();
    let mut char_passed = 0usize;
    let mut char_failed = 0usize;
    let mut char_skipped = 0usize;
    let mut char_running = 0usize;
    let mut char_pending = 0usize;
    let char_items: Vec<Value> = suite
        .characteristic_cases
        .iter()
        .map(|c| {
            let r = crecs.get(&c.id).cloned().unwrap_or_default();
            match r.status {
                CaseStatus::Pass => char_passed += 1,
                CaseStatus::Fail => char_failed += 1,
                CaseStatus::Skip => char_skipped += 1,
                CaseStatus::Running => char_running += 1,
                _ => char_pending += 1,
            }
            json!({
                "id": c.id,
                "stage": c.stage,
                "stageTitle": c.stage_title,
                "category": c.category,
                "categoryTitle": c.category_title,
                "group": c.group,
                "groupTitle": c.group_title,
                "title": c.title,
                "status": r.status,
                "seconds": r.seconds,
                "detail": r.detail,
                "pointCount": r.points.len(),
                "kpis": r.kpis,
                "writeback": r.writeback,
                "writebackApplied": r.writeback_applied,
            })
        })
        .collect();

    if kind == TestSuiteKind::Characteristic {
        passed = char_passed;
        failed = char_failed;
        skipped = char_skipped;
        running = char_running;
        pending = char_pending;
        waiting = 0;
        required_pending = char_pending + char_running;
        optional_pending = 0;
    }
    let (total_n, auto_n, manual_n) = if kind == TestSuiteKind::Characteristic {
        let n = suite.characteristic_cases.len();
        (n, n, 0)
    } else {
        (
            active_cases.len(),
            active_cases
                .iter()
                .filter(|c| c.mode == TestMode::Auto)
                .count(),
            active_cases
                .iter()
                .filter(|c| c.mode == TestMode::Manual)
                .count(),
        )
    };

    let collapsed: Vec<String> = state
        .collapsed_groups
        .get_untracked()
        .iter()
        .cloned()
        .collect();

    json!({
        "schema": suite.schema,
        "suiteKind": kind.as_str(),
        "suiteLabel": kind.label(),
        "total": total_n,
        "autoTotal": auto_n,
        "manualTotal": manual_n,
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "waiting": waiting,
        "running": running,
        "pending": pending,
        "requiredPending": required_pending,
        "optionalPending": optional_pending,
        "batchRunning": state.batch_running.get_untracked(),
        "runningId": state.running_id.get_untracked(),
        "selectedCommTransport": state.comm_transport.get_untracked(),
        "activeGroup": state.active_group.get_untracked(),
        "collapsedGroups": collapsed,
        "openDocks": state.open_dock_ids(ctx),
        "thresholds": thresholds,
        "filter": state.filter.get_untracked(),
        "expandedId": state.expanded_id.get_untracked(),
        "cases": cases,
        "selectedCharacteristicId": state.selected_char_id.get_untracked(),
        "benchRig": &*state.bench_rig.get_untracked(),
        "characteristicConfig": &*state.char_config.get_untracked(),
        "characteristicCases": char_items,
        "characteristic": {
            "selectedId": state.selected_char_id.get_untracked(),
            "benchRig": &*state.bench_rig.get_untracked(),
            "config": &*state.char_config.get_untracked(),
            "cases": char_items,
        },
        "zhifangBench": state.zhifang_bench.snapshot_json(),
    })
}

pub fn handle_action(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    if spec["action"].as_str() != Some("hw_test") {
        return Err("未知工作台动作, 请检查 action 字段".into());
    }
    let state = HardwareTestState::get(ctx);
    let op = spec["op"].as_str().ok_or("hw_test 缺少 op 字段")?;
    match op {
        "set_suite" => {
            let raw = spec["suite"].as_str().unwrap_or("release");
            state.set_suite_kind(TestSuiteKind::parse(raw));
        }
        "jump_configure" => {
            let page = spec["page"]
                .as_str()
                .ok_or("hw_test jump_configure 缺少 page")?;
            state.jump_to_configure_page(ctx, page);
        }
        "start" => {
            let id = spec["id"].as_str().ok_or("hw_test start 缺少 id")?;
            state.start_case(ctx, id);
        }
        "start_characteristic" => {
            let id = spec["id"]
                .as_str()
                .ok_or("hw_test start_characteristic 缺少 id")?;
            state.set_suite_kind(TestSuiteKind::Characteristic);
            state.start_characteristic(ctx, id);
        }
        "run_all_characteristics" => {
            state.set_suite_kind(TestSuiteKind::Characteristic);
            let stage = spec["stage"].as_str();
            state.run_characteristics_stage(ctx, stage);
        }
        "select_characteristic" | "select_char" => {
            let id = spec["id"]
                .as_str()
                .ok_or("hw_test select_characteristic 缺少 id")?;
            state
                .selected_char_id
                .set(normalize_char_case_id(id).to_owned());
        }
        "writeback_characteristic" => {
            let id = spec["id"]
                .as_str()
                .ok_or("hw_test writeback_characteristic 缺少 id")?;
            state.apply_characteristic_writeback(ctx, normalize_char_case_id(id));
        }
        "set_bench_rig" => {
            state.update_bench_rig(|r| {
                if let Some(v) = spec["preset"].as_str() {
                    r.apply_preset(BenchPreset::parse(v));
                }
                if let Some(v) = spec["controlInterface"].as_str() {
                    r.set_control_interface(BenchInterfaceKind::parse(v));
                }
                if let Some(v) = spec["controlEndpoint"].as_str() {
                    r.set_control_endpoint(v.to_owned());
                }
                if let Some(v) = spec["loadMode"].as_str() {
                    r.load_mode = LoadRigMode::parse(v);
                }
                if let Some(v) = spec["companionTransport"].as_str() {
                    r.companion_transport = CompanionDriveTransport::parse(v);
                }
                if let Some(v) = spec["companionEndpoint"].as_str() {
                    r.companion_endpoint = v.to_owned();
                }
                if let Some(v) = spec["dynoPort"].as_str() {
                    r.dyno_port = v.to_owned();
                }
                if let Some(v) = spec["torqueSource"].as_str() {
                    r.torque_source = TorqueSourceKind::parse(v);
                }
                if let Some(v) = spec["torquePort"].as_str() {
                    r.torque_port = v.to_owned();
                }
                if let Some(v) = spec["powerSource"].as_str() {
                    r.power_source = PowerSourceKind::parse(v);
                }
                if let Some(v) = spec["powerPort"].as_str() {
                    r.power_port = v.to_owned();
                }
                if let Some(v) = spec["adsNetId"].as_str() {
                    r.ads_net_id = v.to_owned();
                }
                if let Some(v) = spec["adsPort"].as_u64() {
                    r.ads_port = (v as u16).max(1);
                }
            });
        }
        "zhifang_connect" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_connect",
                params,
                "连接台架 PLC",
            )?;
        }
        "zhifang_disconnect" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_disconnect",
                json!({}),
                "断开台架 PLC",
            )?;
        }
        "zhifang_poll" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_poll",
                json!({}),
                "读取台架 PLC",
            )?;
        }
        "zhifang_configure" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_configure",
                params,
                "配置台架参数",
            )?;
        }
        "zhifang_claim" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_claim",
                json!({}),
                "申请台架控制权",
            )?;
        }
        "zhifang_release_control" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_release_control",
                json!({}),
                "交还台架控制权",
            )?;
        }
        "zhifang_enable_load" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_enable_load",
                json!({}),
                "负载伺服使能",
            )?;
        }
        "zhifang_stop_load" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_stop_load",
                json!({}),
                "负载伺服停机",
            )?;
        }
        "zhifang_select_mode" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_select_mode",
                params,
                "切换控制模式",
            )?;
        }
        "zhifang_set_target" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_set_target",
                params,
                "下发运动目标",
            )?;
        }
        "zhifang_zero_target" => {
            state.zhifang_bench.clear_target_draft();
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_zero_target",
                json!({}),
                "目标清零",
            )?;
        }
        "zhifang_cylinder" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_cylinder",
                params,
                "气缸动作",
            )?;
        }
        "zhifang_reset_alarm" => {
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_reset_alarm",
                json!({}),
                "PLC 故障复位",
            )?;
        }
        "zhifang_scan_symbols" => {
            let params = if spec["params"].is_object() {
                spec["params"].clone()
            } else {
                spec.clone()
            };
            state.zhifang_bench.run_action_blocking(
                ctx,
                "bench.zhifang_scan_symbols",
                params,
                "扫描 PLC 符号表",
            )?;
        }
        "zhifang_set_draft" => {
            if let Some(u) = spec["unit"].as_str() {
                state
                    .zhifang_bench
                    .switch_target_unit(rtdevice::ts1000::ZhifangControlMode::parse(u));
            }
            if let Some(t) = spec["input"].as_str() {
                state.zhifang_bench.set_target_draft_str(t);
            }
            if let Some(v) = spec["value"].as_f64() {
                state.zhifang_bench.set_target_value(v);
            }
        }
        "zhifang_clear_logs" => state.zhifang_bench.clear_logs(),
        "zhifang_dismiss_error" => state.zhifang_bench.dismiss_error(),
        "open_bench_dock" => state.open_dock(ctx, ZHIFANG_BENCH_DOCK_ID),
        "toggle_bench_dock" => state.toggle_dock(ctx, ZHIFANG_BENCH_DOCK_ID),
        "set_char_config" | "set_char_param" => {
            state.update_char_config(|c| {
                let apply_key = |c: &mut CharacteristicDefaults, k: &str, val: &Value| match k {
                    "velRampMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.vel_ramp_ms = v.clamp(20, 15000);
                        }
                    }
                    "pendulumMaxAngleDeg" => {
                        if let Some(v) = val.as_f64() {
                            c.pendulum_max_angle_deg = v.clamp(10.0, 150.0);
                        }
                    }
                    "noLoadSpeedSteps" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.no_load_speed_steps = (v as usize).clamp(3, 20);
                        }
                    }
                    "speedStepDwellMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.speed_step_dwell_ms = v.clamp(60, 10000);
                        }
                    }
                    "rippleWindowS" => {
                        if let Some(v) = val.as_f64() {
                            c.ripple_window_s = v.clamp(0.15, 120.0);
                        }
                    }
                    "breakawayTrials" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.breakaway_trials = (v as usize).clamp(3, 16);
                        }
                    }
                    "ktPointCount" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.kt_point_count = (v as usize).clamp(4, 24);
                        }
                    }
                    "ktDwellMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.kt_dwell_ms = v.clamp(60, 10000);
                        }
                    }
                    "ktCooldownMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.kt_cooldown_ms = v;
                        }
                    }
                    "ktMaxCurrentRatio" => {
                        if let Some(v) = val.as_f64() {
                            c.kt_max_current_ratio = v.clamp(0.5, 3.5);
                        }
                    }
                    "tnSpeedSteps" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.tn_speed_steps = (v as usize).clamp(3, 12);
                        }
                    }
                    "tnLoadSteps" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.tn_load_steps = (v as usize).clamp(2, 10);
                        }
                    }
                    "tnPointDwellMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.tn_point_dwell_ms = v.clamp(60, 10000);
                        }
                    }
                    "ratedDurationS" => {
                        if let Some(v) = val.as_f64() {
                            c.rated_duration_s = v.clamp(0.5, 14400.0);
                        }
                    }
                    "sensorDriftDurationS" => {
                        if let Some(v) = val.as_f64() {
                            c.sensor_drift_duration_s = v.clamp(0.4, 7200.0);
                        }
                    }
                    "peakPulseMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.peak_pulse_ms = v.clamp(60, 5000);
                        }
                    }
                    "peakCooldownMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.peak_cooldown_ms = v;
                        }
                    }
                    "transientWindowMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.transient_window_ms = v.clamp(60, 5000);
                        }
                    }
                    "collisionThresholdPct" => {
                        if let Some(v) = val.as_f64() {
                            c.collision_threshold_pct = v.clamp(2.0, 80.0);
                        }
                    }
                    "bandwidthMaxHz" => {
                        if let Some(v) = val.as_f64() {
                            c.bandwidth_max_hz = v.clamp(10.0, 500.0);
                        }
                    }
                    "bandwidthPoints" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.bandwidth_points = (v as usize).clamp(4, 24);
                        }
                    }
                    "bandwidthDwellMs" => {
                        if let Some(v) = val.as_u64().or_else(|| val.as_f64().map(|x| x as u64)) {
                            c.bandwidth_dwell_ms = v.clamp(36, 5000);
                        }
                    }
                    _ => {}
                };
                if let Some(k) = spec["key"].as_str() {
                    apply_key(c, k, &spec["value"]);
                } else if let Some(obj) = spec.as_object() {
                    for (k, val) in obj {
                        apply_key(c, k, val);
                    }
                }
            });
        }
        "start_transport" => {
            let id = spec["id"]
                .as_str()
                .ok_or("hw_test start_transport 缺少 id")?;
            let tr = spec["transport"]
                .as_str()
                .ok_or("hw_test start_transport 缺少 transport")?;
            state.start_comm_transport(ctx, id, tr);
        }
        "select_transport" => {
            let tr = spec["transport"].as_str().unwrap_or("").to_owned();
            state.comm_transport.set(tr);
        }
        "run_all_auto" => state.run_all_auto(ctx),
        "stop" => state.stop_active(ctx),
        "reset" => state.reset_all(ctx),
        "reload" => state.reload_catalog(ctx),
        "judge" => {
            let id = spec["id"].as_str().ok_or("hw_test judge 缺少 id")?;
            let verdict = match spec["status"].as_str().unwrap_or("") {
                "pass" => CaseStatus::Pass,
                "fail" => CaseStatus::Fail,
                "skip" => CaseStatus::Skip,
                other => return Err(format!("无效判定状态: {other}")),
            };
            state.judge(ctx, id, verdict);
        }
        "note" => {
            let id = spec["id"].as_str().ok_or("hw_test note 缺少 id")?;
            let text = spec["note"].as_str().unwrap_or("").to_owned();
            state.set_note(id, text);
        }
        "clear_history" => {
            let id = spec["id"].as_str().ok_or("hw_test clear_history 缺少 id")?;
            state.clear_history(id);
        }
        "set_threshold" => {
            let key = spec["key"]
                .as_str()
                .ok_or("hw_test set_threshold 缺少 key")?;
            let val = &spec["value"];
            state.update_threshold(|d| match key {
                "minSampleHz" => {
                    if let Some(v) = val.as_f64() {
                        d.min_sample_hz = v;
                    }
                }
                "minBusV" => {
                    if let Some(v) = val.as_f64() {
                        d.min_bus_v = v;
                    }
                }
                "maxBusV" => {
                    if let Some(v) = val.as_f64() {
                        d.max_bus_v = v;
                    }
                }
                "minTempC" => {
                    if let Some(v) = val.as_f64() {
                        d.min_temp_c = v;
                    }
                }
                "maxTempC" => {
                    if let Some(v) = val.as_f64() {
                        d.max_temp_c = v;
                    }
                }
                "maxZeroVelocityRms" => {
                    if let Some(v) = val.as_f64() {
                        d.max_zero_velocity_rms = v;
                    }
                }
                "maxZeroCurrentRms" => {
                    if let Some(v) = val.as_f64() {
                        d.max_zero_current_rms = v;
                    }
                }
                "lowVelocityRadS" => {
                    if let Some(v) = val.as_f64() {
                        d.low_velocity_rad_s = v;
                    }
                }
                "maxLowVelocityCurrentA" => {
                    if let Some(v) = val.as_f64() {
                        d.max_low_velocity_current_a = v;
                    }
                }
                "maxEncoderJitterRad" => {
                    if let Some(v) = val.as_f64() {
                        d.max_encoder_jitter_rad = v;
                    }
                }
                "maxTorqueJitterNm" => {
                    if let Some(v) = val.as_f64() {
                        d.max_torque_jitter_nm = v;
                    }
                }
                "maxTorqueStaticAbsNm" => {
                    if let Some(v) = val.as_f64() {
                        d.max_torque_static_abs_nm = v;
                    }
                }
                "sdoTestKey" => {
                    if let Some(s) = val.as_str() {
                        d.sdo_test_key = s.to_owned();
                    }
                }
                _ => {}
            });
        }
        "set_duration" => {
            let id = spec["id"].as_str().ok_or("hw_test set_duration 缺少 id")?;
            let seconds = spec["seconds"]
                .as_f64()
                .or_else(|| spec["value"].as_f64())
                .ok_or("hw_test set_duration 缺少 seconds")?;
            if !seconds.is_finite() || seconds <= 0.0 {
                return Err("持续时间必须大于 0".into());
            }
            let clamped = seconds.clamp(0.1, 3600.0);
            state.update_threshold(|d| {
                d.case_durations_s.insert(id.to_owned(), clamped);
            });
        }
        "reset_thresholds" => state.reset_thresholds(),
        "set_criteria" => {
            let id = spec["id"].as_str().ok_or("hw_test set_criteria 缺少 id")?;
            let text = spec["criteria"].as_str().unwrap_or("").to_owned();
            state.set_criteria_override(id, text);
        }
        "group" => {
            let group = spec["group"].as_str().unwrap_or("all").to_owned();
            state.active_group.set(group);
        }
        "toggle_group" => {
            let group = spec["group"]
                .as_str()
                .ok_or("hw_test toggle_group 缺少 group")?;
            state.toggle_group(group);
        }
        "open_dock" => {
            let panel = spec["panel"]
                .as_str()
                .ok_or("hw_test open_dock 缺少 panel")?;
            state.open_dock(ctx, panel);
        }
        "close_dock" => {
            let panel = spec["panel"]
                .as_str()
                .ok_or("hw_test close_dock 缺少 panel")?;
            state.close_dock(ctx, panel);
        }
        "filter" => {
            let filter = spec["filter"].as_str().unwrap_or("all").to_owned();
            state.filter.set(filter);
        }
        "expand" => {
            state
                .expanded_id
                .set(spec["id"].as_str().map(str::to_owned));
        }
        "assist" => {
            let kind = spec["kind"].as_str().ok_or("hw_test assist 缺少 kind")?;
            state.assist_action(ctx, kind);
        }
        "export" => {
            let path = spec["path"].as_str().ok_or("hw_test export 缺少 path")?;
            let (md, js) = state.export_report_to_path(ctx, PathBuf::from(path))?;
            return Ok(json!({
                "mdPath": md.display().to_string(),
                "jsonPath": js.display().to_string(),
                "hardwareTest": snapshot(ctx),
            }));
        }
        other => return Err(format!("未知 hw_test 操作: {other}")),
    }
    Ok(json!({ "hardwareTest": snapshot(ctx) }))
}
