#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use other as platform;
#[cfg(windows)]
use windows as platform;

use crate::ui::{extension::CaptureTarget, state::StudioCtx};
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::element::{blocking, set_clipboard_image, set_interval};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 3600);
const MAX_PENDING_CAPTURES: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ScreenRecordingPhase {
    #[default]
    Idle,
    Recording {
        started_at: Instant,
        elapsed_secs: u64,
        path: PathBuf,
    },
    Saving,
}

impl ScreenRecordingPhase {
    pub fn is_recording(&self) -> bool {
        matches!(self, Self::Recording { .. })
    }

    pub fn is_saving(&self) -> bool {
        matches!(self, Self::Saving)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCapture {
    pub id: u64,
    pub is_video: bool,
    pub staged_path: PathBuf,
    pub file_name: String,
    pub target: Option<CaptureTarget>,
    pub archived_path: Option<PathBuf>,
}

pub(crate) struct ActiveRecording {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<Result<RecordingOutcome, String>>,
    path: PathBuf,
    file_name: String,
    target: Option<CaptureTarget>,
    started_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordingOutcome {
    pub path: PathBuf,
    pub frames: u64,
    pub duration: Duration,
}

pub fn format_elapsed(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

pub fn sanitize_prefix(project_name: Option<&str>) -> String {
    let raw = project_name.unwrap_or("").trim();
    if raw.is_empty() {
        return "ABD-FOC".to_owned();
    }
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches([' ', '.']);
    if trimmed.is_empty() {
        "ABD-FOC".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn staging_directory() -> PathBuf {
    std::env::temp_dir().join("rtstudio").join("staging")
}

fn cleanup_stale_staging(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && let Ok(modified) = meta.modified()
            && let Ok(age) = now.duration_since(modified)
            && age > STAGING_MAX_AGE
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn unique_file_in_dir(dir: &Path, prefix: &str, ext: &str) -> (PathBuf, String) {
    let clean = sanitize_prefix(Some(prefix));
    let now = chrono::Local::now();
    let stamp = now.format("%Y%m%d_%H%M%S");
    let name = format!("{clean}_{stamp}.{ext}");
    let candidate = dir.join(&name);
    if !candidate.exists() {
        return (candidate, name);
    }
    let millis = now.format("%3f");
    let name_ms = format!("{clean}_{stamp}_{millis}.{ext}");
    let with_ms = dir.join(&name_ms);
    if !with_ms.exists() {
        return (with_ms, name_ms);
    }
    for idx in 1..1000u32 {
        let numbered = format!("{clean}_{stamp}_{millis}_{idx}.{ext}");
        let path = dir.join(&numbered);
        if !path.exists() {
            return (path, numbered);
        }
    }
    (with_ms, name_ms)
}

fn unique_destination(dir: &Path, file_name: &str) -> PathBuf {
    let direct = dir.join(file_name);
    if !direct.exists() {
        return direct;
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("capture");
    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    for idx in 1..1000u32 {
        let next = if ext.is_empty() {
            dir.join(format!("{stem}_{idx}"))
        } else {
            dir.join(format!("{stem}_{idx}.{ext}"))
        };
        if !next.exists() {
            return next;
        }
    }
    direct
}

fn resolve_capture_target(ctx: &StudioCtx) -> Option<CaptureTarget> {
    if let Some(resolver) = crate::ui::extension::current().capture_target {
        return resolver(ctx);
    }
    let code = ctx.code_state.get_untracked();
    let project_dir = code["projectPath"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new)
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())?;
    let project_name = code["projectName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("ABD-FOC");
    let raw_sn = ctx.link_fast.get_untracked()["deviceSn"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let sn = rt_shared::device_sn::normalize(&raw_sn)
        .ok()
        .flatten()
        .unwrap_or(rt_shared::device_sn::UNASSIGNED)
        .to_owned();
    Some(CaptureTarget {
        dir: project_dir.join("devices").join(&sn).join("captures"),
        prefix: format!("{project_name}_{sn}"),
        label: format!("{project_name} / {sn}"),
    })
}

#[cfg(any(windows, test))]
fn encode_bgra_top_down_png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "截屏尺寸溢出".to_owned())?;
    if width == 0 || height == 0 || bgra.len() < expected {
        return Err("截屏图像数据不完整".to_owned());
    }
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for px in bgra[..expected].as_chunks::<4>().0 {
        rgb.push(px[2]);
        rgb.push(px[1]);
        rgb.push(px[0]);
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(out)
}

pub fn png_data_uri(png_bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png_bytes))
}

pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    platform::copy_file_to_clipboard(path)
}

pub fn reveal_file(path: &Path) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer");
        if path.is_dir() {
            cmd.arg(path);
        } else {
            cmd.arg(format!("/select,{}", path.display()));
        }
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if !path.is_dir() {
            cmd.arg("-R");
        }
        let _ = cmd.arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

pub fn open_file(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

pub(crate) fn capture_id_from_key(key: Option<&str>) -> Option<u64> {
    key?.strip_prefix("capture:")?.parse::<u64>().ok()
}

pub(crate) fn pending_capture(ctx: &StudioCtx, id: u64) -> Option<PendingCapture> {
    ctx.pending_captures.get().get(&id).cloned()
}

fn register_pending_capture(
    ctx: &StudioCtx,
    is_video: bool,
    staged_path: PathBuf,
    file_name: String,
    target: Option<CaptureTarget>,
) -> PendingCapture {
    let id = {
        let mut next = ctx.next_capture_id.borrow_mut();
        *next += 1;
        *next
    };
    let item = PendingCapture {
        id,
        is_video,
        staged_path,
        file_name,
        target,
        archived_path: None,
    };
    let mut map = ctx.pending_captures.get_untracked();
    map.insert(id, item.clone());
    while map.len() > MAX_PENDING_CAPTURES {
        if let Some(oldest) = map.keys().next().copied() {
            map.remove(&oldest);
        } else {
            break;
        }
    }
    ctx.pending_captures.set(map);
    item
}

pub fn confirm_archive(ctx: &StudioCtx, capture_id: u64) {
    let Some(entry) = ctx
        .pending_captures
        .get_untracked()
        .get(&capture_id)
        .cloned()
    else {
        return;
    };
    if entry.archived_path.is_some() {
        return;
    }
    let Some(target) = entry.target.clone() else {
        ctx.push_toast("warning", "当前没有可归档的数据库样品", "请先打开工程");
        return;
    };
    let staged = entry.staged_path.clone();
    let file_name = entry.file_name.clone();
    let target_dir = target.dir.clone();
    let label = target.label.clone();
    let is_video = entry.is_video;
    let task_ctx = ctx.clone();

    ctx.spawn_task(async move {
        let res = blocking(move || -> Result<PathBuf, String> {
            if !staged.is_file() {
                return Err("暂存文件已不存在, 请重新采集".to_owned());
            }
            std::fs::create_dir_all(&target_dir)
                .map_err(|e| format!("无法创建数据库截屏录屏目录: {e}"))?;
            let dest = unique_destination(&target_dir, &file_name);
            std::fs::copy(&staged, &dest).map_err(|e| format!("写入数据库样品目录失败: {e}"))?;
            Ok(dest)
        })
        .await;
        match res {
            Ok(Ok(saved)) => {
                let mut map = task_ctx.pending_captures.get_untracked();
                if let Some(item) = map.get_mut(&capture_id) {
                    item.archived_path = Some(saved.clone());
                }
                task_ctx.pending_captures.set(map);
                if let Some(hook) = crate::ui::extension::current().on_capture_saved {
                    hook(&task_ctx, &saved);
                }
                let kind = if is_video { "录屏" } else { "截屏" };
                let key = format!("capture:{capture_id}");
                task_ctx.finish_keyed_toast(
                    &key,
                    "success",
                    format!("{kind}已存入数据库 ({label})"),
                    saved.to_string_lossy().into_owned(),
                );
            }
            Ok(Err(err)) => task_ctx.push_toast("danger", "存入数据库失败", err),
            Err(_) => task_ctx.push_toast("danger", "归档任务异常退出", ""),
        }
    });
}

pub(crate) fn start_recording_ticker(ctx: &StudioCtx) {
    let ticker_ctx = ctx.clone();
    set_interval(Duration::from_millis(250), move || {
        let finished_early = ticker_ctx
            .active_recording
            .borrow()
            .as_ref()
            .is_some_and(|rec| rec.worker.is_finished());
        if finished_early {
            finish_recording(&ticker_ctx, false);
            return;
        }
        let current = ticker_ctx.screen_recording.get_untracked();
        if let ScreenRecordingPhase::Recording {
            started_at,
            elapsed_secs,
            path,
        } = current
        {
            let next_secs = started_at.elapsed().as_secs();
            if next_secs != elapsed_secs {
                ticker_ctx
                    .screen_recording
                    .set(ScreenRecordingPhase::Recording {
                        started_at,
                        elapsed_secs: next_secs,
                        path,
                    });
            }
        }
    });
}

pub fn take_screenshot(ctx: &StudioCtx) {
    let target = resolve_capture_target(ctx);
    let prefix = target
        .as_ref()
        .map(|t| t.prefix.clone())
        .unwrap_or_else(|| "ABD-FOC".to_owned());
    let stage_dir = staging_directory();
    let (staged_path, file_name) = unique_file_in_dir(&stage_dir, &prefix, "png");
    let window_id = platform::resolve_target_window();
    let task_ctx = ctx.clone();

    ctx.spawn_task(async move {
        let path_for_worker = staged_path.clone();
        let stage_dir_worker = stage_dir.clone();
        let result = blocking(move || -> Result<(PathBuf, Vec<u8>), String> {
            let png = platform::capture_window_png(window_id)?;
            std::fs::create_dir_all(&stage_dir_worker)
                .map_err(|e| format!("无法创建截屏暂存目录: {e}"))?;
            cleanup_stale_staging(&stage_dir_worker);
            std::fs::write(&path_for_worker, &png).map_err(|e| format!("保存暂存截屏失败: {e}"))?;
            Ok((path_for_worker, png))
        })
        .await;
        match result {
            Ok(Ok((saved, png))) => {
                set_clipboard_image(png_data_uri(&png));
                let item =
                    register_pending_capture(&task_ctx, false, saved, file_name, target.clone());
                let detail = match &target {
                    Some(t) => format!("确认后存入数据库: {}", t.label),
                    None => item.staged_path.to_string_lossy().into_owned(),
                };
                task_ctx.push_keyed_toast(
                    &format!("capture:{}", item.id),
                    "success",
                    "截屏已复制到剪贴板",
                    detail,
                );
            }
            Ok(Err(err)) => {
                task_ctx.push_toast("danger", "截屏失败", err);
            }
            Err(_) => {
                task_ctx.push_toast("danger", "截屏任务异常退出", "");
            }
        }
    });
}

pub fn toggle_recording(ctx: &StudioCtx) {
    match ctx.screen_recording.get_untracked() {
        ScreenRecordingPhase::Idle => start_recording(ctx),
        ScreenRecordingPhase::Recording { .. } => finish_recording(ctx, false),
        ScreenRecordingPhase::Saving => {}
    }
}

pub(crate) fn stop_recording_before_quit(ctx: &StudioCtx) -> bool {
    if ctx.active_recording.borrow().is_none() {
        return false;
    }
    finish_recording(ctx, true);
    true
}

fn start_recording(ctx: &StudioCtx) {
    if ctx.active_recording.borrow().is_some() {
        return;
    }
    let target = resolve_capture_target(ctx);
    let prefix = target
        .as_ref()
        .map(|t| t.prefix.clone())
        .unwrap_or_else(|| "ABD-FOC".to_owned());
    let stage_dir = staging_directory();
    if let Err(e) = std::fs::create_dir_all(&stage_dir) {
        ctx.push_toast("danger", "无法创建录屏暂存目录", e.to_string());
        return;
    }
    cleanup_stale_staging(&stage_dir);
    let (staged_path, file_name) =
        unique_file_in_dir(&stage_dir, &prefix, platform::recording_extension());
    let window_id = platform::resolve_target_window();
    let stop = Arc::new(AtomicBool::new(false));
    let started_at = Instant::now();

    match platform::spawn_recording(window_id, staged_path.clone(), Arc::clone(&stop)) {
        Ok(worker) => {
            *ctx.active_recording.borrow_mut() = Some(ActiveRecording {
                stop,
                worker,
                path: staged_path.clone(),
                file_name,
                target,
                started_at,
            });
            ctx.screen_recording.set(ScreenRecordingPhase::Recording {
                started_at,
                elapsed_secs: 0,
                path: staged_path,
            });
        }
        Err(err) => {
            ctx.push_toast("danger", "无法开始录屏", err);
        }
    }
}

fn finish_recording(ctx: &StudioCtx, quit_after: bool) {
    let Some(active) = ctx.active_recording.borrow_mut().take() else {
        if quit_after {
            ctx.shutdown_and_quit();
        }
        return;
    };
    active.stop.store(true, Ordering::Release);
    ctx.screen_recording.set(ScreenRecordingPhase::Saving);
    let task_ctx = ctx.clone();
    let fallback_path = active.path;
    let file_name = active.file_name;
    let target = active.target;
    let started_at = active.started_at;
    ctx.spawn_task(async move {
        let joined = blocking(move || -> Result<(RecordingOutcome, bool), String> {
            let outcome = active
                .worker
                .join()
                .map_err(|_| "录屏编码线程异常退出".to_owned())??;
            let copied = if quit_after {
                false
            } else {
                platform::copy_file_to_clipboard(&outcome.path).is_ok()
            };
            Ok((outcome, copied))
        })
        .await;
        task_ctx.screen_recording.set(ScreenRecordingPhase::Idle);
        match joined {
            Ok(Ok((outcome, copied))) => {
                if !quit_after {
                    let secs = outcome
                        .duration
                        .as_secs()
                        .max(started_at.elapsed().as_secs());
                    let item = register_pending_capture(
                        &task_ctx,
                        true,
                        outcome.path,
                        file_name,
                        target.clone(),
                    );
                    let title = if copied {
                        format!("录屏已复制到剪贴板 ({})", format_elapsed(secs))
                    } else {
                        format!("录屏已完成 ({})", format_elapsed(secs))
                    };
                    let detail = match &target {
                        Some(t) => format!("确认后存入数据库: {}", t.label),
                        None => item.staged_path.to_string_lossy().into_owned(),
                    };
                    task_ctx.push_keyed_toast(
                        &format!("capture:{}", item.id),
                        "success",
                        title,
                        detail,
                    );
                }
            }
            Ok(Err(err)) => {
                let _ = std::fs::remove_file(&fallback_path);
                if !quit_after {
                    task_ctx.push_toast("danger", "录屏失败", err);
                }
            }
            Err(_) => {
                let _ = std::fs::remove_file(&fallback_path);
                if !quit_after {
                    task_ctx.push_toast("danger", "录屏任务异常退出", "");
                }
            }
        }
        if quit_after {
            task_ctx.shutdown_and_quit();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_formatting_handles_minutes_and_hours() {
        assert_eq!(format_elapsed(0), "00:00");
        assert_eq!(format_elapsed(9), "00:09");
        assert_eq!(format_elapsed(65), "01:05");
        assert_eq!(format_elapsed(3661), "01:01:01");
    }

    #[test]
    fn capture_prefix_and_unique_destination_stay_safe() {
        assert_eq!(sanitize_prefix(None), "ABD-FOC");
        assert_eq!(sanitize_prefix(Some("   ")), "ABD-FOC");
        assert_eq!(sanitize_prefix(Some("NEO:75H/LD")), "NEO_75H_LD");

        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("shot.png");
        assert_eq!(unique_destination(dir.path(), "shot.png"), first);
        std::fs::write(&first, b"1").unwrap();
        assert_eq!(
            unique_destination(dir.path(), "shot.png"),
            dir.path().join("shot_1.png")
        );
    }

    #[test]
    fn png_encoder_converts_bgra_to_valid_opaque_rgb_png() {
        let bgra = vec![0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
        let png = encode_bgra_top_down_png(2, 2, &bgra).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let img = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (2, 2));
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(img.get_pixel(1, 0).0, [0, 255, 0]);
        assert_eq!(img.get_pixel(0, 1).0, [0, 0, 255]);
        assert_eq!(img.get_pixel(1, 1).0, [255, 255, 255]);
    }
}
