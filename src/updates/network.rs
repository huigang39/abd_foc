use super::manifest::{self, Artifact, CURRENT_VERSION, MAX_MANIFEST_BYTES, Release};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(5)))
        .build()
        .into()
}

pub fn check(source: &str) -> Result<Option<Release>, String> {
    let source = manifest::validate_url(source)?;
    check_with(
        &agent(Duration::from_secs(30)),
        source.as_str(),
        CURRENT_VERSION,
    )
}

pub(super) fn check_with(
    agent: &ureq::Agent,
    source: &str,
    current: &str,
) -> Result<Option<Release>, String> {
    let mut response = agent
        .get(source)
        .header("User-Agent", concat!("ABD-FOC/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .call()
        .map_err(|e| format!("无法连接更新服务：{e}"))?;
    if response.status().as_u16() == 404 {
        return Err("更新源尚未发布版本信息，或更新地址已失效。".into());
    }
    if !response.status().is_success() {
        return Err(format!("更新服务返回 HTTP {}。", response.status()));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取更新信息失败：{e}"))?;
    manifest::parse(&bytes, current)
}

pub fn verify(path: &Path, artifact: &Artifact) -> Result<(), String> {
    artifact.validate()?;
    let mut file = File::open(path).map_err(|e| format!("无法打开更新安装包：{e}"))?;
    if file.metadata().map_err(|e| e.to_string())?.len() != artifact.size {
        return Err("更新安装包不完整，请重新下载。".into());
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if format!("{:x}", hasher.finalize()) != artifact.sha256.to_ascii_lowercase() {
        return Err("更新安装包校验失败，请重新下载。".into());
    }
    Ok(())
}

pub fn download(
    release: &Release,
    directory: &Path,
    cancelled: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<PathBuf, String> {
    download_with(
        &agent(Duration::from_secs(30 * 60)),
        release,
        directory,
        cancelled,
        progress,
    )
}

pub(super) fn download_with(
    agent: &ureq::Agent,
    release: &Release,
    directory: &Path,
    cancelled: &AtomicBool,
    progress: impl FnMut(u64),
) -> Result<PathBuf, String> {
    release.artifact.validate()?;
    let destination = directory.join(format!("{}-setup.exe", release.artifact.sha256));
    if verify(&destination, &release.artifact).is_ok() {
        return Ok(destination);
    }
    let mut response = agent
        .get(&release.artifact.url)
        .header("User-Agent", concat!("ABD-FOC/", env!("CARGO_PKG_VERSION")))
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|e| format!("下载更新失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("下载服务返回 HTTP {}。", response.status()));
    }
    if let Some(length) = response.headers().get("Content-Length") {
        let length = length.to_str().ok().and_then(|s| s.parse::<u64>().ok());
        if length != Some(release.artifact.size) {
            return Err("服务器返回的安装包大小与更新信息不一致。".into());
        }
    }
    receive(
        response.body_mut().as_reader(),
        &release.artifact,
        &destination,
        cancelled,
        progress,
    )
}

pub(super) fn receive(
    mut reader: impl Read,
    artifact: &Artifact,
    destination: &Path,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<PathBuf, String> {
    artifact.validate()?;
    let directory = destination.parent().ok_or("更新缓存目录无效。")?;
    fs::create_dir_all(directory).map_err(|e| format!("无法创建更新缓存：{e}"))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let partial = directory.join(format!("download-{}-{nonce}.part", std::process::id()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&partial)
            .map_err(|e| format!("无法保存更新安装包：{e}"))?;
        let mut hasher = Sha256::new();
        let mut count = 0_u64;
        let mut buffer = [0; 64 * 1024];
        let mut last_progress = Instant::now();
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err("下载已取消。".into());
            }
            let n = reader
                .read(&mut buffer)
                .map_err(|e| format!("下载中断：{e}"))?;
            if n == 0 {
                break;
            }
            count += n as u64;
            if count > artifact.size {
                return Err("下载内容超过声明的安装包大小。".into());
            }
            file.write_all(&buffer[..n])
                .map_err(|e| format!("保存更新安装包失败：{e}"))?;
            hasher.update(&buffer[..n]);
            if last_progress.elapsed() >= Duration::from_millis(100) {
                progress(count);
                last_progress = Instant::now();
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err("下载已取消。".into());
        }
        if count != artifact.size {
            return Err("更新安装包不完整，请重新下载。".into());
        }
        if format!("{:x}", hasher.finalize()) != artifact.sha256.to_ascii_lowercase() {
            return Err("更新安装包校验失败，请重新下载。".into());
        }
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&partial, destination).map_err(|e| format!("保存已校验安装包失败：{e}"))?;
        progress(count);
        Ok(destination.to_path_buf())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}
