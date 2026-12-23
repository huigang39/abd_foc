mod runner;
mod spec;
mod view;

use super::*;
use crate::ui::{shell::capture, state::collect_layout_panels};
use nsh_base::dock::{DockAreaApi, DockAreaLayout, DockLayout, PanelId};
use nsh_core::{
    PasteEvent,
    access::file_url_path,
    element::{FileDropEvent, SignalEquals, blocking, pick_paths, pick_save_path, signal_with},
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
};
use runner::{CaseRecord, CaseStatus, NoteAttachment, NoteAttachmentKind, PowerCycleStage};
use spec::{SuiteDefaults, TestCaseSpec, TestMode, TestSuiteSpec};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const TEST_WORKSPACE_ID: &str = "test";
pub(super) const TEST_DETAIL_PANEL: &str = "test::detail";
pub(super) const ENCODER_VARIANTS: &[(&str, &str)] = &[
    ("all", "全部校准"),
    ("motor", "电机轴校准"),
    ("output", "输出轴校准"),
];
pub(super) const FRICTION_VARIANTS: &[(&str, &str)] = &[
    ("all", "全部辨识"),
    ("20", "20 °C"),
    ("40", "40 °C"),
    ("60", "60 °C"),
    ("80", "80 °C"),
];

pub(super) fn default_test_dock_layout() -> DockAreaLayout {
    DockAreaLayout::new(DockLayout::tabs().panel(TEST_DETAIL_PANEL)).normalized()
}

pub(super) fn is_comm_case(id: &str) -> bool {
    matches!(id, "comm_pdo_test" | "comm_sdo_test")
}

pub(super) fn is_calibration_case(id: &str) -> bool {
    matches!(
        id,
        "cal_encoder"
            | "cal_electrical_zero"
            | "cal_friction_id"
            | "cal_torque_ripple"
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
                seconds,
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
pub(crate) struct HardwareTestState {
    pub suite: Signal<Rc<TestSuiteSpec>>,
    pub thresholds: Signal<Rc<SuiteDefaults>>,
    pub criteria_overrides: Signal<Rc<BTreeMap<String, String>>>,
    pub records: Signal<Rc<BTreeMap<String, CaseRecord>>>,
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
    cancel: Signal<Rc<RefCell<Option<Arc<AtomicBool>>>>>,
}

impl HardwareTestState {
    fn get(ctx: &StudioCtx) -> Self {
        ctx.app_owner
            .run(use_context::<Self>)
            .expect("hardware_test bound at startup")
    }

    pub fn applicable_cases(suite: &TestSuiteSpec, code: &Value) -> Vec<TestCaseSpec> {
        suite
            .cases
            .iter()
            .filter(|case| case.matches_project(code))
            .cloned()
            .collect()
    }

    pub fn visible_cases(
        suite: &TestSuiteSpec,
        code: &Value,
        recs: &BTreeMap<String, CaseRecord>,
        active_group: &str,
        filter: &str,
    ) -> Vec<TestCaseSpec> {
        suite
            .cases
            .iter()
            .filter(|case| case.matches_project(code))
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
        let mut next = (*self.thresholds.get_untracked()).clone();
        f(&mut next);
        self.thresholds.set(Rc::new(next));
    }

    pub fn reset_thresholds(&self) {
        let defaults = self.suite.get_untracked().defaults.clone();
        self.thresholds.set(Rc::new(defaults));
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
        let code = ctx.code_state.get_untracked();
        let recs = self.records.get_untracked();
        let group = self.active_group.get_untracked();
        let filter = self.filter.get_untracked();
        let visible = Self::visible_cases(&suite, &code, &recs, &group, &filter);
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

    fn update_record(&self, id: &str, f: impl FnOnce(&mut CaseRecord)) {
        let mut map = (*self.records.get_untracked()).clone();
        let entry = map.entry(id.to_owned()).or_default();
        f(entry);
        self.records.set(Rc::new(map));
    }

    pub fn stop_active(&self, ctx: &StudioCtx) {
        self.cancel_running();
        self.batch_running.set(false);
        if let Some(id) = self.running_id.get_untracked() {
            self.update_record(&id, |r| {
                if r.status == CaseStatus::Running {
                    r.status = CaseStatus::Pending;
                    r.detail = "已停止执行".into();
                    r.push_log(CaseStatus::WaitingJudge, 0.0, "已停止执行", None);
                }
            });
            self.running_id.set(None);
        }
        self.running_transport.set(None);
        let fast = ctx.link_fast.get_untracked();
        if fast["connected"] == true {
            ctx.call_rtlink("waveform.toggle", json!({"running": false}), None);
            ctx.call_rtlink("device.disable", json!({}), None);
            if fast["sound"]["playing"] == true {
                ctx.call_rtlink("sound.stop", json!({}), None);
            }
        }
    }

    pub fn reset_all(&self, ctx: &StudioCtx) {
        self.stop_active(ctx);
        self.records.set(Rc::new(BTreeMap::new()));
        self.power_cycle.set(None);
        self.expanded_id.set(None);
        ctx.push_toast("info", "已重置全部测试项状态", "");
    }

    pub fn reload_catalog(&self, ctx: &StudioCtx) {
        let loaded = spec::load_suite();
        let defaults = loaded.defaults.clone();
        self.suite.set(Rc::new(loaded));
        self.thresholds.set(Rc::new(defaults));
        ctx.push_toast("info", "已重新加载测试清单", "");
    }

    pub fn set_note(&self, id: &str, note: String) {
        self.update_record(id, |r| r.note = note);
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
                super::shelf::image_viewer::open_image_preview_window(path, att.file_name.clone());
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
                Err(err) => c.push_toast("warning", "打开文件对话框失败", err.to_string()),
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
            "midi_sound_manual"
                | "ctrl_mode_hm"
                | "ctrl_mode_asc"
                | "ctrl_mode_if"
                | "ctrl_mode_vf"
        ) {
            let fast = ctx.link_fast.get_untracked();
            if fast["connected"] == true {
                if id == "midi_sound_manual" && fast["sound"]["playing"] == true {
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
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            ctx.push_toast(
                "warning",
                "当前已有测试项正在运行, 请等待完成或先点击停止",
                "",
            );
            return;
        }
        let suite = self.suite.get_untracked();
        let Some(case) = suite.cases.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.expanded_id.set(Some(case.id.clone()));

        if case.requires_connected && ctx.link_fast.get_untracked()["connected"] != true {
            let st = if case.mode == TestMode::Auto {
                CaseStatus::Fail
            } else {
                CaseStatus::WaitingJudge
            };
            let msg = "尚未连接关节设备, 请先在顶部连接设备后再开始";
            self.update_record(&case.id, |r| {
                r.status = st;
                r.detail = msg.into();
                r.push_log(st, 0.0, msg, None);
            });
            ctx.push_toast("warning", "请先连接关节设备后再开始测试", "");
            return;
        }

        let defaults = (*self.thresholds.get_untracked()).clone();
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
            TestMode::Auto => self.start_auto_case(ctx, case, defaults),
            TestMode::Manual => self.start_manual_case(ctx, case, defaults),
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
        let Some(case) = suite.cases.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.expanded_id.set(Some(case.id.clone()));
        self.comm_transport.set(transport.to_owned());

        let defaults = (*self.thresholds.get_untracked()).clone();
        let cancel = self.fresh_cancel();
        let case_id = case.id.clone();
        let tr = transport.to_owned();
        let tr_label = runner::transport_label(transport).to_owned();
        self.running_id.set(Some(case_id.clone()));
        self.running_transport.set(Some(tr.clone()));
        let running_detail = match case.duration_s {
            Some(def_dur) => {
                let dur = defaults.duration_for(&case_id, def_dur);
                format!("正在切换至 {tr_label} 并执行检测 (持续 {dur:.1}s)...")
            }
            None => format!("正在切换至 {tr_label} 并执行检测..."),
        };
        self.update_record(&case_id, |r| {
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
            state.update_record(&case_id, |r| {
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
                format!("{} ({tr_label}) — {}", case.title, verdict.label()),
                &outcome.detail,
            );
        });
    }

    fn start_auto_case(&self, ctx: &StudioCtx, case: TestCaseSpec, defaults: SuiteDefaults) {
        let cancel = self.fresh_cancel();
        let case_id = case.id.clone();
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
                format!("正在自动执行检测 (持续 {dur:.1}s)...")
            }
            None => "正在自动执行检测...".into(),
        };
        self.update_record(&case_id, |r| {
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
            let outcome = blocking(move || runner::run_auto_case(&orch, &cid, &defaults, &cancel))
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
            state.update_record(&case_id, |r| {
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
                format!("{} — {}", case.title, verdict.label()),
                &outcome.detail,
            );
        });
    }

    fn start_manual_case(&self, ctx: &StudioCtx, case: TestCaseSpec, defaults: SuiteDefaults) {
        let case_id = case.id.clone();
        let assist = case.assist.clone().unwrap_or_default();
        self.update_record(&case_id, |r| {
            r.status = CaseStatus::WaitingJudge;
            r.overridden = false;
            r.detail = "已进入人工核验, 请按步骤操作后点击\"通过\"或\"失败\"".into();
        });

        let record_hint = |msg: &str| {
            self.update_record(&case_id, |r| {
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
            "cal_torque_ripple" => {
                self.start_calibration_workflow(ctx, "cal_torque_ripple", None);
            }
            "cal_torque_zero" => {
                self.start_calibration_workflow(ctx, "cal_torque_zero", None);
            }
            "ctrl_mode_hm" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": 6}}), None);
                record_hint(
                    "已切入 HM (6) 回零模式, 确认机械安全后点击\"使能回零\"或打开控制面板操作",
                );
            }
            "ctrl_mode_asc" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": -124}}), None);
                record_hint("已切入 ASC (-124) 主动短路制动模式, 请使能验证阻尼制动后点击\"失能\"");
            }
            "ctrl_mode_if" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -126, "rxpdo.target": 0.0}}),
                    None,
                );
                record_hint(
                    "已切入 IF (-126) 电流开环模式 (目标 0), 请在本页打开控制与示波器面板试转",
                );
            }
            "ctrl_mode_vf" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -125, "rxpdo.target": 0.0}}),
                    None,
                );
                record_hint(
                    "已切入 VF (-125) 电压开环模式 (目标 0), 请在本页打开控制与示波器面板试转",
                );
            }
            "perf_rated" | "perf_peak" | "perf_dynamic" => {
                self.open_dock(ctx, "op::control");
                self.open_dock(ctx, "op::scope");
                record_hint(
                    "已在本页弹出控制与示波器面板, 请在安全台架加载条件下测试并记录实测数据",
                );
            }
            "power_cycle_sdo" => {
                let cancel = self.fresh_cancel();
                let orch = Arc::clone(&ctx.orch);
                let state = *self;
                self.running_id.set(Some(case_id.clone()));
                self.update_record(&case_id, |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在写入测试参数并写入 Flash, 随后断开连接...".into();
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
                            state.update_record(&case_id, |r| {
                                r.status = CaseStatus::WaitingJudge;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
                            });
                        }
                        Err(err) => {
                            let msg = format!("前置写入失败: {err}");
                            state.update_record(&case_id, |r| {
                                r.status = CaseStatus::Fail;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::Fail, 0.0, msg, None);
                            });
                        }
                    }
                });
            }
            "fault_safety" => {
                record_hint(
                    "请触发急停/保护并观察实时状态字与故障位变化, 排除后点击\"清除故障\"验证恢复",
                );
            }
            "midi_demo" => {
                ctx.call_rtlink("sound.demo", json!({}), None);
                record_hint(
                    "已加载内置示例曲目 (Nokia Tune), 请点击下方\"播放 / 暂停\"听辨电机发声",
                );
            }
            "gravity_panel" => {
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
                                .unwrap_or_else(|| "—".into()),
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
                    state.update_record(&case_id, |r| {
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
        if self.running_id.get_untracked().is_some() || self.batch_running.get_untracked() {
            return;
        }
        if ctx.link_fast.get_untracked()["connected"] != true {
            ctx.push_toast("warning", "请先连接关节设备后再运行自动测试项", "");
            return;
        }
        let suite = self.suite.get_untracked();
        let code = ctx.code_state.get_untracked();
        let auto_cases: Vec<TestCaseSpec> = Self::applicable_cases(&suite, &code)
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
        let defaults = (*self.thresholds.get_untracked()).clone();
        let c = ctx.clone();

        ctx.spawn_task(async move {
            let mut pass_n = 0usize;
            let mut fail_n = 0usize;
            for case in auto_cases {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let cid = case.id.clone();
                state.running_id.set(Some(cid.clone()));
                state.expanded_id.set(Some(cid.clone()));
                state.update_record(&cid, |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在自动执行检测...".into();
                    r.overridden = false;
                    r.auto_verdict = None;
                });

                let o = Arc::clone(&orch);
                let d = defaults.clone();
                let fl = Arc::clone(&cancel);
                let run_id = cid.clone();
                let outcome = blocking(move || runner::run_auto_case(&o, &run_id, &d, &fl))
                    .await
                    .unwrap_or_else(|_| runner::AutoOutcome {
                        passed: false,
                        seconds: 0.0,
                        detail: "后台测试任务异常中断".into(),
                        metrics: Value::Null,
                    });
                if cancel.load(Ordering::Relaxed) {
                    state.update_record(&cid, |r| {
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
                state.update_record(&cid, |r| {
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
                c.push_toast(
                    if fail_n == 0 { "success" } else { "warning" },
                    format!("自动测试完成: {pass_n} 通过 / {fail_n} 失败"),
                    "可继续逐项确认剩余人工核验项",
                );
            }
        });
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
            "cal_friction_id" => Some(("friction_id", "摩擦辨识", "辨识", true)),
            "cal_torque_ripple" => Some(("torque_ripple", "负载力矩倍频辨识", "辨识", true)),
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
            let msg = format!("尚未连接关节设备, 请先在顶部连接设备后再开始{verb}");
            self.update_record(case_id, |r| {
                r.status = CaseStatus::WaitingJudge;
                r.detail = msg.clone();
                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
            });
            ctx.push_toast("warning", format!("请先连接关节设备后再开始{verb}"), "");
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
        ctx.call_rtlink("workflow.confirm", json!({"id": wf_id}), Some("结果已保存"));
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
        match kind {
            "mode_hm_enable" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": 6}}), None);
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "mode_asc_enable" => {
                ctx.call_rtlink("pdo.write", json!({"writes": {"rxpdo.mode": -124}}), None);
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "mode_if_enable" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -126, "rxpdo.target": 0.2}}),
                    None,
                );
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "mode_vf_enable" => {
                ctx.call_rtlink(
                    "pdo.write",
                    json!({"writes": {"rxpdo.mode": -125, "rxpdo.target": 0.2}}),
                    None,
                );
                if ctx.link_fast.get_untracked()["enabled"] != true {
                    ctx.call_rtlink("device.enable", json!({}), None);
                }
            }
            "disable" => {
                ctx.call_rtlink("device.disable", json!({}), None);
            }
            "cal_enc_all" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "workflow.start",
                    json!({"id": "encoder_joint", "variant": "all"}),
                    None,
                );
            }
            "cal_enc_motor" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "workflow.start",
                    json!({"id": "encoder_joint", "variant": "motor"}),
                    None,
                );
            }
            "cal_enc_output" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink(
                    "workflow.start",
                    json!({"id": "encoder_joint", "variant": "output"}),
                    None,
                );
            }
            "cal_enc_discard" => {
                ctx.call_rtlink("workflow.discard", json!({"id": "encoder_joint"}), None);
            }
            "cal_ez_start" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink("workflow.start", json!({"id": "electrical_zero"}), None);
            }
            "cal_ez_confirm" => {
                ctx.call_rtlink("workflow.confirm", json!({"id": "electrical_zero"}), None);
            }
            "cal_ez_discard" => {
                ctx.call_rtlink("workflow.discard", json!({"id": "electrical_zero"}), None);
            }
            "cal_fric_start" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink("workflow.start", json!({"id": "friction_id"}), None);
            }
            "cal_fric_confirm" => {
                ctx.call_rtlink("workflow.confirm", json!({"id": "friction_id"}), None);
            }
            "cal_fric_discard" => {
                ctx.call_rtlink("workflow.discard", json!({"id": "friction_id"}), None);
            }
            "cal_rip_start" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink("workflow.start", json!({"id": "torque_ripple"}), None);
            }
            "cal_rip_confirm" => {
                ctx.call_rtlink("workflow.confirm", json!({"id": "torque_ripple"}), None);
            }
            "cal_rip_discard" => {
                ctx.call_rtlink("workflow.discard", json!({"id": "torque_ripple"}), None);
            }
            "cal_trq_start" => {
                ctx.call_rtlink("device.disable", json!({}), None);
                ctx.call_rtlink("workflow.start", json!({"id": "load_torque_zero"}), None);
            }
            "cal_trq_confirm" => {
                ctx.call_rtlink("workflow.confirm", json!({"id": "load_torque_zero"}), None);
            }
            "cal_trq_discard" => {
                ctx.call_rtlink("workflow.discard", json!({"id": "load_torque_zero"}), None);
            }
            "power_cycle_verify" => {
                let Some(stage) = self.power_cycle.get_untracked() else {
                    ctx.push_toast("warning", "请先点击\"开始测试\"写入并保存掉电测试参数", "");
                    return;
                };
                let cancel = self.fresh_cancel();
                let orch = Arc::clone(&ctx.orch);
                let state = *self;
                let st_clone = (*stage).clone();
                self.running_id.set(Some("power_cycle_manual".into()));
                self.update_record("power_cycle_manual", |r| {
                    r.status = CaseStatus::Running;
                    r.detail = "正在重连并回读 Flash 参数...".into();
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
                            state.update_record("power_cycle_manual", |r| {
                                r.status = CaseStatus::WaitingJudge;
                                r.detail = msg.clone();
                                r.push_log(CaseStatus::WaitingJudge, 0.0, msg, None);
                            });
                        }
                        Err(err) => {
                            let msg = format!("核验异常: {err}");
                            state.update_record("power_cycle_manual", |r| {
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
            "open_scope" => self.open_dock(ctx, "op::scope"),
            "open_control" => self.open_dock(ctx, "op::control"),
            "open_pdo" => self.open_dock(ctx, "op::pdo"),
            "open_sdo" => self.open_dock(ctx, "op::sdo"),
            "open_gravity" => self.open_dock(ctx, "op::gravity"),
            "open_midi" => self.open_dock(ctx, "op::sound"),
            "open_logs" => self.open_dock(ctx, "op::logs"),
            "open_stats" => self.open_dock(ctx, "op::stats"),
            "open_connection" => ctx.show_connection_settings.set(true),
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
        let code = ctx.code_state.get_untracked();
        let active_cases = Self::applicable_cases(&suite, &code);
        let recs = self.records.get_untracked();
        let thresholds = self.thresholds.get_untracked();
        let criteria = self.criteria_overrides.get_untracked();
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
        let bundled = bundle_report_attachments(&recs, base_dir, &format!("{stem}_attachments"))?;
        let md = runner::render_report_markdown(
            &suite,
            &active_cases,
            &bundled,
            &thresholds,
            &criteria,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        let json_val = runner::build_report_json(
            &suite,
            &active_cases,
            &bundled,
            &thresholds,
            &criteria,
            &project,
            &mcu,
            &transport,
            &sn,
        );
        std::fs::write(&md_path, md).map_err(|e| e.to_string())?;
        let pretty = serde_json::to_string_pretty(&json_val).map_err(|e| e.to_string())?;
        std::fs::write(&json_path, format!("{pretty}\n")).map_err(|e| e.to_string())?;
        Ok((md_path, json_path))
    }

    pub fn export_report_dialog(&self, ctx: &StudioCtx) {
        let state = *self;
        let c = ctx.clone();
        let project = ctx.code_state.get_untracked()["projectName"]
            .as_str()
            .unwrap_or("ABD-FOC")
            .to_owned();
        ctx.spawn_task(async move {
            let dialog = SaveDialog::new()
                .title("导出实机验收测试报告")
                .file_name(format!("{project}-hardware-test-report.md"))
                .filter(FileFilter::new("Markdown 报告", ["md"]));
            match pick_save_path(dialog).await {
                Ok(Some(path)) => match state.export_report_to_path(&c, path) {
                    Ok((md_p, json_p)) => c.push_toast(
                        "success",
                        "验收测试报告已导出",
                        format!(
                            "已保存 {} 与 {}",
                            md_p.display(),
                            json_p.file_name().and_then(|n| n.to_str()).unwrap_or("")
                        ),
                    ),
                    Err(err) => c.push_toast("danger", "导出测试报告失败", err),
                },
                Ok(None) => {}
                Err(err) => c.push_toast("danger", "打开保存对话框失败", err.to_string()),
            }
        });
    }

    pub fn save_report_to_shelf(&self, ctx: &StudioCtx) {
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
                    format!("测试报告已存入数据库 ({label} / {sn})"),
                    json_p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                );
                super::shelf::ShelfState::get(ctx).refresh(ctx);
            }
            Err(err) => ctx.push_toast("danger", "存入数据库失败", err),
        }
    }
}

pub(crate) fn save_current_report_to_dir(
    ctx: &StudioCtx,
    unit_dir: &std::path::Path,
    sn_override: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let state = HardwareTestState::get(ctx);
    let suite = state.suite.get_untracked();
    let code = ctx.code_state.get_untracked();
    let active_cases = HardwareTestState::applicable_cases(&suite, &code);
    let recs = state.records.get_untracked();
    let thresholds = state.thresholds.get_untracked();
    let criteria = state.criteria_overrides.get_untracked();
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
    let (tests_dir, stem) = super::shelf::store::allocate_test_report_stem(unit_dir, ts)?;
    let bundled = bundle_report_attachments(&recs, &tests_dir, &format!("{stem}_attachments"))?;
    let md = runner::render_report_markdown(
        &suite,
        &active_cases,
        &bundled,
        &thresholds,
        &criteria,
        &project,
        &mcu,
        &transport,
        &sn,
    );
    let json_val = runner::build_report_json(
        &suite,
        &active_cases,
        &bundled,
        &thresholds,
        &criteria,
        &project,
        &mcu,
        &transport,
        &sn,
    );
    super::shelf::store::save_test_report_with_stem(&tests_dir, &stem, &json_val, &md)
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

pub(crate) fn bundle_report_attachments(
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

pub(crate) fn bind(ctx: &StudioCtx) {
    let loaded = spec::load_suite();
    let defaults = loaded.defaults.clone();
    let mut layouts = ctx.dock_layouts.get_untracked();
    layouts
        .entry(TEST_WORKSPACE_ID.to_owned())
        .or_insert_with(default_test_dock_layout);
    ctx.dock_layouts.set(layouts);
    ctx.app_owner.run(|| {
        provide_context(HardwareTestState {
            suite: signal(Rc::new(loaded)),
            thresholds: signal(Rc::new(defaults)),
            criteria_overrides: signal(Rc::new(BTreeMap::new())),
            records: signal(Rc::new(BTreeMap::new())),
            active_group: signal("all".into()),
            collapsed_groups: signal(Rc::new(BTreeSet::new())),
            filter: signal("all".into()),
            expanded_id: signal(None),
            note_preview: signal(false),
            running_id: signal(None),
            running_transport: signal(None),
            comm_transport: signal(String::new()),
            encoder_variant: signal("all".into()),
            friction_variant: signal("all".into()),
            batch_running: signal(false),
            power_cycle: signal(None),
            cancel: signal_with(Rc::new(RefCell::new(None)), SignalEquals::Never),
        });
    });
}

pub(crate) fn render(ctx: &StudioCtx, _spec: &Value) -> AnyElement {
    view::render(ctx, HardwareTestState::get(ctx))
}

pub(crate) fn snapshot(ctx: &StudioCtx) -> Value {
    let state = HardwareTestState::get(ctx);
    let suite = state.suite.get_untracked();
    let code = ctx.code_state.get_untracked();
    let active_cases = HardwareTestState::applicable_cases(&suite, &code);
    let recs = state.records.get_untracked();
    let thresholds = state.thresholds.get_untracked();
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
        match rec.status {
            CaseStatus::Pass => passed += 1,
            CaseStatus::Fail => failed += 1,
            CaseStatus::Skip => skipped += 1,
            CaseStatus::WaitingJudge => {
                waiting += 1;
                if c.optional {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
            CaseStatus::Running => {
                running += 1;
                if c.optional {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
            CaseStatus::Pending => {
                pending += 1;
                if c.optional {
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

    let collapsed: Vec<String> = state
        .collapsed_groups
        .get_untracked()
        .iter()
        .cloned()
        .collect();

    json!({
        "schema": suite.schema,
        "total": active_cases.len(),
        "autoTotal": active_cases.iter().filter(|c| c.mode == TestMode::Auto).count(),
        "manualTotal": active_cases.iter().filter(|c| c.mode == TestMode::Manual).count(),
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
        "thresholds": &*thresholds,
        "filter": state.filter.get_untracked(),
        "expandedId": state.expanded_id.get_untracked(),
        "cases": cases,
    })
}

pub(crate) fn handle_action(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    if spec["action"].as_str() != Some("hw_test") {
        return Err("未知工作台动作, 请检查 action 字段".into());
    }
    let state = HardwareTestState::get(ctx);
    let op = spec["op"].as_str().ok_or("hw_test 缺少 op 字段")?;
    match op {
        "start" => {
            let id = spec["id"].as_str().ok_or("hw_test start 缺少 id")?;
            state.start_case(ctx, id);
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
                "minScopeFrames" => {
                    if let Some(v) = val.as_u64() {
                        d.min_scope_frames = v;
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
