mod detail_views;
pub(crate) mod image_viewer;
pub(crate) mod store;
mod view;

use super::*;
use crate::ui::{extension::CaptureTarget, shell::capture};
use nsh_core::{
    access::file_url_path,
    element::{FileDropEvent, blocking, pick_paths, pick_save_path, set_clipboard_image},
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
    platform::clipboard::image_mime,
};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};
use store::{
    DatabaseModel, DeleteDocOutcome, ImportedModelDoc, ModelDocRecord, ModelSeed, UnitDetail,
};

pub(super) const DATABASE_WORKSPACE_ID: &str = "database";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PendingDelete {
    Model {
        model_name: String,
        is_external: bool,
        units_root: PathBuf,
        records_db_path: PathBuf,
        unit_count: usize,
        doc_count: usize,
    },
    Unit {
        model_name: String,
        sn: String,
        display_title: String,
        units_root: PathBuf,
        unit_dir: PathBuf,
        records_db_path: PathBuf,
    },
    TestReport {
        model_name: String,
        sn: String,
        unit_dir: PathBuf,
        report_path: PathBuf,
        file_name: String,
    },
    Session {
        model_name: String,
        sn: String,
        records_db_path: PathBuf,
        session_id: i64,
        started_at: String,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct DatabaseState {
    models: Signal<Rc<Vec<DatabaseModel>>>,
    loading: Signal<bool>,
    model_filter: Signal<String>,
    search: Signal<String>,
    selected_model: Signal<Option<String>>,
    selected_sn: Signal<Option<String>>,
    detail: Signal<Option<Rc<UnitDetail>>>,
    detail_loading: Signal<bool>,
    selected_report_idx: Signal<usize>,
    test_status_filter: Signal<String>,
    capture_filter: Signal<String>,
    db_subtab: Signal<String>,
    selected_log_session: Signal<Option<i64>>,
    event_errors_only: Signal<bool>,
    event_search: Signal<String>,
    selected_snapshot_idx: Signal<usize>,
    param_group: Signal<String>,
    param_search: Signal<String>,
    new_sn_draft: Signal<String>,
    busy_action: Signal<bool>,
    pending_delete: Signal<Option<PendingDelete>>,
    detail_req_seq: Signal<u64>,
    scan_req_seq: Signal<u64>,
    last_fingerprint: Signal<u64>,
    sync_status: Signal<Rc<rt_shared::cloud_sync::SyncStatus>>,
    sync_busy: Signal<bool>,
    cloud_modal_open: Signal<bool>,
    cloud_auth_mode: Signal<String>,
    cloud_url_draft: Signal<String>,
    cloud_user_draft: Signal<String>,
    cloud_pass_draft: Signal<String>,
    cloud_display_draft: Signal<String>,
    cloud_invite_draft: Signal<String>,
    cloud_error: Signal<String>,
    cloud_users: Signal<Rc<Vec<rt_shared::cloud_sync::UserSummary>>>,
}

impl DatabaseState {
    pub(crate) fn get(ctx: &StudioCtx) -> Self {
        ctx.app_owner
            .run(use_context::<Self>)
            .expect("database bound at startup")
    }

    pub(crate) fn refresh(&self, ctx: &StudioCtx) {
        let code = ctx.code_state.get_untracked();
        let seeds = store::collect_model_seeds(&code);
        let devices_dir = store::resolve_devices_dir(&code);
        let active_name = code["projectName"].as_str().unwrap_or("").to_owned();
        self.scan_with_seeds(ctx, seeds, devices_dir, active_name, false);
    }

    fn scan_with_seeds(
        &self,
        ctx: &StudioCtx,
        seeds: Vec<ModelSeed>,
        devices_dir: Option<PathBuf>,
        active_name: String,
        silent: bool,
    ) {
        let seq = self.scan_req_seq.get_untracked().wrapping_add(1);
        self.scan_req_seq.set(seq);
        if !silent {
            self.loading.set(true);
        }
        let state = *self;
        let owner = ctx.clone();
        let prev = (*self.models.get_untracked()).clone();
        let live_device_root = (ctx.link_fast.get_untracked()["connected"] == true)
            .then(|| {
                ctx.link_full.get_untracked()["deviceRoot"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(normalize_path_key)
            })
            .flatten();
        ctx.spawn_task(async move {
            let (fp, scanned) = blocking(move || {
                let fp = store::database_fingerprint(&seeds, devices_dir.as_deref());
                let scanned = store::scan_models_with_prev(&seeds, devices_dir.as_deref(), &prev);
                (fp, scanned)
            })
            .await
            .unwrap_or_default();
            if state.scan_req_seq.get_untracked() != seq {
                return;
            }
            state.last_fingerprint.set(fp);
            let current_model = state.selected_model.get_untracked();
            let next_model = current_model
                .filter(|name| scanned.iter().any(|m| &m.name == name))
                .or_else(|| {
                    live_device_root.as_deref().and_then(|root| {
                        scanned
                            .iter()
                            .find(|m| normalize_path_key(&m.units_root.to_string_lossy()) == root)
                            .map(|m| m.name.clone())
                    })
                })
                .or_else(|| {
                    scanned
                        .iter()
                        .find(|m| m.name == active_name)
                        .map(|m| m.name.clone())
                })
                .or_else(|| scanned.first().map(|m| m.name.clone()));

            let open_sn = state.selected_sn.get_untracked();
            let detail_target = next_model.as_ref().and_then(|m_name| {
                let sn = open_sn.as_ref()?;
                let model = scanned.iter().find(|m| &m.name == m_name)?;
                let unit = model.units.iter().find(|u| &u.sn == sn)?;
                Some((
                    model.records_db_path.clone(),
                    m_name.clone(),
                    unit.dir.clone(),
                    unit.sn.clone(),
                ))
            });

            if *state.models.get_untracked() != scanned {
                state.models.set(Rc::new(scanned));
            }
            if state.selected_model.get_untracked() != next_model {
                state.selected_model.set(next_model);
            }
            state.loading.set(false);
            state.refresh_sync_status(&owner);

            if let Some((db_path, m_name, dir, sn)) = detail_target {
                state.load_detail(&owner, db_path, m_name, dir, sn, silent);
            } else if open_sn.is_some() {
                state.selected_sn.set(None);
                state.detail.set(None);
            }
        });
    }

    pub fn select_model(&self, model_name: String) {
        self.selected_model.set(Some(model_name));
        self.selected_sn.set(None);
        self.detail.set(None);
        self.detail_loading.set(false);
        self.new_sn_draft.set(String::new());
    }

    pub fn back_to_model(&self) {
        self.selected_sn.set(None);
        self.detail.set(None);
        self.detail_loading.set(false);
    }

    pub fn open_unit(&self, ctx: &StudioCtx, model_name: String, sn: String) {
        let target = {
            let models = self.models.get_untracked();
            models.iter().find(|m| m.name == model_name).map(|m| {
                let dir = m
                    .units
                    .iter()
                    .find(|u| u.sn == sn)
                    .map(|u| u.dir.clone())
                    .unwrap_or_else(|| m.units_root.join(&sn));
                (m.records_db_path.clone(), dir)
            })
        };
        let Some((db_path, dir)) = target else {
            return;
        };
        self.selected_model.set(Some(model_name.clone()));
        self.selected_sn.set(Some(sn.clone()));
        self.selected_report_idx.set(0);
        self.selected_snapshot_idx.set(0);
        self.test_status_filter.set("all".into());
        self.capture_filter.set("all".into());
        self.selected_log_session.set(None);
        self.event_search.set(String::new());
        self.param_group.set("全部".into());
        self.param_search.set(String::new());
        self.load_detail(ctx, db_path, model_name, dir, sn, false);
    }

    fn load_detail(
        &self,
        ctx: &StudioCtx,
        db_path: PathBuf,
        model_name: String,
        dir: PathBuf,
        sn: String,
        silent: bool,
    ) {
        let seq = self.detail_req_seq.get_untracked().wrapping_add(1);
        self.detail_req_seq.set(seq);
        if !silent {
            self.detail_loading.set(true);
        }
        let state = *self;
        ctx.spawn_task(async move {
            let loaded =
                blocking(move || store::load_unit_detail(&db_path, &model_name, &dir, &sn))
                    .await
                    .ok();
            if state.detail_req_seq.get_untracked() != seq {
                return;
            }
            if let Some(detail) = loaded {
                if state.selected_report_idx.get_untracked() >= detail.test_reports.len() {
                    state.selected_report_idx.set(0);
                }
                if state.selected_snapshot_idx.get_untracked() >= detail.param_snapshots.len() {
                    state.selected_snapshot_idx.set(0);
                }
                if state.detail.get_untracked().as_deref() != Some(&detail) {
                    state.detail.set(Some(Rc::new(detail)));
                }
            }
            state.detail_loading.set(false);
        });
    }

    pub fn reload_current_unit(&self, ctx: &StudioCtx) {
        let Some(model_name) = self.selected_model.get_untracked() else {
            return;
        };
        let Some(sn) = self.selected_sn.get_untracked() else {
            self.refresh(ctx);
            return;
        };
        let target = self
            .detail
            .get_untracked()
            .map(|d| (d.records_db_path.clone(), d.dir.clone()))
            .or_else(|| {
                self.models
                    .get_untracked()
                    .iter()
                    .find(|m| m.name == model_name)
                    .map(|m| (m.records_db_path.clone(), m.units_root.join(&sn)))
            });
        if let Some((db_path, dir)) = target {
            self.load_detail(ctx, db_path, model_name, dir, sn, false);
        }
        self.refresh(ctx);
    }

    pub fn add_unit_from_draft(&self, ctx: &StudioCtx) {
        let raw = self.new_sn_draft.get_untracked();
        let Some(model_name) = self.selected_model.get_untracked() else {
            return;
        };
        let Some(records_db_path) = self
            .models
            .get_untracked()
            .iter()
            .find(|m| m.name == model_name)
            .map(|m| m.records_db_path.clone())
        else {
            return;
        };
        match store::register_unit(&records_db_path, &model_name, &raw) {
            Ok(sn) => {
                self.new_sn_draft.set(String::new());
                ctx.push_toast(
                    "success",
                    format!("已加入数据库编号 {sn}"),
                    format!("型号 {model_name}"),
                );
                self.refresh(ctx);
            }
            Err(err) => ctx.push_toast("warning", "新增编号失败", err),
        }
    }

    pub fn open_model_project(&self, ctx: &StudioCtx, path: PathBuf) {
        if ctx.has_unsaved_changes() {
            ctx.push_toast("warning", "请先保存当前工程", "");
            return;
        }
        ctx.call_rtcode("project.open", json!({ "path": path }), None);
    }

    pub fn import_report_dialog(
        &self,
        ctx: &StudioCtx,
        _model_name: String,
        unit_dir: PathBuf,
        _sn: String,
    ) {
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let dialog = OpenDialog::files()
                .title("导入测试报告")
                .filter(FileFilter::new("测试报告 JSON", ["json"]));
            match pick_paths(dialog).await {
                Ok(Some(files)) => {
                    let Some(src) = files.first().cloned() else {
                        return;
                    };
                    let target_dir = unit_dir.clone();
                    let res = blocking(move || store::import_test_report(&target_dir, &src))
                        .await
                        .unwrap_or_else(|_| Err("导入任务未完成".into()));
                    match res {
                        Ok(saved) => {
                            owner.push_toast(
                                "success",
                                "测试报告已导入数据库",
                                saved.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                            );
                            state.reload_current_unit(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "导入测试报告失败", err),
                    }
                }
                Ok(None) => {}
                Err(err) => owner.push_toast(
                    "danger",
                    "无法选择报告文件",
                    rt_shared::diagnostics::with_detail("未能打开文件选择对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn save_live_test_to_unit(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        unit_dir: PathBuf,
        sn: String,
    ) {
        let res = super::hardware_test::save_current_report_to_dir(ctx, &unit_dir, &sn);
        match res {
            Ok((json_p, _)) => {
                ctx.push_toast(
                    "success",
                    format!("已将当前测试数据保存到 {model_name} / {sn}"),
                    json_p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                );
                self.reload_current_unit(ctx);
            }
            Err(err) => ctx.push_toast("danger", "保存测试数据失败", err),
        }
    }

    pub fn plot_session_waveform(
        &self,
        ctx: &StudioCtx,
        records_db: PathBuf,
        sn: String,
        session_id: i64,
    ) {
        let key = format!("s{}-{session_id}", crate::ui::state::sanitize_key_part(&sn));
        if self.focus_existing_history_scope(ctx, &key) {
            return;
        }
        self.open_history_scope_task(ctx, key, move || {
            let downloaded = store::ensure_session_blocks_cached(&records_db, session_id)?;
            let decoded =
                crate::ui::state::load_session_history_scope(&records_db, &sn, session_id)?;
            Ok((decoded, downloaded))
        });
    }

    pub fn plot_calibration_waveform(
        &self,
        ctx: &StudioCtx,
        records_db: PathBuf,
        sn: String,
        calibration_id: i64,
    ) {
        let key = format!(
            "c{}-{calibration_id}",
            crate::ui::state::sanitize_key_part(&sn)
        );
        if self.focus_existing_history_scope(ctx, &key) {
            return;
        }
        self.open_history_scope_task(ctx, key, move || {
            let downloaded = store::ensure_calibration_blocks_cached(&records_db, calibration_id)?;
            let decoded =
                crate::ui::state::load_calibration_history_scope(&records_db, &sn, calibration_id)?;
            Ok((decoded, downloaded))
        });
    }

    fn focus_existing_history_scope(&self, ctx: &StudioCtx, key: &str) -> bool {
        let Some((_, base)) = ctx.scope_target() else {
            return false;
        };
        let panel_id = format!("{base}:{}{key}", crate::ui::state::HISTORY_SCOPE_PREFIX);
        if !ctx.is_history_scope_open(&panel_id) {
            return false;
        }
        ctx.media_panel.set(panel_id.clone());
        ctx.focus_or_open_dock_panel(Some(DATABASE_WORKSPACE_ID), &panel_id);
        true
    }

    fn open_history_scope_task(
        &self,
        ctx: &StudioCtx,
        key: String,
        load: impl FnOnce() -> Result<(crate::ui::state::DecodedHistoryScope, bool), String>
        + Send
        + 'static,
    ) {
        if self.busy_action.get_untracked() {
            return;
        }
        self.busy_action.set(true);
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let result = blocking(load)
                .await
                .unwrap_or_else(|_| Err("读取波形任务中断".into()));
            state.busy_action.set(false);
            match result {
                Ok((decoded, downloaded)) => {
                    if downloaded {
                        owner.push_toast("info", "已从云端拉取并缓存历史波形", "");
                        state.reload_current_unit(&owner);
                    }
                    if let Err(err) =
                        owner.open_decoded_history_scope(&key, decoded, Some(DATABASE_WORKSPACE_ID))
                    {
                        owner.push_toast("danger", "无法打开示波器面板", err);
                    }
                }
                Err(err) => owner.push_toast("danger", "加载历史波形失败", err),
            }
        });
    }

    pub fn export_record(
        &self,
        ctx: &StudioCtx,
        records_db: PathBuf,
        unit_dir: PathBuf,
        flag: &'static str,
        id: i64,
    ) {
        if self.busy_action.get_untracked() {
            return;
        }
        let state = *self;
        let owner = ctx.clone();
        let is_curve = flag == "--calibration";
        let title = if is_curve {
            "选择校准曲线导出文件夹"
        } else {
            "选择 CSV 导出文件夹"
        };
        let default_dir = if unit_dir.is_dir() {
            unit_dir
        } else {
            records_db
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or(unit_dir)
        };
        ctx.spawn_task(async move {
            let out_dir =
                match crate::connection::records::pick_export_folder(title, Some(&default_dir))
                    .await
                {
                    Ok(Some(dir)) => dir,
                    Ok(None) => return,
                    Err(err) => {
                        owner.push_toast("danger", "无法选择导出文件夹", err);
                        return;
                    }
                };
            if state.busy_action.get_untracked() {
                return;
            }
            state.busy_action.set(true);
            let result = blocking(move || {
                if flag == "--calibration" {
                    let _ = store::ensure_calibration_blocks_cached(&records_db, id)?;
                } else {
                    let _ = store::ensure_session_blocks_cached(&records_db, id)?;
                }
                crate::connection::records::read(
                    &records_db,
                    None,
                    None,
                    Some((flag, id)),
                    Some(&out_dir),
                )
            })
            .await
            .unwrap_or_else(|_| Err("导出任务未完成".into()));
            state.busy_action.set(false);
            match result {
                Ok(doc) => owner.push_toast(
                    "success",
                    "已导出设备记录",
                    doc["exportedPath"].as_str().unwrap_or(""),
                ),
                Err(err) => owner.push_toast("danger", "导出设备记录失败", err),
            }
        });
    }

    pub fn import_capture_dialog(
        &self,
        ctx: &StudioCtx,
        _model_name: String,
        unit_dir: PathBuf,
        _sn: String,
    ) {
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let dialog = OpenDialog::files()
                .title("导入截屏或录屏到样品")
                .filter(FileFilter::new(
                    "图片与视频",
                    ["png", "jpg", "jpeg", "webp", "bmp", "mp4", "mov", "webm"],
                ));
            match pick_paths(dialog).await {
                Ok(Some(files)) => {
                    let Some(src) = files.first().cloned() else {
                        return;
                    };
                    let target_dir = unit_dir.clone();
                    let res = blocking(move || store::import_capture(&target_dir, &src))
                        .await
                        .unwrap_or_else(|_| Err("导入任务未完成".into()));
                    match res {
                        Ok(saved) => {
                            owner.push_toast(
                                "success",
                                "媒体文件已存入数据库样品",
                                saved.to_string_lossy().into_owned(),
                            );
                            state.reload_current_unit(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "导入媒体失败", err),
                    }
                }
                Ok(None) => {}
                Err(err) => owner.push_toast(
                    "danger",
                    "无法选择媒体文件",
                    rt_shared::diagnostics::with_detail("未能打开文件选择对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn delete_capture_file(
        &self,
        ctx: &StudioCtx,
        _model_name: String,
        unit_dir: PathBuf,
        _sn: String,
        path: PathBuf,
    ) {
        match store::delete_capture(&unit_dir, &path) {
            Ok(()) => {
                ctx.push_toast(
                    "info",
                    "已删除样品媒体文件",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                );
                self.reload_current_unit(ctx);
            }
            Err(err) => ctx.push_toast("danger", "删除媒体文件失败", err),
        }
    }

    pub fn copy_capture(&self, ctx: &StudioCtx, path: PathBuf, is_video: bool) {
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            if is_video {
                let target = path.clone();
                let res = blocking(move || capture::copy_file_to_clipboard(&target)).await;
                match res {
                    Ok(Ok(())) => owner.push_toast("success", "录屏文件已复制到剪贴板", ""),
                    Ok(Err(err)) => owner.push_toast("warning", "复制录屏失败", err),
                    Err(_) => {}
                }
            } else {
                let target = path.clone();
                let res = blocking(move || {
                    std::fs::read(&target).map_err(|e| {
                        rt_shared::diagnostics::with_detail("无法读取图片文件", e.to_string())
                    })
                })
                .await;
                match res {
                    Ok(Ok(bytes)) => {
                        set_clipboard_image(image_data_uri(&bytes));
                        owner.push_toast("success", "截屏图片已复制到剪贴板", "");
                    }
                    Ok(Err(err)) => owner.push_toast("danger", "读取图片失败", err),
                    Err(_) => {}
                }
            }
        });
    }

    pub fn preview_screenshot(&self, path: PathBuf, title: String) {
        image_viewer::open_image_preview_window(path, title);
    }

    fn open_model_doc(&self, ctx: &StudioCtx, db_path: PathBuf, doc: ModelDocRecord) {
        let state = *self;
        let owner = ctx.clone();
        let is_image = doc.is_previewable_image();
        let was_cached = doc.blob_cached;
        let title = doc.file_name.clone();
        let sha256 = doc.sha256.clone();
        let file_name = doc.file_name;
        ctx.spawn_task(async move {
            let res = blocking(move || store::materialize_model_doc(&db_path, &sha256, &file_name))
                .await
                .unwrap_or_else(|_| Err("读取资料任务未完成".into()));
            match res {
                Ok(path) => {
                    if !was_cached {
                        state.refresh(&owner);
                    }
                    if is_image {
                        image_viewer::open_image_preview_window(path, title);
                    } else {
                        capture::open_file(&path);
                    }
                }
                Err(err) => owner.push_toast("danger", "打开资料失败", err),
            }
        });
    }

    fn export_model_doc_dialog(&self, ctx: &StudioCtx, db_path: PathBuf, doc: ModelDocRecord) {
        let state = *self;
        let owner = ctx.clone();
        let was_cached = doc.blob_cached;
        let file_name = doc.file_name;
        let sha256 = doc.sha256;
        ctx.spawn_task(async move {
            let dialog = SaveDialog::new()
                .title("导出型号资料")
                .file_name(file_name.clone());
            match pick_save_path(dialog).await {
                Ok(Some(dest)) => {
                    let target = dest.clone();
                    let res = blocking(move || store::export_model_doc(&db_path, &sha256, &target))
                        .await
                        .unwrap_or_else(|_| Err("导出资料任务未完成".into()));
                    match res {
                        Ok(()) => {
                            if !was_cached {
                                state.refresh(&owner);
                            }
                            owner.push_toast("success", "资料已导出", dest.display().to_string());
                        }
                        Err(err) => owner.push_toast("danger", "导出资料失败", err),
                    }
                }
                Ok(None) => {}
                Err(err) => owner.push_toast(
                    "danger",
                    "无法选择保存路径",
                    rt_shared::diagnostics::with_detail("未能打开文件保存对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn current_db_path(&self, ctx: &StudioCtx) -> Option<PathBuf> {
        if let Some(m) = self.models.get_untracked().first() {
            return Some(m.records_db_path.clone());
        }
        let code = ctx.code_state.get_untracked();
        store::resolve_records_db_from_code_state(&code)
    }

    pub fn refresh_sync_status(&self, ctx: &StudioCtx) {
        let Some(db_path) = self.current_db_path(ctx) else {
            return;
        };
        let state = *self;
        ctx.spawn_task(async move {
            if let Ok(Ok(st)) = blocking(move || rt_shared::cloud_sync::sync_status(&db_path)).await
            {
                state.sync_status.set(Rc::new(st));
            }
        });
    }

    pub fn open_cloud_modal(&self, ctx: &StudioCtx) {
        self.cloud_error.set(String::new());
        let st = self.sync_status.get_untracked();
        if self.cloud_url_draft.get_untracked().trim().is_empty() {
            if !st.server_url.is_empty() {
                self.cloud_url_draft.set(st.server_url.clone());
            } else {
                self.cloud_url_draft.set("http://127.0.0.1:8787".into());
            }
        }
        self.cloud_modal_open.set(true);
        self.refresh_sync_status(ctx);
        if st.logged_in
            && let Some(db_path) = self.current_db_path(ctx)
        {
            let state = *self;
            ctx.spawn_task(async move {
                let res = blocking(move || {
                    let cfg = rt_shared::cloud_sync::load_config(&db_path)?;
                    rt_shared::cloud_sync::fetch_users(&cfg)
                })
                .await;
                if let Ok(Ok(list)) = res {
                    state.cloud_users.set(Rc::new(list.users));
                }
            });
        }
    }

    pub fn close_cloud_modal(&self) {
        self.cloud_modal_open.set(false);
        self.cloud_pass_draft.set(String::new());
        self.cloud_error.set(String::new());
    }

    pub fn cloud_submit_auth(&self, ctx: &StudioCtx) {
        if self.sync_busy.get_untracked() {
            return;
        }
        let Some(db_path) = self.current_db_path(ctx) else {
            self.cloud_error.set("未定位到本地数据库路径".into());
            return;
        };
        let mode = self.cloud_auth_mode.get_untracked();
        let url = self.cloud_url_draft.get_untracked().trim().to_owned();
        let username = self.cloud_user_draft.get_untracked().trim().to_owned();
        let password = self.cloud_pass_draft.get_untracked();
        let display_name = self.cloud_display_draft.get_untracked().trim().to_owned();
        let invite_code = self.cloud_invite_draft.get_untracked().trim().to_owned();
        if url.is_empty() || username.is_empty() || password.is_empty() {
            self.cloud_error
                .set("请填写服务器地址, 用户名与密码".into());
            return;
        }
        self.sync_busy.set(true);
        self.cloud_error.set(String::new());
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || {
                if mode == "register" {
                    rt_shared::cloud_sync::register_account(
                        &db_path,
                        &url,
                        &username,
                        &password,
                        (!display_name.is_empty()).then_some(display_name.as_str()),
                        (!invite_code.is_empty()).then_some(invite_code.as_str()),
                        true,
                    )
                } else {
                    rt_shared::cloud_sync::login_account(&db_path, &url, &username, &password, true)
                }
            })
            .await
            .unwrap_or_else(|_| Err("账户请求中断".into()));
            state.sync_busy.set(false);
            match res {
                Ok(cfg) => {
                    state.cloud_pass_draft.set(String::new());
                    state.cloud_error.set(String::new());
                    owner.push_toast(
                        "success",
                        format!("已登录云端账户 @{}", cfg.username),
                        cfg.server_url,
                    );
                    state.refresh_sync_status(&owner);
                    state.cloud_sync_now(&owner);
                }
                Err(err) => {
                    state.cloud_error.set(err);
                }
            }
        });
    }

    pub fn cloud_logout(&self, ctx: &StudioCtx) {
        if self.sync_busy.get_untracked() {
            return;
        }
        let Some(db_path) = self.current_db_path(ctx) else {
            return;
        };
        self.sync_busy.set(true);
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || rt_shared::cloud_sync::logout_account(&db_path))
                .await
                .unwrap_or_else(|_| Err("退出登录失败".into()));
            state.sync_busy.set(false);
            match res {
                Ok(_) => {
                    state.cloud_users.set(Rc::new(Vec::new()));
                    owner.push_toast("info", "已退出云端账户", "");
                    state.refresh_sync_status(&owner);
                }
                Err(err) => state.cloud_error.set(err),
            }
        });
    }

    pub fn cloud_sync_now(&self, ctx: &StudioCtx) {
        if self.sync_busy.get_untracked() {
            return;
        }
        let Some(db_path) = self.current_db_path(ctx) else {
            ctx.push_toast("warning", "未找到本地数据库路径", "");
            return;
        };
        self.sync_busy.set(true);
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || {
                let cfg = rt_shared::cloud_sync::load_config(&db_path)?;
                let report = rt_shared::cloud_sync::sync_now(&db_path, &cfg)?;
                let status = rt_shared::cloud_sync::sync_status(&db_path)?;
                let users = rt_shared::cloud_sync::fetch_users(&cfg)
                    .map(|r| r.users)
                    .unwrap_or_default();
                Ok::<_, String>((report, status, users))
            })
            .await
            .unwrap_or_else(|_| Err("云端同步任务中断".into()));
            state.sync_busy.set(false);
            match res {
                Ok((rep, st, users)) => {
                    state.sync_status.set(Rc::new(st));
                    if !users.is_empty() {
                        state.cloud_users.set(Rc::new(users));
                    }
                    let pushed = rep.pushed_units
                        + rep.pushed_docs
                        + rep.pushed_sessions
                        + rep.uploaded_blobs
                        + rep.uploaded_block_bundles;
                    let pulled = rep.pulled_units + rep.pulled_docs + rep.pulled_sessions;
                    owner.push_toast(
                        "success",
                        "云端同步完成",
                        format!(
                            "上传 {pushed} 项 · 拉取 {pulled} 项 · {} ms",
                            rep.elapsed_ms
                        ),
                    );
                    state.refresh(&owner);
                }
                Err(err) => {
                    state.cloud_error.set(err.clone());
                    owner.push_toast("danger", "云端同步失败", err);
                }
            }
        });
    }

    pub fn upload_model_docs_dialog(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        docs_db_path: PathBuf,
    ) {
        let state = *self;
        let owner = ctx.clone();
        ctx.spawn_task(async move {
            let dialog = OpenDialog::files()
                .multiple(true)
                .title(format!("上传资料到 {model_name}"));
            match pick_paths(dialog).await {
                Ok(Some(files)) if !files.is_empty() => {
                    state.import_model_doc_paths(&owner, model_name, docs_db_path, files);
                }
                Ok(_) => {}
                Err(err) => owner.push_toast(
                    "danger",
                    "无法选择资料文件",
                    rt_shared::diagnostics::with_detail("未能打开文件选择对话框", err.to_string()),
                ),
            }
        });
    }

    pub fn drop_model_docs(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        docs_db_path: PathBuf,
        event: &FileDropEvent,
    ) {
        if !event.uris.is_empty() {
            let paths: Vec<PathBuf> = event
                .uris
                .iter()
                .filter_map(|uri| file_url_path(uri))
                .collect();
            if paths.is_empty() {
                ctx.push_toast("warning", "未能上传资料", "请拖入本机文件");
                return;
            }
            self.import_model_doc_paths(ctx, model_name, docs_db_path, paths);
            return;
        }
        if !event.files.is_empty() {
            let incoming: Vec<(String, Vec<u8>)> = event
                .files
                .iter()
                .map(|f| (f.name.clone(), f.data.bytes().to_vec()))
                .collect();
            self.import_model_doc_blobs(ctx, model_name, docs_db_path, incoming);
            return;
        }
        ctx.push_toast("warning", "未能上传资料", "请拖入本机文件");
    }

    fn import_model_doc_paths(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        docs_db_path: PathBuf,
        paths: Vec<PathBuf>,
    ) {
        let state = *self;
        let owner = ctx.clone();
        let target_model = model_name.clone();
        ctx.spawn_task(async move {
            let result = blocking(move || {
                let mut saved = Vec::new();
                let mut errors = Vec::new();
                for src in paths {
                    match store::import_model_doc(&docs_db_path, &target_model, &src) {
                        Ok(item) => saved.push(item),
                        Err(err) => errors.push(err),
                    }
                }
                (saved, errors)
            })
            .await
            .unwrap_or_else(|_| (Vec::new(), vec!["上传任务未完成".into()]));
            state.finish_doc_import(&owner, &model_name, result.0, result.1);
        });
    }

    fn import_model_doc_blobs(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        docs_db_path: PathBuf,
        blobs: Vec<(String, Vec<u8>)>,
    ) {
        let state = *self;
        let owner = ctx.clone();
        let target_model = model_name.clone();
        ctx.spawn_task(async move {
            let result = blocking(move || {
                let mut saved = Vec::new();
                let mut errors = Vec::new();
                for (name, bytes) in blobs {
                    match store::import_model_doc_bytes(&docs_db_path, &target_model, &name, &bytes)
                    {
                        Ok(item) => saved.push(item),
                        Err(err) => errors.push(err),
                    }
                }
                (saved, errors)
            })
            .await
            .unwrap_or_else(|_| (Vec::new(), vec!["上传任务未完成".into()]));
            state.finish_doc_import(&owner, &model_name, result.0, result.1);
        });
    }

    fn finish_doc_import(
        &self,
        ctx: &StudioCtx,
        model_name: &str,
        saved: Vec<ImportedModelDoc>,
        errors: Vec<String>,
    ) {
        let reused = saved.iter().filter(|d| d.shared_reused).count();
        let uploaded = saved.len().saturating_sub(reused);
        match (uploaded, reused, errors.len()) {
            (0, 0, 0) => {}
            (0, 0, _) => ctx.push_toast("warning", "上传资料失败", errors[0].clone()),
            (1, 0, 0) => {
                ctx.push_toast(
                    "success",
                    "资料已上传",
                    format!("{model_name} · {}", saved[0].file_name),
                );
                self.refresh(ctx);
            }
            (0, 1, 0) => {
                ctx.push_toast(
                    "success",
                    "已引用已有资料",
                    format!("{model_name} · {}", saved[0].file_name),
                );
                self.refresh(ctx);
            }
            (u, 0, 0) => {
                ctx.push_toast(
                    "success",
                    format!("已上传 {u} 份资料"),
                    format!("型号 {model_name}"),
                );
                self.refresh(ctx);
            }
            (0, r, 0) => {
                ctx.push_toast(
                    "success",
                    format!("已引用 {r} 份已有资料"),
                    format!("型号 {model_name}"),
                );
                self.refresh(ctx);
            }
            (u, r, 0) => {
                ctx.push_toast(
                    "success",
                    format!("已上传 {u} 份, 引用 {r} 份已有资料"),
                    format!("型号 {model_name}"),
                );
                self.refresh(ctx);
            }
            (u, r, e) => {
                ctx.push_toast(
                    "warning",
                    format!("已处理 {} 份资料, {e} 项跳过", u + r),
                    errors[0].clone(),
                );
                self.refresh(ctx);
            }
        }
    }

    pub fn delete_model_doc_file(
        &self,
        ctx: &StudioCtx,
        docs_db_path: PathBuf,
        model_name: String,
        file_name: String,
    ) {
        match store::delete_model_doc(&docs_db_path, &model_name, &file_name) {
            Ok(DeleteDocOutcome::DeletedFile) => {
                ctx.push_toast("info", "已删除资料文件", file_name);
                self.refresh(ctx);
            }
            Ok(DeleteDocOutcome::RemovedReference) => {
                ctx.push_toast("info", "已取消引用资料", file_name);
                self.refresh(ctx);
            }
            Err(err) => ctx.push_toast("danger", "删除资料文件失败", err),
        }
    }

    pub(super) fn is_model_live_connected(
        &self,
        ctx: &StudioCtx,
        model_name: &str,
        units_root: &Path,
        is_external: bool,
    ) -> bool {
        let fast = ctx.link_fast.get_untracked();
        if fast["connected"] != true {
            return false;
        }
        let root_key = normalize_path_key(&units_root.to_string_lossy());
        let full = ctx.link_full.get_untracked();
        if let Some(dev_root) = full["deviceRoot"].as_str().filter(|s| !s.is_empty())
            && normalize_path_key(dev_root) == root_key
        {
            return true;
        }
        if let Some(sess_dir) = fast["sessionDir"].as_str().filter(|s| !s.is_empty()) {
            let sess_key = normalize_path_key(sess_dir);
            let prefix = format!("{root_key}/");
            if sess_key == root_key || sess_key.starts_with(&prefix) {
                return true;
            }
        }
        if !is_external {
            let code = ctx.code_state.get_untracked();
            let has_path = code["projectPath"].as_str().is_some_and(|s| !s.is_empty());
            if has_path
                && code["projectName"].as_str() == Some(model_name)
                && full["deviceProjectBound"] != false
            {
                return true;
            }
        }
        false
    }

    pub(super) fn is_unit_live_connected(
        &self,
        ctx: &StudioCtx,
        model_name: &str,
        sn: &str,
        is_unassigned: bool,
        unit_dir: &Path,
        is_external: bool,
    ) -> bool {
        let fast = ctx.link_fast.get_untracked();
        if fast["connected"] != true {
            return false;
        }
        if let Some(sess_dir) = fast["sessionDir"].as_str().filter(|s| !s.is_empty()) {
            return normalize_path_key(sess_dir) == normalize_path_key(&unit_dir.to_string_lossy());
        }
        if !is_external {
            let code = ctx.code_state.get_untracked();
            let is_active = code["projectPath"].as_str().is_some_and(|s| !s.is_empty())
                && code["projectName"].as_str() == Some(model_name);
            if is_active {
                let live_sn = fast["deviceSn"].as_str().unwrap_or("");
                return (is_unassigned && live_sn.is_empty()) || (!is_unassigned && live_sn == sn);
            }
        }
        false
    }

    pub(super) fn request_delete_model(&self, ctx: &StudioCtx, model_name: String) {
        let Some(model) = self
            .models
            .get_untracked()
            .iter()
            .find(|m| m.name == model_name)
            .cloned()
        else {
            return;
        };
        if !model.is_external && model.units.is_empty() && model.docs.is_empty() {
            return;
        }
        if self.is_model_live_connected(ctx, &model.name, &model.units_root, model.is_external) {
            ctx.push_toast(
                "warning",
                "当前设备正在连接此型号",
                "请先断开设备连接后再删除记录",
            );
            return;
        }
        self.pending_delete.set(Some(PendingDelete::Model {
            model_name: model.name,
            is_external: model.is_external,
            units_root: model.units_root,
            records_db_path: model.records_db_path,
            unit_count: model.units.len(),
            doc_count: model.docs.len(),
        }));
    }

    pub(super) fn request_delete_unit(&self, ctx: &StudioCtx, model_name: String, sn: String) {
        let models = self.models.get_untracked();
        let Some(model) = models.iter().find(|m| m.name == model_name) else {
            return;
        };
        let unit_opt = model.units.iter().find(|u| u.sn == sn);
        let detail_opt = self
            .detail
            .get_untracked()
            .filter(|d| d.model_name == model_name && d.sn == sn);
        let is_unassigned = unit_opt
            .map(|u| u.is_unassigned)
            .or_else(|| detail_opt.as_ref().map(|d| d.is_unassigned))
            .unwrap_or_else(|| sn == rt_shared::device_sn::UNASSIGNED);
        let unit_dir = unit_opt
            .map(|u| u.dir.clone())
            .or_else(|| detail_opt.as_ref().map(|d| d.dir.clone()))
            .unwrap_or_else(|| model.units_root.join(&sn));
        let label = unit_opt
            .and_then(|u| u.label.clone())
            .or_else(|| detail_opt.as_ref().and_then(|d| d.label.clone()));
        let mcu_uid = unit_opt
            .and_then(|u| u.mcu_uid.clone())
            .or_else(|| detail_opt.as_ref().and_then(|d| d.mcu_uid.clone()));
        if self.is_unit_live_connected(
            ctx,
            &model.name,
            &sn,
            is_unassigned,
            &unit_dir,
            model.is_external,
        ) {
            ctx.push_toast(
                "warning",
                "当前样品正在连接记录中",
                "请先断开设备连接后再删除该样品",
            );
            return;
        }
        let display_title =
            rt_shared::device_sn::format_sample_title(&sn, label.as_deref(), mcu_uid.as_deref());
        self.pending_delete.set(Some(PendingDelete::Unit {
            model_name: model.name.clone(),
            sn,
            display_title,
            units_root: model.units_root.clone(),
            unit_dir,
            records_db_path: model.records_db_path.clone(),
        }));
    }

    pub(super) fn request_delete_test_report(
        &self,
        model_name: String,
        sn: String,
        unit_dir: PathBuf,
        report_path: PathBuf,
        file_name: String,
    ) {
        self.pending_delete.set(Some(PendingDelete::TestReport {
            model_name,
            sn,
            unit_dir,
            report_path,
            file_name,
        }));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn request_delete_session(
        &self,
        ctx: &StudioCtx,
        model_name: String,
        sn: String,
        unit_dir: PathBuf,
        records_db_path: PathBuf,
        session_id: i64,
        started_at: String,
        ended_at: Option<String>,
    ) {
        let resolved_ended = ended_at.or_else(|| {
            self.detail.get_untracked().and_then(|d| {
                d.sessions
                    .iter()
                    .find(|s| s.id == session_id)
                    .and_then(|s| s.ended_at.clone())
            })
        });
        if resolved_ended.is_none() {
            let is_external = self
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model_name)
                .is_some_and(|m| m.is_external);
            let is_unassigned = sn == rt_shared::device_sn::UNASSIGNED;
            if self.is_unit_live_connected(
                ctx,
                &model_name,
                &sn,
                is_unassigned,
                &unit_dir,
                is_external,
            ) {
                ctx.push_toast(
                    "warning",
                    "当前会话正在记录中",
                    "请先断开设备连接后再删除该会话",
                );
                return;
            }
        }
        self.pending_delete.set(Some(PendingDelete::Session {
            model_name,
            sn,
            records_db_path,
            session_id,
            started_at,
        }));
    }

    pub(super) fn cancel_pending_delete(&self) {
        self.pending_delete.set(None);
    }

    pub(super) fn confirm_pending_delete(&self, ctx: &StudioCtx) {
        let Some(target) = self.pending_delete.get_untracked() else {
            return;
        };
        if self.busy_action.get_untracked() {
            return;
        }
        match &target {
            PendingDelete::Model {
                model_name,
                is_external,
                units_root,
                ..
            } => {
                if self.is_model_live_connected(ctx, model_name, units_root, *is_external) {
                    self.pending_delete.set(None);
                    ctx.push_toast(
                        "warning",
                        "当前设备正在连接此型号",
                        "请先断开设备连接后再删除记录",
                    );
                    return;
                }
            }
            PendingDelete::Unit {
                model_name,
                sn,
                unit_dir,
                ..
            } => {
                let is_external = self
                    .models
                    .get_untracked()
                    .iter()
                    .find(|m| m.name == *model_name)
                    .is_some_and(|m| m.is_external);
                let is_unassigned = sn == rt_shared::device_sn::UNASSIGNED;
                if self.is_unit_live_connected(
                    ctx,
                    model_name,
                    sn,
                    is_unassigned,
                    unit_dir,
                    is_external,
                ) {
                    self.pending_delete.set(None);
                    ctx.push_toast(
                        "warning",
                        "当前样品正在连接记录中",
                        "请先断开设备连接后再删除该样品",
                    );
                    return;
                }
            }
            PendingDelete::TestReport { .. } | PendingDelete::Session { .. } => {}
        }

        self.pending_delete.set(None);
        self.busy_action.set(true);
        let state = *self;
        let owner = ctx.clone();

        ctx.spawn_task(async move {
            match target {
                PendingDelete::Model {
                    model_name,
                    is_external,
                    units_root,
                    records_db_path,
                    ..
                } => {
                    let m_name = model_name.clone();
                    let res = blocking(move || {
                        store::delete_model_records(
                            &records_db_path,
                            &m_name,
                            &units_root,
                            is_external,
                        )
                    })
                    .await
                    .unwrap_or_else(|_| Err("删除型号记录任务中断".into()));
                    state.busy_action.set(false);
                    match res {
                        Ok(()) => {
                            if state.selected_model.get_untracked().as_deref()
                                == Some(model_name.as_str())
                            {
                                state.back_to_model();
                                if is_external {
                                    state.selected_model.set(None);
                                }
                            }
                            owner.push_toast(
                                "info",
                                if is_external {
                                    "已删除非工程型号记录"
                                } else {
                                    "已清空型号数据库记录"
                                },
                                model_name,
                            );
                            state.refresh(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "删除型号记录失败", err),
                    }
                }
                PendingDelete::Unit {
                    model_name,
                    sn,
                    display_title,
                    units_root,
                    unit_dir,
                    records_db_path,
                } => {
                    let m_name = model_name.clone();
                    let sn_cp = sn.clone();
                    let res = blocking(move || {
                        store::delete_unit(
                            &records_db_path,
                            &m_name,
                            &sn_cp,
                            &units_root,
                            &unit_dir,
                        )
                    })
                    .await
                    .unwrap_or_else(|_| Err("删除样品任务中断".into()));
                    state.busy_action.set(false);
                    match res {
                        Ok(()) => {
                            if state.selected_model.get_untracked().as_deref()
                                == Some(model_name.as_str())
                                && state.selected_sn.get_untracked().as_deref() == Some(sn.as_str())
                            {
                                state.back_to_model();
                            }
                            owner.push_toast(
                                "info",
                                "已删除样品记录",
                                format!("{model_name} / {display_title}"),
                            );
                            state.refresh(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "删除样品失败", err),
                    }
                }
                PendingDelete::TestReport {
                    unit_dir,
                    report_path,
                    file_name,
                    ..
                } => {
                    let res = blocking(move || store::delete_test_report(&unit_dir, &report_path))
                        .await
                        .unwrap_or_else(|_| Err("删除测试报告任务中断".into()));
                    state.busy_action.set(false);
                    match res {
                        Ok(()) => {
                            owner.push_toast("info", "已删除测试报告", file_name);
                            state.reload_current_unit(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "删除测试报告失败", err),
                    }
                }
                PendingDelete::Session {
                    records_db_path,
                    session_id,
                    ..
                } => {
                    let res = blocking(move || store::delete_session(&records_db_path, session_id))
                        .await
                        .unwrap_or_else(|_| Err("删除会话任务中断".into()));
                    state.busy_action.set(false);
                    match res {
                        Ok(()) => {
                            if state.selected_log_session.get_untracked() == Some(session_id) {
                                state.selected_log_session.set(None);
                            }
                            owner.push_toast(
                                "info",
                                "已删除会话记录",
                                format!("会话 #{session_id}"),
                            );
                            state.reload_current_unit(&owner);
                        }
                        Err(err) => owner.push_toast("danger", "删除会话记录失败", err),
                    }
                }
            }
        });
    }
}

pub(super) fn normalize_path_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches(r"\\?\").replace('\\', "/");
    let stripped = trimmed.trim_end_matches('/');
    #[cfg(windows)]
    {
        stripped.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        stripped.to_owned()
    }
}

pub(super) fn capture_target(ctx: &StudioCtx) -> Option<CaptureTarget> {
    if ctx.active_workspace.get_untracked() == DATABASE_WORKSPACE_ID {
        let state = DatabaseState::get(ctx);
        if let (Some(model), Some(sn)) = (
            state.selected_model.get_untracked(),
            state.selected_sn.get_untracked(),
        ) {
            let unit_meta = state
                .detail
                .get_untracked()
                .filter(|d| d.model_name == model && d.sn == sn)
                .map(|d| (d.dir.clone(), d.label.clone(), d.mcu_uid.clone()))
                .or_else(|| {
                    state
                        .models
                        .get_untracked()
                        .iter()
                        .find(|m| m.name == model)
                        .map(|m| {
                            let unit = m.units.iter().find(|u| u.sn == sn);
                            (
                                unit.map(|u| u.dir.clone())
                                    .unwrap_or_else(|| m.units_root.join(&sn)),
                                unit.and_then(|u| u.label.clone()),
                                unit.and_then(|u| u.mcu_uid.clone()),
                            )
                        })
                });
            if let Some((dir, label, mcu_uid)) = unit_meta {
                let sn_label = rt_shared::device_sn::format_sample_title(
                    &sn,
                    label.as_deref(),
                    mcu_uid.as_deref(),
                );
                return Some(CaptureTarget {
                    dir: dir.join(store::CAPTURES_DIR),
                    prefix: format!("{model}_{sn}"),
                    label: format!("{model} / {sn_label}"),
                });
            }
        }
    }

    let code = ctx.code_state.get_untracked();
    let fast = ctx.link_fast.get_untracked();
    let full = ctx.link_full.get_untracked();
    let raw_sn = fast["deviceSn"].as_str().unwrap_or("").to_owned();
    let sn = rt_shared::device_sn::normalize(&raw_sn)
        .ok()
        .flatten()
        .unwrap_or(rt_shared::device_sn::UNASSIGNED)
        .to_owned();
    let sn_label = rt_shared::device_sn::format_sample_title(
        &sn,
        fast["deviceLabel"].as_str(),
        fast["mcuUid"].as_str(),
    );
    let connected = fast["connected"] == true;
    let project_bound = full["deviceProjectBound"] != false;
    if connected && let Some(session_dir) = fast["sessionDir"].as_str().filter(|s| !s.is_empty()) {
        let target = if !project_bound {
            full["deviceTargetName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("外部设备")
        } else {
            code["projectName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("ABD-FOC")
        };
        return Some(CaptureTarget {
            dir: PathBuf::from(session_dir).join(store::CAPTURES_DIR),
            prefix: format!("{target}_{sn}"),
            label: format!("{target} / {sn_label}"),
        });
    }
    if !project_bound
        && let Some(device_root) = full["deviceRoot"].as_str().filter(|s| !s.is_empty())
    {
        let target = full["deviceTargetName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("外部设备");
        return Some(CaptureTarget {
            dir: PathBuf::from(device_root)
                .join(&sn)
                .join(store::CAPTURES_DIR),
            prefix: format!("{target}_{sn}"),
            label: format!("{target} / {sn_label}"),
        });
    }
    if let Some(project_dir) = code["projectPath"]
        .as_str()
        .filter(|s| !s.is_empty())
        .and_then(|p| Path::new(p).parent())
        .map(Path::to_path_buf)
    {
        let project = code["projectName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("ABD-FOC");
        return Some(CaptureTarget {
            dir: project_dir
                .join("devices")
                .join(&sn)
                .join(store::CAPTURES_DIR),
            prefix: format!("{project}_{sn}"),
            label: format!("{project} / {sn_label}"),
        });
    }
    let device_root = full["deviceRoot"].as_str().filter(|s| !s.is_empty())?;
    let project = code["projectName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("New FOC");
    Some(CaptureTarget {
        dir: PathBuf::from(device_root)
            .join(&sn)
            .join(store::CAPTURES_DIR),
        prefix: format!("{project}_{sn}"),
        label: format!("{project} / {sn_label}"),
    })
}

pub(super) fn on_capture_saved(ctx: &StudioCtx, _path: &Path) {
    let state = DatabaseState::get(ctx);
    state.reload_current_unit(ctx);
}

pub(super) fn image_data_uri(bytes: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mime = image_mime(bytes).unwrap_or("image/png");
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

pub(crate) fn bind(ctx: &StudioCtx) {
    let state = ctx.app_owner.run(|| {
        let state = DatabaseState {
            models: signal(Rc::new(Vec::new())),
            loading: signal(false),
            model_filter: signal("all".into()),
            search: signal(String::new()),
            selected_model: signal(None),
            selected_sn: signal(None),
            detail: signal(None),
            detail_loading: signal(false),
            selected_report_idx: signal(0),
            test_status_filter: signal("all".into()),
            capture_filter: signal("all".into()),
            db_subtab: signal("tests".into()),
            selected_log_session: signal(None),
            event_errors_only: signal(false),
            event_search: signal(String::new()),
            selected_snapshot_idx: signal(0),
            param_group: signal("全部".into()),
            param_search: signal(String::new()),
            new_sn_draft: signal(String::new()),
            busy_action: signal(false),
            pending_delete: signal(None),
            detail_req_seq: signal(0),
            scan_req_seq: signal(0),
            last_fingerprint: signal(0),
            sync_status: signal(Rc::new(rt_shared::cloud_sync::SyncStatus::default())),
            sync_busy: signal(false),
            cloud_modal_open: signal(false),
            cloud_auth_mode: signal("login".into()),
            cloud_url_draft: signal(String::new()),
            cloud_user_draft: signal(String::new()),
            cloud_pass_draft: signal(String::new()),
            cloud_display_draft: signal(String::new()),
            cloud_invite_draft: signal(String::new()),
            cloud_error: signal(String::new()),
            cloud_users: signal(Rc::new(Vec::new())),
        };
        provide_context(state);
        state
    });

    let ws_sig = ctx.active_workspace;
    let code_sig = ctx.code_state;
    let database_db_path = ctx.database_db_path;
    let owner = ctx.clone();
    let trigger = computed(move || {
        let active = ws_sig.get() == DATABASE_WORKSPACE_ID;
        let code = code_sig.get();
        let seeds = store::collect_model_seeds(&code);
        let devices_dir = store::resolve_devices_dir(&code);
        let active_name = code["projectName"].as_str().unwrap_or("").to_owned();
        (active, seeds, devices_dir, active_name)
    });
    ctx.app_owner.run(|| {
        effect(move || {
            let (active, seeds, devices_dir, active_name) = trigger.get();
            if active && (!seeds.is_empty() || devices_dir.is_some()) {
                state.scan_with_seeds(&owner, seeds, devices_dir, active_name, false);
            }
        });
        let db_path_memo = computed(move || {
            let path = state
                .detail
                .get()
                .map(|d| d.records_db_path.clone())
                .or_else(|| {
                    let models = state.models.get();
                    let selected = state.selected_model.get();
                    selected
                        .as_deref()
                        .and_then(|name| models.iter().find(|m| m.name == name))
                        .or_else(|| models.first())
                        .map(|m| m.records_db_path.clone())
                })
                .or_else(|| store::resolve_records_db_from_code_state(&code_sig.get()));
            path.map(|p| {
                p.display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
                    .to_owned()
            })
            .unwrap_or_default()
        });
        effect(move || {
            let next = db_path_memo.get();
            if database_db_path.get_untracked() != next {
                database_db_path.set(next);
            }
        });
    });

    let poll_ctx = ctx.clone();
    ctx.spawn_task(async move {
        loop {
            nsh_core::element::timer(std::time::Duration::from_secs(2)).await;
            if poll_ctx.active_workspace.get_untracked() != DATABASE_WORKSPACE_ID {
                continue;
            }
            if state.loading.get_untracked() || state.detail_loading.get_untracked() {
                continue;
            }
            let code = poll_ctx.code_state.get_untracked();
            let seeds = store::collect_model_seeds(&code);
            let devices_dir = store::resolve_devices_dir(&code);
            if seeds.is_empty() && devices_dir.is_none() {
                continue;
            }
            let active_name = code["projectName"].as_str().unwrap_or("").to_owned();
            let seeds_fp = seeds.clone();
            let devices_fp = devices_dir.clone();
            let Ok(fp) =
                blocking(move || store::database_fingerprint(&seeds_fp, devices_fp.as_deref()))
                    .await
            else {
                continue;
            };
            if fp != state.last_fingerprint.get_untracked() {
                state.last_fingerprint.set(fp);
                state.scan_with_seeds(&poll_ctx, seeds, devices_dir, active_name, true);
            }
        }
    });
}

pub(crate) fn render(ctx: &StudioCtx, _spec: &Value) -> AnyElement {
    view::render(ctx, DatabaseState::get(ctx))
}

pub(crate) fn snapshot(ctx: &StudioCtx) -> Value {
    let state = DatabaseState::get(ctx);
    let models = state.models.get_untracked();
    let total_units: usize = models.iter().map(|m| m.units.len()).sum();
    let assigned_units: usize = models.iter().map(DatabaseModel::assigned_unit_count).sum();
    let model_summaries: Vec<Value> = models
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "isExternal": m.is_external,
                "mcu": m.mcu,
                "torqueSensor": m.torque_sensor,
                "docCount": m.docs.len(),
                "docs": m.docs.iter().map(|d| json!({
                    "fileName": d.file_name,
                    "ext": d.ext,
                    "bytes": d.bytes,
                    "formattedTime": d.formatted_time,
                    "sharedRefCount": d.shared_ref_count,
                })).collect::<Vec<_>>(),
                "unitCount": m.units.len(),
                "assignedUnitCount": m.assigned_unit_count(),
                "units": m.units.iter().map(|u| json!({
                    "sn": u.sn,
                    "isUnassigned": u.is_unassigned,
                    "sessions": u.session_count,
                    "events": u.event_count,
                    "paramSnapshots": u.param_snapshot_count,
                    "calibrations": u.calibration_count,
                    "scopeSamples": u.scope_sample_count,
                    "testReports": u.test_report_count,
                    "screenshots": u.screenshot_count,
                    "recordings": u.recording_count,
                    "latestTestVerdict": u.latest_test_verdict,
                })).collect::<Vec<_>>()
            })
        })
        .collect();
    let detail_summary = state.detail.get_untracked().map(|d| {
        json!({
            "model": d.model_name,
            "sn": d.sn,
            "testReports": d.test_reports.len(),
            "captures": d.captures.len(),
            "calibrations": d.calibrations.len(),
            "backups": d.backups.len(),
            "sessions": d.total_sessions,
            "events": d.total_events,
            "errorEvents": d.total_error_events,
            "paramSnapshots": d.total_param_snapshots,
            "scopeBlocks": d.total_scope_blocks,
            "scopeSamples": d.total_scope_samples,
        })
    });
    json!({
        "loading": state.loading.get_untracked(),
        "detailLoading": state.detail_loading.get_untracked(),
        "modelCount": models.len(),
        "unitCount": total_units,
        "assignedUnitCount": assigned_units,
        "filter": state.model_filter.get_untracked(),
        "search": state.search.get_untracked(),
        "selectedModel": state.selected_model.get_untracked(),
        "selectedSn": state.selected_sn.get_untracked(),
        "detailTab": "database",
        "dbSubtab": state.db_subtab.get_untracked(),
        "detail": detail_summary,
        "models": model_summaries,
    })
}

pub(crate) fn handle_action(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    let state = DatabaseState::get(ctx);
    let op = spec["op"].as_str().ok_or("database 缺少 op 字段")?;
    match op {
        "refresh" => state.refresh(ctx),
        "select_model" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database select_model 缺少 model")?
                .to_owned();
            state.select_model(model);
        }
        "open_unit" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database open_unit 缺少 model")?
                .to_owned();
            let sn = spec["sn"]
                .as_str()
                .ok_or("database open_unit 缺少 sn")?
                .to_owned();
            state.open_unit(ctx, model, sn);
        }
        "back" => state.back_to_model(),
        "tab" | "db_tab" => {
            let raw = spec["tab"].as_str().unwrap_or("tests");
            if raw != "database" {
                let tab = match raw {
                    "sessions" | "events" => "logs",
                    other => other,
                };
                state.db_subtab.set(tab.to_owned());
            }
        }
        "filter" => {
            let filter = spec["filter"].as_str().unwrap_or("all").to_owned();
            state.model_filter.set(filter);
        }
        "search" => {
            let q = spec["query"].as_str().unwrap_or("").to_owned();
            state.search.set(q);
        }
        "add_unit" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database add_unit 缺少 model")?
                .to_owned();
            let sn = spec["sn"].as_str().ok_or("database add_unit 缺少 sn")?;
            state.selected_model.set(Some(model));
            state.new_sn_draft.set(sn.to_owned());
            state.add_unit_from_draft(ctx);
        }
        "import_doc" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database import_doc 缺少 model")?
                .to_owned();
            let path = spec["path"]
                .as_str()
                .ok_or("database import_doc 缺少 path")?;
            let records_db_path = state
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model)
                .map(|m| m.records_db_path.clone())
                .ok_or("未找到指定型号")?;
            store::import_model_doc(&records_db_path, &model, Path::new(path))?;
            state.refresh(ctx);
        }
        "delete_doc" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database delete_doc 缺少 model")?
                .to_owned();
            let file_name = spec["fileName"]
                .as_str()
                .ok_or("database delete_doc 缺少 fileName")?;
            let records_db_path = state
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model)
                .map(|m| m.records_db_path.clone())
                .ok_or("未找到指定型号")?;
            store::delete_model_doc(&records_db_path, &model, file_name)?;
            state.refresh(ctx);
        }
        "delete_unit" => {
            let model_name = spec["model"]
                .as_str()
                .ok_or("database delete_unit 缺少 model")?
                .to_owned();
            let sn = spec["sn"]
                .as_str()
                .ok_or("database delete_unit 缺少 sn")?
                .to_owned();
            let (records_db_path, units_root, unit_dir, is_external, is_unassigned) = state
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model_name)
                .map(|m| {
                    let unit = m.units.iter().find(|u| u.sn == sn);
                    let dir = unit
                        .map(|u| u.dir.clone())
                        .unwrap_or_else(|| m.units_root.join(&sn));
                    let unassigned = unit
                        .map(|u| u.is_unassigned)
                        .unwrap_or_else(|| sn == rt_shared::device_sn::UNASSIGNED);
                    (
                        m.records_db_path.clone(),
                        m.units_root.clone(),
                        dir,
                        m.is_external,
                        unassigned,
                    )
                })
                .ok_or("未找到指定型号")?;
            if state.is_unit_live_connected(
                ctx,
                &model_name,
                &sn,
                is_unassigned,
                &unit_dir,
                is_external,
            ) {
                return Err("当前样品正在连接记录中, 请先断开设备连接".into());
            }
            store::delete_unit(&records_db_path, &model_name, &sn, &units_root, &unit_dir)?;
            if state.selected_model.get_untracked().as_deref() == Some(model_name.as_str())
                && state.selected_sn.get_untracked().as_deref() == Some(sn.as_str())
            {
                state.back_to_model();
            }
            state.refresh(ctx);
        }
        "delete_model" => {
            let model_name = spec["model"]
                .as_str()
                .ok_or("database delete_model 缺少 model")?
                .to_owned();
            let (records_db_path, units_root, is_external) = state
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model_name)
                .map(|m| {
                    (
                        m.records_db_path.clone(),
                        m.units_root.clone(),
                        m.is_external,
                    )
                })
                .ok_or("未找到指定型号")?;
            if state.is_model_live_connected(ctx, &model_name, &units_root, is_external) {
                return Err("当前设备正在连接此型号, 请先断开设备连接".into());
            }
            store::delete_model_records(&records_db_path, &model_name, &units_root, is_external)?;
            if state.selected_model.get_untracked().as_deref() == Some(model_name.as_str()) {
                state.back_to_model();
                if is_external {
                    state.selected_model.set(None);
                }
            }
            state.refresh(ctx);
        }
        "delete_session" => {
            let session_id = spec["sessionId"]
                .as_i64()
                .ok_or("database delete_session 缺少 sessionId")?;
            let db_path = state
                .current_db_path(ctx)
                .ok_or("未找到设备记录数据库路径")?;
            store::delete_session(&db_path, session_id)?;
            if state.selected_log_session.get_untracked() == Some(session_id) {
                state.selected_log_session.set(None);
            }
            state.reload_current_unit(ctx);
        }
        "export_doc" => {
            let model = spec["model"]
                .as_str()
                .ok_or("database export_doc 缺少 model")?
                .to_owned();
            let file_name = spec["fileName"]
                .as_str()
                .ok_or("database export_doc 缺少 fileName")?;
            let dest = spec["path"]
                .as_str()
                .ok_or("database export_doc 缺少 path")?;
            let (records_db_path, sha256) = state
                .models
                .get_untracked()
                .iter()
                .find(|m| m.name == model)
                .and_then(|m| {
                    m.docs
                        .iter()
                        .find(|d| d.file_name == file_name)
                        .map(|d| (m.records_db_path.clone(), d.sha256.clone()))
                })
                .ok_or("未找到指定资料")?;
            store::export_model_doc(&records_db_path, &sha256, Path::new(dest))?;
        }
        other => return Err(format!("未知 database 操作: {other}")),
    }
    Ok(json!({ "database": snapshot(ctx) }))
}
