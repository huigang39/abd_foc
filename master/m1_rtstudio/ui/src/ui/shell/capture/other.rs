use super::RecordingOutcome;
use std::{
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(super) fn recording_extension() -> &'static str {
    if cfg!(target_os = "macos") {
        "mov"
    } else {
        "mp4"
    }
}

pub(super) fn copy_file_to_clipboard(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "set the clipboard to POSIX file \"{}\"",
            path.to_string_lossy()
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
        );
        let status = Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| format!("无法写入剪贴板: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("剪贴板写入命令失败".to_owned())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("当前系统暂不支持直接复制视频文件到剪贴板".to_owned())
    }
}

pub(super) fn resolve_target_window() -> Option<usize> {
    None
}

pub(super) fn capture_window_png(_preferred_window: Option<usize>) -> Result<Vec<u8>, String> {
    let tmp = tempfile::Builder::new()
        .suffix(".png")
        .tempfile()
        .map_err(|e| format!("无法创建临时截屏文件: {e}"))?;
    let path = tmp.path().to_path_buf();

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("screencapture")
            .args(["-x", "-t", "png"])
            .arg(&path)
            .status()
            .map_err(|e| format!("无法调用系统截屏工具: {e}"))?;
        if !status.success() {
            return Err("系统截屏命令返回失败".to_owned());
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let tools: &[(&str, &[&str])] =
            &[("grim", &[]), ("scrot", &[]), ("gnome-screenshot", &["-f"])];
        let mut succeeded = false;
        for (bin, args) in tools {
            if let Ok(status) = Command::new(bin).args(*args).arg(&path).status()
                && status.success()
            {
                succeeded = true;
                break;
            }
        }
        if !succeeded {
            return Err("未找到可用的系统截屏工具 (grim / scrot / gnome-screenshot)".to_owned());
        }
    }

    std::fs::read(&path).map_err(|e| format!("读取截屏图像失败: {e}"))
}

pub(super) fn spawn_recording(
    _preferred_window: Option<usize>,
    output_path: PathBuf,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<Result<RecordingOutcome, String>>, String> {
    #[cfg(target_os = "macos")]
    {
        let mut child = Command::new("screencapture")
            .args(["-x", "-v"])
            .arg(&output_path)
            .spawn()
            .map_err(|e| format!("无法启动系统录屏: {e}"))?;
        let started = Instant::now();
        thread::Builder::new()
            .name("rtstudio-screen-recorder".to_owned())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    if let Ok(Some(_)) = child.try_wait() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                let _ = Command::new("kill")
                    .args(["-INT", &child.id().to_string()])
                    .status();
                let _ = child.wait();
                if output_path.exists() {
                    Ok(RecordingOutcome {
                        path: output_path,
                        frames: 0,
                        duration: started.elapsed(),
                    })
                } else {
                    Err("未生成录屏文件".to_owned())
                }
            })
            .map_err(|e| format!("无法启动录屏线程: {e}"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (output_path, stop);
        Err("当前系统暂不支持内置录屏".to_owned())
    }
}
