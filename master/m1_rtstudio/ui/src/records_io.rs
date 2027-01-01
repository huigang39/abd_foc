use nsh_core::{
    element::{blocking, pick_paths},
    file_dialog::OpenDialog,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub async fn pick_export_folder(
    title: &str,
    default_dir: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let mut dialog = OpenDialog::folders().title(title);
    if let Some(dir) = default_dir.filter(|p| p.is_dir()) {
        dialog = dialog.directory(dir);
    }
    pick_paths(dialog)
        .await
        .map(|paths| paths.and_then(|mut list| list.drain(..).next()))
        .map_err(|e| rt_shared::diagnostics::with_detail("未能打开目录选择对话框", e.to_string()))
}

pub fn read(
    db_path: &Path,
    model: Option<&str>,
    sn: Option<&str>,
    export: Option<(&str, i64)>,
    output_dir: Option<&Path>,
) -> Result<Value, String> {
    let (session_id, calibration_id) = match export {
        Some(("--session", id)) => (Some(id), None),
        Some(("--calibration", id)) => (None, Some(id)),
        Some((other, _)) => return Err(format!("不支持的记录导出参数: {other}")),
        None => (None, None),
    };
    rtdevice::daemon::recordings_to(
        db_path,
        model.filter(|s| !s.is_empty()),
        sn.filter(|s| !s.is_empty()),
        session_id,
        calibration_id,
        output_dir,
    )
}

pub async fn export_record_interactive(
    db_path: PathBuf,
    flag: &'static str,
    rec_id: i64,
    title: &'static str,
) -> Result<Option<Value>, String> {
    let default_dir = db_path.parent().map(Path::to_path_buf);
    let Some(out_dir) = pick_export_folder(title, default_dir.as_deref()).await? else {
        return Ok(None);
    };
    blocking(move || read(&db_path, None, None, Some((flag, rec_id)), Some(&out_dir)))
        .await
        .unwrap_or_else(|_| Err("导出任务未完成".into()))
        .map(Some)
}
