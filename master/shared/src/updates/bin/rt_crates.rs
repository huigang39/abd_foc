use rt_shared::terminal::{
    self,
    format::{Palette, render_generic, render_kv, render_table, section_title},
    is_zh, tr, tr_format,
};
use semver::Version;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PUBLIC_TARGETS: &[&str] = &["rtlink", "rtscope", "rtstudio"];
const MAX_CRATE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Clone, Debug)]
struct IndexSummary {
    highest_any: Option<Version>,
    highest_active: Option<Version>,
    latest_shared_req: Option<String>,
}

fn schema() -> Value {
    json!({
        "tool": "rt-crates",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr(
            "Stage, incrementally verify, publish to crates.io, and install latest rtlink, rtscope, and rtstudio",
            "暂存独立发布包, 增量编译校验, 发布至 crates.io 并下载安装最新版 rtlink, rtscope 与 rtstudio"
        ),
        "globalFlags": [
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en, env: RT_CRATES_LANG)", "命令行显示语言 (默认: en, 环境变量: RT_CRATES_LANG)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write output to UTF-8 file (.json selects JSON)", "将输出结果写入 UTF-8 文件 (.json 后缀自动输出 JSON)")},
            {"flag": "--quiet", "description": tr("Suppress progress logs on stderr", "静默模式, 不输出 stderr 进度日志")}
        ],
        "commands": [
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")
            },
            {
                "name": "push",
                "args": ["[rtlink] [rtscope] [rtstudio]", "[--dry-run]", "[--version <X.Y.Z>]", "[--skip-verify]"],
                "description": tr("Stage standalone crates (without private rtcode), compile-verify, and publish to crates.io", "自动暂存独立发布包 (剥离私有 rtcode 源码), 增量编译校验后按拓扑顺序发布至 crates.io")
            },
            {
                "name": "pull",
                "args": ["[rtlink] [rtscope] [rtstudio]", "[--version <X.Y.Z>]", "[--clean]"],
                "description": tr("Query crates.io sparse index and install the latest published binaries into ~/.cargo/bin", "直连 crates.io 稀疏索引查询最新版本, 复用编译缓存快速下载安装至 ~/.cargo/bin")
            },
            {
                "name": "sync",
                "args": ["[rtlink] [rtscope] [rtstudio]", "[--dry-run]", "[--version <X.Y.Z>]", "[--clean]"],
                "description": tr("Compile & publish latest packages to crates.io, then immediately install them locally", "一键编译上传最新版本至 crates.io, 等待索引生效后自动下载更新本机全局命令")
            }
        ],
        "examples": [
            "cargo cli-push --dry-run",
            "cargo cli-push",
            "cargo cli-push rtlink rtscope",
            "cargo cli-pull",
            "cargo cli-pull rtlink rtscope",
            "cargo cli-sync"
        ]
    })
}

fn repo_root() -> Result<PathBuf, String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest.join("../..").canonicalize().map_err(|e| {
        tr_format!(
            "Failed to locate workspace root: {}",
            "无法定位仓库根目录: {}",
            e
        )
    })
}

fn cargo_bin() -> String {
    env::var("CARGO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "cargo".to_owned())
}

fn cargo_home_dir() -> PathBuf {
    if let Some(dir) = env::var_os("CARGO_HOME") {
        return PathBuf::from(dir);
    }
    if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        return PathBuf::from(home).join(".cargo");
    }
    env::temp_dir().join("rt-cargo-home")
}

fn stage_root() -> PathBuf {
    cargo_home_dir()
        .join("target-cache")
        .join("rt-crates-stage")
}

fn install_target_cache() -> PathBuf {
    cargo_home_dir().join("target-cache").join("rt-cli-install")
}

fn build_http_agent() -> ureq::Agent {
    rt_shared::cloud_sync::client::ensure_tls_provider();
    let cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(20)))
        .build();
    ureq::Agent::new_with_config(cfg)
}

fn sparse_index_url(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match lower.len() {
        1 => format!("https://index.crates.io/1/{lower}"),
        2 => format!("https://index.crates.io/2/{lower}"),
        3 => format!("https://index.crates.io/3/{}/{lower}", &lower[..1]),
        _ => format!(
            "https://index.crates.io/{}/{}/{lower}",
            &lower[..2],
            &lower[2..4]
        ),
    }
}

fn query_sparse_index(agent: &ureq::Agent, name: &str) -> Result<IndexSummary, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let url = format!("{}?_={nonce}", sparse_index_url(name));
    let mut resp = match agent
        .get(&url)
        .header("Cache-Control", "no-cache, no-store, max-age=0")
        .header("Pragma", "no-cache")
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404 | 410)) => {
            return Ok(IndexSummary {
                highest_any: None,
                highest_active: None,
                latest_shared_req: None,
            });
        }
        Err(e) => {
            return Err(tr_format!(
                "Failed to query crates.io sparse index ({}): {}",
                "查询 crates.io 稀疏索引失败 ({}): {}",
                name,
                e
            ));
        }
    };
    let body = resp.body_mut().read_to_string().map_err(|e| {
        tr_format!(
            "Failed to read crates.io index response ({}): {}",
            "读取 crates.io 索引响应失败 ({}): {}",
            name,
            e
        )
    })?;

    let mut highest_any: Option<Version> = None;
    let mut highest_active: Option<Version> = None;
    let mut latest_shared_req: Option<String> = None;

    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let doc: Value = serde_json::from_str(line).map_err(|e| {
            tr_format!(
                "Failed to parse crates.io index entry ({}): {}",
                "解析 crates.io 索引行失败 ({}): {}",
                name,
                e
            )
        })?;
        let Some(vers_str) = doc["vers"].as_str() else {
            continue;
        };
        let Ok(ver) = Version::parse(vers_str) else {
            continue;
        };
        let yanked = doc["yanked"].as_bool().unwrap_or(false);
        if highest_any.as_ref().is_none_or(|cur| &ver > cur) {
            highest_any = Some(ver.clone());
        }
        if !yanked && highest_active.as_ref().is_none_or(|cur| &ver > cur) {
            highest_active = Some(ver);
            latest_shared_req = doc["deps"]
                .as_array()
                .and_then(|deps| {
                    deps.iter().find(|d| {
                        d["package"]
                            .as_str()
                            .or_else(|| d["name"].as_str())
                            .is_some_and(|n| n == "rt-shared")
                    })
                })
                .and_then(|d| d["req"].as_str())
                .map(str::to_owned);
        }
    }

    Ok(IndexSummary {
        highest_any,
        highest_active,
        latest_shared_req,
    })
}

fn wait_until_indexed(
    agent: &ureq::Agent,
    name: &str,
    expected: &Version,
    timeout: Duration,
) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if let Ok(summary) = query_sparse_index(agent, name)
            && summary
                .highest_active
                .as_ref()
                .is_some_and(|v| v >= expected)
        {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            return Err(tr_format!(
                "Timed out waiting for crates.io index propagation ({} v{}, waited {}s)",
                "等待 crates.io 索引同步超时 ({} v{}, 已等待 {}s)",
                name,
                expected,
                timeout.as_secs()
            ));
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn read_local_manifest_version(manifest_path: &Path) -> Result<Version, String> {
    let text = fs::read_to_string(manifest_path).map_err(|e| {
        tr_format!(
            "Failed to read {}: {}",
            "读取 {} 失败: {}",
            manifest_path.display(),
            e
        )
    })?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let raw = rest.trim().trim_matches('"');
                return Version::parse(raw).map_err(|e| {
                    tr_format!(
                        "Failed to parse version '{}' in {}: {}",
                        "解析 {} 版本号 '{}' 失败: {}",
                        if is_zh() {
                            manifest_path.display().to_string()
                        } else {
                            raw.to_owned()
                        },
                        if is_zh() {
                            raw.to_owned()
                        } else {
                            manifest_path.display().to_string()
                        },
                        e
                    )
                });
            }
        }
    }
    Err(tr_format!(
        "Missing package.version in {}",
        "未在 {} 中找到 package.version",
        manifest_path.display()
    ))
}

fn next_publish_version(
    name: &str,
    local_ver: &Version,
    index: &IndexSummary,
    explicit: Option<&Version>,
) -> Result<Version, String> {
    if let Some(forced) = explicit {
        if let Some(high) = &index.highest_any
            && forced <= high
        {
            return Err(tr_format!(
                "Requested version v{} for {} must be greater than existing crates.io version v{}",
                "{} 指定版本 v{} 必须高于 crates.io 已有最高版本 v{}",
                if is_zh() {
                    name.to_owned()
                } else {
                    forced.to_string()
                },
                if is_zh() {
                    forced.to_string()
                } else {
                    name.to_owned()
                },
                high
            ));
        }
        return Ok(forced.clone());
    }
    match &index.highest_any {
        Some(high) => {
            if local_ver > high {
                Ok(local_ver.clone())
            } else {
                Ok(Version::new(high.major, high.minor, high.patch + 1))
            }
        }
        None => Ok(local_ver.clone()),
    }
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(existing) = fs::read(path)
        && existing == bytes
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            tr_format!(
                "Failed to create directory {}: {}",
                "创建目录 {} 失败: {}",
                parent.display(),
                e
            )
        })?;
    }
    fs::write(path, bytes).map_err(|e| {
        tr_format!(
            "Failed to write file {}: {}",
            "写入文件 {} 失败: {}",
            path.display(),
            e
        )
    })
}

fn collect_tree_files(
    src_root: &Path,
    dst_root: &Path,
    filter: &dyn Fn(&Path) -> bool,
    planned: &mut BTreeMap<PathBuf, Vec<u8>>,
) -> Result<(), String> {
    if !src_root.exists() {
        return Err(tr_format!(
            "Source directory does not exist: {}",
            "源目录不存在: {}",
            src_root.display()
        ));
    }
    let mut stack = vec![src_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| {
            tr_format!(
                "Failed to read directory {}: {}",
                "读取目录 {} 失败: {}",
                dir.display(),
                e
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let rel = path
                .strip_prefix(src_root)
                .map_err(|e| e.to_string())?
                .to_path_buf();
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                if filter(&rel) {
                    stack.push(path);
                }
            } else if filter(&rel) {
                let bytes = fs::read(&path).map_err(|e| {
                    tr_format!(
                        "Failed to read file {}: {}",
                        "读取文件 {} 失败: {}",
                        path.display(),
                        e
                    )
                })?;
                planned.insert(dst_root.join(rel), bytes);
            }
        }
    }
    Ok(())
}

fn apply_staged_package(pkg_dir: &Path, files: &BTreeMap<PathBuf, Vec<u8>>) -> Result<(), String> {
    fs::create_dir_all(pkg_dir).map_err(|e| {
        tr_format!(
            "Failed to create staged directory {}: {}",
            "创建暂存包目录 {} 失败: {}",
            pkg_dir.display(),
            e
        )
    })?;
    for (path, bytes) in files {
        write_if_changed(path, bytes)?;
    }
    prune_extra_files(pkg_dir, files)
}

fn prune_extra_files(dir: &Path, keep: &BTreeMap<PathBuf, Vec<u8>>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            prune_extra_files(&path, keep)?;
            if fs::read_dir(&path)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false)
            {
                let _ = fs::remove_dir(&path);
            }
        } else if !keep.contains_key(&path) {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

fn replace_exact(
    files: &mut BTreeMap<PathBuf, Vec<u8>>,
    file_path: &Path,
    needle: &str,
    replacement: &str,
) -> Result<(), String> {
    let raw = files.get(file_path).ok_or_else(|| {
        tr_format!(
            "Missing staged file: {}",
            "暂存文件缺失: {}",
            file_path.display()
        )
    })?;
    let text = String::from_utf8(raw.clone()).map_err(|e| {
        tr_format!(
            "UTF-8 decode failed ({}): {}",
            "UTF-8 解码失败 ({}): {}",
            file_path.display(),
            e
        )
    })?;
    if !text.contains(needle) {
        return Err(tr_format!(
            "Staged rewrite pattern not found in {}: {}",
            "暂存重写未匹配到预期片段 ({}): {}",
            file_path.display(),
            needle
        ));
    }
    let updated = text.replace(needle, replacement);
    files.insert(file_path.to_path_buf(), updated.into_bytes());
    Ok(())
}

fn stage_rt_shared(repo: &Path, pkg_dir: &Path, version: &Version) -> Result<(), String> {
    let mut files = BTreeMap::new();
    collect_tree_files(
        &repo.join("master/shared/src"),
        &pkg_dir.join("src"),
        &|rel| {
            let s = rel.to_string_lossy().replace('\\', "/");
            !s.starts_with("updates/bin")
        },
        &mut files,
    )?;

    let cargo_toml = format!(
        r#"[package]
name = "rt-shared"
version = "{version}"
edition = "2024"
license = "MIT OR Apache-2.0"
repository = "https://github.com/huigang39/abd_foc"
description = "Shared runtime primitives, terminal UI, shared-memory IPC, and signal math for rtlink, rtscope, and rtstudio"
keywords = ["embedded", "oscilloscope", "ethercat", "jlink", "ipc"]
categories = ["embedded", "command-line-utilities"]

[features]
tui = ["dep:ratatui", "dep:crossterm"]
sound = ["dep:midly", "dep:symphonia"]
updates = ["dep:base64", "dep:ring", "dep:roxmltree", "dep:semver", "dep:sha2", "dep:tempfile", "dep:zip"]
cloud-sync = ["dep:rusqlite", "dep:rustls", "dep:sha2", "dep:tempfile", "dep:ureq", "dep:uuid"]

[dependencies]
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
ratatui = {{ version = "0.30", default-features = false, features = ["crossterm_0_28"], optional = true }}
crossterm = {{ version = "0.28", optional = true }}
midly = {{ version = "0.5.3", default-features = false, features = ["std", "strict"], optional = true }}
symphonia = {{ version = "0.5.5", default-features = false, features = ["mp3", "wav", "pcm", "flac", "ogg", "vorbis"], optional = true }}
base64 = {{ version = "0.22", optional = true }}
ring = {{ version = "0.17.14", optional = true }}
roxmltree = {{ version = "0.20", optional = true }}
rusqlite = {{ version = "0.43", features = ["bundled"], optional = true }}
rustls = {{ version = "0.23", default-features = false, features = ["ring", "std", "tls12"], optional = true }}
semver = {{ version = "1", features = ["serde"], optional = true }}
sha2 = {{ version = "0.10", optional = true }}
tempfile = {{ version = "3", optional = true }}
ureq = {{ version = "3", default-features = false, features = ["json", "gzip", "rustls-no-provider", "rustls-webpki-roots"], optional = true }}
uuid = {{ version = "1", features = ["v4", "v7"], optional = true }}
zip = {{ version = "4.6", default-features = false, features = ["deflate-flate2-zlib-rs"], optional = true }}
"#
    );
    files.insert(pkg_dir.join("Cargo.toml"), cargo_toml.into_bytes());
    apply_staged_package(pkg_dir, &files)
}

fn stage_rtscope(
    repo: &Path,
    pkg_dir: &Path,
    version: &Version,
    shared_ver: &Version,
) -> Result<(), String> {
    let mut files = BTreeMap::new();
    collect_tree_files(
        &repo.join("master/m4_rtscope/src"),
        &pkg_dir.join("src"),
        &|_| true,
        &mut files,
    )?;

    let cargo_toml = format!(
        r#"[package]
name = "rtscope"
version = "{version}"
edition = "2024"
license = "MIT OR Apache-2.0"
repository = "https://github.com/huigang39/abd_foc"
description = "Real-time Desktop GUI (rtstudio), Daemon, and Terminal TUI oscilloscope, FFT spectrum analyzer, calibration curve fitter, and headless multi-panel SVG/PNG plotter CLI"
keywords = ["waveform", "fft", "bode", "plot", "cli"]
categories = ["command-line-utilities", "science", "visualization"]

[features]
default = ["workbench"]
workbench = ["rt-shared/updates"]

[dependencies]
rt-shared = {{ path = "../rt-shared", version = "={shared_ver}", features = ["tui"] }}
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
resvg = "0.45.1"
ratatui = {{ version = "0.30", default-features = false, features = ["crossterm_0_28"] }}
crossterm = "0.28"
"#
    );
    files.insert(pkg_dir.join("Cargo.toml"), cargo_toml.into_bytes());
    apply_staged_package(pkg_dir, &files)
}

fn stage_rtlink(
    repo: &Path,
    pkg_dir: &Path,
    version: &Version,
    shared_ver: &Version,
) -> Result<(), String> {
    let mut files = BTreeMap::new();
    let src_base = repo.join("master/m3_rtlink");
    files.insert(
        pkg_dir.join("build.rs"),
        fs::read(src_base.join("build.rs")).map_err(|e| e.to_string())?,
    );
    collect_tree_files(
        &src_base.join("native"),
        &pkg_dir.join("native"),
        &|_| true,
        &mut files,
    )?;
    collect_tree_files(
        &src_base.join("vendor"),
        &pkg_dir.join("vendor"),
        &|_| true,
        &mut files,
    )?;
    collect_tree_files(
        &src_base.join("src"),
        &pkg_dir.join("src"),
        &|rel| rel != Path::new("profile_tests.rs"),
        &mut files,
    )?;
    collect_tree_files(
        &repo.join("master/shared/catalog/platforms"),
        &pkg_dir.join("catalog/platforms"),
        &|_| true,
        &mut files,
    )?;
    files.insert(
        pkg_dir.join("catalog/sdo.json"),
        fs::read(repo.join("master/shared/catalog/sdo.json")).map_err(|e| e.to_string())?,
    );

    replace_exact(
        &mut files,
        &pkg_dir.join("src/daemon/sdo/history/records.rs"),
        "/../shared/catalog/sdo.json",
        "/catalog/sdo.json",
    )?;

    let lib_path = pkg_dir.join("src/lib.rs");
    let lib_text = String::from_utf8(files[&lib_path].clone()).map_err(|e| e.to_string())?;
    let trimmed_lib = lib_text
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(&lib_text)
        .trim_end()
        .to_owned()
        + "\n";
    files.insert(lib_path, trimmed_lib.into_bytes());

    let cargo_toml = format!(
        r#"[package]
name = "rtlink"
version = "{version}"
edition = "2024"
license = "MIT OR Apache-2.0"
repository = "https://github.com/huigang39/abd_foc"
description = "Universal embedded MCU and bus debugger: raw RAM/Flash read/write, unified SDO/PDO data model across J-Link (DMR/HSS/RTT/RTT-Plus) and EtherCAT, Desktop GUI streaming, and interactive TUI"
keywords = ["jlink", "ethercat", "embedded", "debug", "cli"]
categories = ["command-line-utilities", "embedded", "hardware-support"]

[features]
default = ["workbench"]
workbench = ["rt-shared/updates"]

[dependencies]
rt-shared = {{ path = "../rt-shared", version = "={shared_ver}", features = ["tui", "sound", "cloud-sync"] }}
serde = {{ version = "1", features = ["derive", "rc"] }}
serde_json = "1"
base64 = "0.22"
ring = "0.17.14"
iroh = {{ version = "1.7.0", default-features = false, features = ["portmapper", "tls-ring"] }}
iroh-base = {{ version = "1.7.0", default-features = false, features = ["key", "relay"] }}
tokio = {{ version = "1", default-features = false, features = ["rt-multi-thread", "sync", "time", "net", "io-util", "macros"] }}
roxmltree = "0.20"
rusqlite = {{ version = "0.43", features = ["bundled"] }}
flate2 = "1"
chrono = {{ version = "0.4", default-features = false, features = ["clock"] }}
crc32fast = "1"
sha2 = "0.10"
libloading = "0.8"
object = {{ version = "0.37", default-features = false, features = ["read", "compression"] }}
gimli = {{ version = "0.34", default-features = false, features = ["read", "std"] }}
ratatui = {{ version = "0.30", default-features = false, features = ["crossterm_0_28"] }}
crossterm = "0.28"

[target.'cfg(windows)'.dependencies]
windows-sys = {{ version = "0.61.2", features = [
    "Win32_Devices_Communication",
    "Win32_Foundation",
    "Win32_NetworkManagement_IpHelper",
    "Win32_NetworkManagement_Ndis",
    "Win32_Security",
    "Win32_Storage_FileSystem",
    "Win32_System_IO",
    "Win32_System_Registry",
] }}

[target.'cfg(unix)'.dependencies]
libc = "0.2"

[build-dependencies]
cc = "1"
serde_json = "1"
"#
    );
    files.insert(pkg_dir.join("Cargo.toml"), cargo_toml.into_bytes());
    apply_staged_package(pkg_dir, &files)
}

fn stage_rtstudio(
    repo: &Path,
    pkg_dir: &Path,
    version: &Version,
    shared_ver: &Version,
    rtlink_ver: &Version,
    rtscope_ver: &Version,
    use_local_link_scope: (bool, bool),
) -> Result<(), String> {
    let mut files = BTreeMap::new();
    let src_base = repo.join("master/m1_rtstudio");
    files.insert(
        pkg_dir.join("build.rs"),
        fs::read(src_base.join("build.rs")).map_err(|e| e.to_string())?,
    );
    collect_tree_files(
        &src_base.join("src"),
        &pkg_dir.join("src"),
        &|rel| rel != Path::new("tests.rs") && rel != Path::new("stress_tests.rs"),
        &mut files,
    )?;
    collect_tree_files(
        &src_base.join("assets"),
        &pkg_dir.join("assets"),
        &|rel| {
            let name = rel.file_name().and_then(|s| s.to_str()).unwrap_or("");
            name != "MiSans-Semibold.woff2" && name != "MiSans-Bold.woff2"
        },
        &mut files,
    )?;
    collect_tree_files(
        &repo.join("master/workbench"),
        &pkg_dir.join("workbench"),
        &|_| true,
        &mut files,
    )?;
    files.insert(
        pkg_dir.join("catalog/sdo.json"),
        fs::read(repo.join("master/shared/catalog/sdo.json")).map_err(|e| e.to_string())?,
    );
    files.insert(
        pkg_dir.join("catalog/hardware_tests.json"),
        fs::read(repo.join("master/shared/catalog/hardware_tests.json"))
            .map_err(|e| e.to_string())?,
    );

    replace_exact(
        &mut files,
        &pkg_dir.join("src/panels/database/store.rs"),
        "../../../../shared/catalog/sdo.json",
        "../../../catalog/sdo.json",
    )?;
    replace_exact(
        &mut files,
        &pkg_dir.join("src/panels/hardware_test/spec.rs"),
        "../../../../shared/catalog/hardware_tests.json",
        "../../../catalog/hardware_tests.json",
    )?;
    replace_exact(
        &mut files,
        &pkg_dir.join("src/panels/motion/tuning/model.rs"),
        "/../workbench/pages/operate_control.json",
        "/workbench/pages/operate_control.json",
    )?;
    replace_exact(
        &mut files,
        &pkg_dir.join("src/ui/theme/live.rs"),
        "../../../../workbench/ui.json",
        "../../../workbench/ui.json",
    )?;
    replace_exact(
        &mut files,
        &pkg_dir.join("src/ui/workbench.rs"),
        "../workbench/workbench.rtstudio.json",
        "workbench/workbench.rtstudio.json",
    )?;

    let rtlink_dep = if use_local_link_scope.0 {
        format!(r#"{{ path = "../rtlink", version = "={rtlink_ver}" }}"#)
    } else {
        format!(r#""={rtlink_ver}""#)
    };
    let rtscope_dep = if use_local_link_scope.1 {
        format!(r#"{{ path = "../rtscope", version = "={rtscope_ver}" }}"#)
    } else {
        format!(r#""={rtscope_ver}""#)
    };

    let cargo_toml = format!(
        r#"[package]
name = "rtstudio"
version = "{version}"
edition = "2024"
license = "MIT OR Apache-2.0"
repository = "https://github.com/huigang39/abd_foc"
description = "Native Shell (NSH) multi-dock Desktop GUI workbench and real-time oscilloscope for rtlink and rtscope"
keywords = ["oscilloscope", "ethercat", "jlink", "embedded", "gui"]
categories = ["gui", "embedded", "hardware-support"]

[features]
default = []
rtcode = []
extra-fonts = []

[dependencies]
ring = "0.17.14"
rt-shared = {{ path = "../rt-shared", version = "={shared_ver}", features = ["sound", "updates", "cloud-sync"] }}
rtlink = {rtlink_dep}
rtscope = {rtscope_dep}
nsh-core = {{ version = "0.9.0", features = ["svg"] }}
nsh-base = {{ version = "0.9.0", default-features = false, features = ["math", "editor", "highlight"] }}
serde = {{ version = "1", features = ["derive", "rc"] }}
serde_json = "1"
tempfile = "3"
base64 = "0.22"
chrono = {{ version = "0.4", default-features = false, features = ["clock"] }}
image = {{ version = "0.25", default-features = false, features = ["bmp", "png", "jpeg", "gif", "webp"] }}
similar = "2.7"
rusqlite = {{ version = "0.43", features = ["bundled"] }}
flate2 = "1"

[target.'cfg(windows)'.dependencies]
nsh-platform-windows = {{ version = "0.9.0", default-features = false, features = ["svg"] }}
windows = {{ version = "0.62", features = [
    "Win32_Foundation",
    "Win32_Graphics_Gdi",
    "Win32_Media_MediaFoundation",
    "Win32_Storage_Xps",
    "Win32_System_Com",
    "Win32_System_DataExchange",
    "Win32_System_Memory",
    "Win32_System_Ole",
    "Win32_System_Threading",
    "Win32_UI_Shell",
    "Win32_UI_WindowsAndMessaging",
] }}

[target.'cfg(target_os = "macos")'.dependencies]
nsh-platform-macos = {{ version = "0.9.0", default-features = false, features = ["svg"] }}

[target.'cfg(target_os = "linux")'.dependencies]
nsh-platform-linux = {{ version = "0.9.0", default-features = false, features = ["svg"] }}

[build-dependencies]
embed-resource = "=3.0.12"
"#
    );
    files.insert(pkg_dir.join("Cargo.toml"), cargo_toml.into_bytes());
    apply_staged_package(pkg_dir, &files)
}

fn run_cargo_checked(
    args: &[String],
    extra_env: &[(&str, &Path)],
    stream_to_stderr: bool,
) -> Result<(), String> {
    let cargo = cargo_bin();
    let mut cmd = Command::new(&cargo);
    cmd.args(args)
        .env("CARGO_REGISTRIES_CRATES_IO_PROTOCOL", "sparse");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    if stream_to_stderr {
        cmd.stdout(Stdio::from(std::io::stderr()));
        let status = cmd.status().map_err(|e| {
            tr_format!(
                "Failed to spawn cargo ({}): {}",
                "启动 cargo 失败 ({}): {}",
                args.join(" "),
                e
            )
        })?;
        if !status.success() {
            return Err(tr_format!(
                "Cargo command failed ({}): cargo {}",
                "cargo 命令执行失败 ({}): cargo {}",
                status,
                args.join(" ")
            ));
        }
    } else {
        let out = cmd.output().map_err(|e| {
            tr_format!(
                "Failed to spawn cargo ({}): {}",
                "启动 cargo 失败 ({}): {}",
                args.join(" "),
                e
            )
        })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            return Err(tr_format!(
                "Cargo command failed ({}): {}",
                "cargo 命令执行失败 ({}): {}",
                out.status,
                detail
            ));
        }
    }
    Ok(())
}

struct CliOptions {
    targets: Vec<String>,
    dry_run: bool,
    skip_verify: bool,
    clean_cache: bool,
    explicit_version: Option<Version>,
}

fn parse_cli_options(args: &[String]) -> Result<CliOptions, String> {
    let mut targets = Vec::new();
    let mut dry_run = false;
    let mut skip_verify = false;
    let mut clean_cache = false;
    let mut explicit_version = None;
    let mut i = 0;
    while i < args.len() {
        let (key, inline) = args[i]
            .split_once('=')
            .map(|(k, v)| (k, Some(v)))
            .unwrap_or((args[i].as_str(), None));
        match key {
            "--dry-run" | "-n" => dry_run = true,
            "--skip-verify" => skip_verify = true,
            "--clean" => clean_cache = true,
            "--version" | "--set-version" => {
                let raw = if let Some(v) = inline {
                    v
                } else {
                    i += 1;
                    args.get(i).map(String::as_str).ok_or_else(|| {
                        tr(
                            "--version requires a SemVer value such as 0.2.0",
                            "--version 需要指定如 0.2.0 的版本号",
                        )
                        .to_owned()
                    })?
                };
                let cleaned = raw.trim().trim_start_matches('v');
                explicit_version = Some(Version::parse(cleaned).map_err(|e| {
                    tr_format!(
                        "Invalid SemVer version '{}': {}",
                        "无效的 SemVer 版本号 '{}': {}",
                        raw,
                        e
                    )
                })?);
            }
            other if other.starts_with('-') => {
                return Err(tr_format!(
                    "Unknown option: {} (run with --help for usage)",
                    "未知选项: {} (使用 --help 查看说明)",
                    other
                ));
            }
            pkg => {
                for item in pkg.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !PUBLIC_TARGETS.contains(&item) {
                        return Err(tr_format!(
                            "Unsupported package '{}'. Expected: {}",
                            "不支持的目标包 '{}'. 可选: {}",
                            item,
                            PUBLIC_TARGETS.join(", ")
                        ));
                    }
                    if !targets.iter().any(|t| t == item) {
                        targets.push(item.to_owned());
                    }
                }
            }
        }
        i += 1;
    }
    if targets.is_empty() {
        targets = PUBLIC_TARGETS.iter().map(|s| (*s).to_owned()).collect();
    }
    Ok(CliOptions {
        targets,
        dry_run,
        skip_verify,
        clean_cache,
        explicit_version,
    })
}

fn measure_compressed_crate_bytes(
    pkg_dir: &Path,
    manifest_arg: &str,
    target_arg: &str,
    name: &str,
) -> Result<u64, String> {
    use std::io::Write;
    let out = Command::new(cargo_bin())
        .args([
            "package",
            "--list",
            "--allow-dirty",
            "--manifest-path",
            manifest_arg,
            "--target-dir",
            target_arg,
            "-p",
            name,
        ])
        .output()
        .map_err(|e| {
            tr_format!(
                "Failed to list packaged files for {}: {}",
                "列出 {} 打包文件清单失败: {}",
                name,
                e
            )
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(tr_format!(
            "cargo package --list failed for {}: {}",
            "{} 打包文件清单检查失败: {}",
            name,
            stderr
        ));
    }
    let listing = String::from_utf8_lossy(&out.stdout);
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let zip_opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for rel in listing.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let full = pkg_dir.join(rel);
        if !full.is_file() {
            continue;
        }
        let bytes = fs::read(&full).map_err(|e| e.to_string())?;
        let norm = rel.replace('\\', "/");
        writer
            .start_file(norm, zip_opts)
            .map_err(|e| e.to_string())?;
        writer.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let cursor = writer.finish().map_err(|e| e.to_string())?;
    Ok(cursor.into_inner().len() as u64)
}

fn log_progress(quiet: bool, msg: &str) {
    if !quiet {
        eprintln!("{}", rt_shared::diagnostics::ascii_punctuation_block(msg));
    }
}

fn execute_push(
    opts: &CliOptions,
    quiet: bool,
) -> Result<(BTreeMap<String, Version>, Vec<Value>), String> {
    let repo = repo_root()?;
    let agent = build_http_agent();

    let mut wanted: BTreeSet<String> = opts.targets.iter().cloned().collect();
    let shared_idx = query_sparse_index(&agent, "rt-shared")?;
    let scope_idx = query_sparse_index(&agent, "rtscope")?;
    let link_idx = query_sparse_index(&agent, "rtlink")?;
    let studio_idx = query_sparse_index(&agent, "rtstudio")?;

    let shared_local = read_local_manifest_version(&repo.join("master/shared/Cargo.toml"))?;
    let scope_local = read_local_manifest_version(&repo.join("master/m4_rtscope/Cargo.toml"))?;
    let link_local = read_local_manifest_version(&repo.join("master/m3_rtlink/Cargo.toml"))?;
    let studio_local = read_local_manifest_version(&repo.join("master/m1_rtstudio/Cargo.toml"))?;

    let shared_ver = next_publish_version(
        "rt-shared",
        &shared_local,
        &shared_idx,
        opts.explicit_version.as_ref(),
    )?;

    if wanted.contains("rtstudio") {
        let expected_req = format!("={shared_ver}");
        if !wanted.contains("rtscope")
            && scope_idx.latest_shared_req.as_deref() != Some(expected_req.as_str())
        {
            log_progress(
                quiet,
                tr(
                    "[cli-push] Including rtscope to align rt-shared dependency for rtstudio",
                    "[cli-push] rtstudio 依赖同代 rt-shared, 自动纳入 rtscope 一并发布",
                ),
            );
            wanted.insert("rtscope".to_owned());
        }
        if !wanted.contains("rtlink")
            && link_idx.latest_shared_req.as_deref() != Some(expected_req.as_str())
        {
            log_progress(
                quiet,
                tr(
                    "[cli-push] Including rtlink to align rt-shared dependency for rtstudio",
                    "[cli-push] rtstudio 依赖同代 rt-shared, 自动纳入 rtlink 一并发布",
                ),
            );
            wanted.insert("rtlink".to_owned());
        }
    }

    let scope_ver = if wanted.contains("rtscope") {
        next_publish_version(
            "rtscope",
            &scope_local,
            &scope_idx,
            opts.explicit_version.as_ref(),
        )?
    } else {
        scope_idx.highest_active.clone().ok_or_else(|| {
            tr(
                "No published rtscope found on crates.io; include rtscope in push targets",
                "crates.io 尚无可用 rtscope 版本, 请将其加入发布列表",
            )
            .to_owned()
        })?
    };

    let link_ver = if wanted.contains("rtlink") {
        next_publish_version(
            "rtlink",
            &link_local,
            &link_idx,
            opts.explicit_version.as_ref(),
        )?
    } else {
        link_idx.highest_active.clone().ok_or_else(|| {
            tr(
                "No published rtlink found on crates.io; include rtlink in push targets",
                "crates.io 尚无可用 rtlink 版本, 请将其加入发布列表",
            )
            .to_owned()
        })?
    };

    let studio_ver = if wanted.contains("rtstudio") {
        Some(next_publish_version(
            "rtstudio",
            &studio_local,
            &studio_idx,
            opts.explicit_version.as_ref(),
        )?)
    } else {
        None
    };

    let stage_base = stage_root();
    let pkgs_dir = stage_base.join("packages");
    let build_dir = stage_base.join("build-cache");
    fs::create_dir_all(&pkgs_dir).map_err(|e| e.to_string())?;

    log_progress(
        quiet,
        &tr_format!(
            "[cli-push] Staging standalone packages -> {}",
            "[cli-push] 正在生成独立发布包 -> {}",
            pkgs_dir.display()
        ),
    );
    stage_rt_shared(&repo, &pkgs_dir.join("rt-shared"), &shared_ver)?;
    let mut members = vec!["\"rt-shared\"".to_owned()];

    if wanted.contains("rtscope") {
        stage_rtscope(&repo, &pkgs_dir.join("rtscope"), &scope_ver, &shared_ver)?;
        members.push("\"rtscope\"".to_owned());
    }
    if wanted.contains("rtlink") {
        stage_rtlink(&repo, &pkgs_dir.join("rtlink"), &link_ver, &shared_ver)?;
        members.push("\"rtlink\"".to_owned());
    }
    if let Some(ref st_ver) = studio_ver {
        stage_rtstudio(
            &repo,
            &pkgs_dir.join("rtstudio"),
            st_ver,
            &shared_ver,
            &link_ver,
            &scope_ver,
            (wanted.contains("rtlink"), wanted.contains("rtscope")),
        )?;
        members.push("\"rtstudio\"".to_owned());
    }

    let ws_toml = format!(
        "[workspace]\nmembers = [{}]\nresolver = \"2\"\n",
        members.join(", ")
    );
    write_if_changed(&pkgs_dir.join("Cargo.toml"), ws_toml.as_bytes())?;
    let lock_dst = pkgs_dir.join("Cargo.lock");
    if !lock_dst.exists()
        && let Ok(repo_lock) = fs::read(repo.join("Cargo.lock"))
    {
        let _ = fs::write(&lock_dst, repo_lock);
    }

    let manifest_arg = pkgs_dir.join("Cargo.toml").to_string_lossy().into_owned();
    let target_arg = build_dir.to_string_lossy().into_owned();

    let mut plan: Vec<(String, Version, Option<Version>)> = vec![(
        "rt-shared".to_owned(),
        shared_ver.clone(),
        shared_idx.highest_active.clone(),
    )];
    if wanted.contains("rtscope") {
        plan.push((
            "rtscope".to_owned(),
            scope_ver.clone(),
            scope_idx.highest_active.clone(),
        ));
    }
    if wanted.contains("rtlink") {
        plan.push((
            "rtlink".to_owned(),
            link_ver.clone(),
            link_idx.highest_active.clone(),
        ));
    }
    if let Some(st_ver) = studio_ver {
        plan.push((
            "rtstudio".to_owned(),
            st_ver,
            studio_idx.highest_active.clone(),
        ));
    }

    if !opts.skip_verify {
        log_progress(
            quiet,
            tr(
                "[cli-push] Compiling and verifying all staged crates (--release)...",
                "[cli-push] 正在增量编译校验全部待发布包 (--release)...",
            ),
        );
        let mut build_args = vec![
            "build".to_owned(),
            "--release".to_owned(),
            "--manifest-path".to_owned(),
            manifest_arg.clone(),
            "--target-dir".to_owned(),
            target_arg.clone(),
        ];
        for (name, _, _) in &plan {
            build_args.push("-p".to_owned());
            build_args.push(name.clone());
        }
        run_cargo_checked(&build_args, &[], !quiet)?;
    }

    log_progress(
        quiet,
        tr(
            "[cli-push] Packaging .crate archives and verifying 10 MiB size limit...",
            "[cli-push] 正在打包 .crate 并检查 10 MiB 体积上限...",
        ),
    );
    let mut crate_records = Vec::new();
    for (name, ver, prev) in &plan {
        let size =
            measure_compressed_crate_bytes(&pkgs_dir.join(name), &manifest_arg, &target_arg, name)?;
        let mib = size as f64 / (1024.0 * 1024.0);
        if size > MAX_CRATE_BYTES {
            return Err(tr_format!(
                "{} v{} archive size {:.2} MiB exceeds crates.io 10 MiB limit",
                "{} v{} 打包体积 {:.2} MiB 超过 crates.io 10 MiB 限制",
                name,
                ver,
                mib
            ));
        }
        crate_records.push(json!({
            "crate": name,
            "previousVersion": prev.as_ref().map(ToString::to_string),
            "version": ver.to_string(),
            "bytes": size,
            "mib": (mib * 100.0).round() / 100.0,
            "status": if opts.dry_run { "verified" } else { "published" }
        }));
    }

    let mut published = BTreeMap::new();
    for (name, ver, _) in &plan {
        if name != "rt-shared" {
            published.insert(name.clone(), ver.clone());
        }
    }

    if opts.dry_run {
        return Ok((published, crate_records));
    }

    let tiers: Vec<Vec<(String, Version)>> = vec![
        plan.iter()
            .filter(|(n, _, _)| n == "rt-shared")
            .map(|(n, v, _)| (n.clone(), v.clone()))
            .collect(),
        plan.iter()
            .filter(|(n, _, _)| n == "rtscope" || n == "rtlink")
            .map(|(n, v, _)| (n.clone(), v.clone()))
            .collect(),
        plan.iter()
            .filter(|(n, _, _)| n == "rtstudio")
            .map(|(n, v, _)| (n.clone(), v.clone()))
            .collect(),
    ];

    for tier in tiers.into_iter().filter(|t| !t.is_empty()) {
        for (name, ver) in &tier {
            log_progress(
                quiet,
                &tr_format!(
                    "[cli-push] Uploading {} v{} to crates.io...",
                    "[cli-push] 正在上传 {} v{} 至 crates.io...",
                    name,
                    ver
                ),
            );
            let pub_args = vec![
                "publish".to_owned(),
                "--no-verify".to_owned(),
                "--allow-dirty".to_owned(),
                "--manifest-path".to_owned(),
                manifest_arg.clone(),
                "--target-dir".to_owned(),
                target_arg.clone(),
                "-p".to_owned(),
                name.clone(),
            ];
            run_cargo_checked(&pub_args, &[], !quiet)?;
        }
        for (name, ver) in &tier {
            log_progress(
                quiet,
                &tr_format!(
                    "[cli-push] Waiting for crates.io sparse index: {} v{}...",
                    "[cli-push] 等待 crates.io 稀疏索引生效: {} v{}...",
                    name,
                    ver
                ),
            );
            wait_until_indexed(&agent, name, ver, Duration::from_secs(90))?;
        }
    }

    Ok((published, crate_records))
}

fn execute_pull(
    opts: &CliOptions,
    pinned_versions: Option<&BTreeMap<String, Version>>,
    quiet: bool,
) -> Result<Vec<Value>, String> {
    let agent = build_http_agent();
    let mut specs = Vec::new();
    let mut resolved = Vec::new();

    for name in &opts.targets {
        let ver = if let Some(v) = pinned_versions.and_then(|m| m.get(name)) {
            v.clone()
        } else if let Some(ref forced) = opts.explicit_version {
            forced.clone()
        } else {
            let summary = query_sparse_index(&agent, name)?;
            summary.highest_active.ok_or_else(|| {
                tr_format!(
                    "No published version of {} found on crates.io; run `cargo cli-push` first",
                    "crates.io 上尚未找到 {} 的可用发布版本, 请先运行 `cargo cli-push`",
                    name
                )
            })?
        };
        specs.push(format!("{name}@{ver}"));
        resolved.push((name.clone(), ver));
    }

    for (name, ver) in &resolved {
        log_progress(
            quiet,
            &tr_format!(
                "[cli-pull] Installing {} v{} from crates.io...",
                "[cli-pull] 正在从 crates.io 下载安装 {} v{}...",
                name,
                ver
            ),
        );
    }

    let cache_dir = install_target_cache();
    if opts.clean_cache && cache_dir.exists() {
        let _ = fs::remove_dir_all(&cache_dir);
    }
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;

    let mut install_args = vec!["install".to_owned(), "--force".to_owned()];
    install_args.extend(specs);

    let mut env_overrides: Vec<(&str, &Path)> = Vec::new();
    if env::var_os("CARGO_TARGET_DIR").is_none() {
        env_overrides.push(("CARGO_TARGET_DIR", cache_dir.as_path()));
    }
    run_cargo_checked(&install_args, &env_overrides, !quiet)?;

    let bin_dir = cargo_home_dir().join("bin");
    let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
    let mut installed = Vec::new();
    for (name, ver) in &resolved {
        let bin_path = bin_dir.join(format!("{name}{exe_suffix}"));
        let reported = Command::new(&bin_path)
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_else(|| format!("{name} {ver}"));
        installed.push(json!({
            "crate": name,
            "version": ver.to_string(),
            "binary": bin_path.display().to_string(),
            "reported": reported
        }));
    }

    Ok(installed)
}

fn render_crates_output(doc: &Value, plain: bool) -> String {
    let p = Palette::auto(plain);
    if doc["ok"] == Value::Bool(false) && doc.get("error").is_some() {
        let err = doc["error"]
            .as_str()
            .unwrap_or(tr("Operation failed", "操作失败"));
        return format!("{} {}", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    }
    let mut blocks = Vec::new();
    if let Some(crates) = doc["packages"].as_array() {
        let dry = doc["dryRun"].as_bool().unwrap_or(false);
        let title = if dry {
            tr(
                "Crates.io Dry-Run Verification",
                "Crates.io 发布预检 (Dry-Run)",
            )
        } else {
            tr("Crates.io Published Packages", "Crates.io 已发布包")
        };
        let rows: Vec<Vec<String>> = crates
            .iter()
            .map(|c| {
                let prev = c["previousVersion"].as_str().unwrap_or("-");
                let ver = c["version"].as_str().unwrap_or("-");
                let mib = c["mib"].as_f64().unwrap_or(0.0);
                let st = if dry {
                    p.cyan(tr("VERIFIED", "校验通过"))
                } else {
                    p.green(tr("PUBLISHED", "已发布"))
                };
                vec![
                    p.bold(c["crate"].as_str().unwrap_or("-")),
                    prev.to_owned(),
                    ver.to_owned(),
                    format!("{mib:.2} MiB"),
                    st,
                ]
            })
            .collect();
        blocks.push(format!(
            "{}\n{}",
            section_title(p, title),
            render_table(
                p,
                &[
                    tr("Crate", "包名"),
                    tr("Previous", "线上旧版"),
                    tr("Target", "目标版本"),
                    tr("Archive", "包大小"),
                    tr("Status", "状态"),
                ],
                &rows,
                &[false, false, false, true, false],
            )
        ));
    }
    if let Some(installed) = doc["installed"].as_array() {
        let rows: Vec<Vec<String>> = installed
            .iter()
            .map(|item| {
                vec![
                    p.bold(item["crate"].as_str().unwrap_or("-")),
                    item["version"].as_str().unwrap_or("-").to_owned(),
                    item["reported"].as_str().unwrap_or("-").to_owned(),
                    item["binary"].as_str().unwrap_or("-").to_owned(),
                ]
            })
            .collect();
        blocks.push(format!(
            "{}\n{}",
            section_title(
                p,
                tr("Installed Global CLI Binaries", "已安装本机全局 CLI 二进制")
            ),
            render_table(
                p,
                &[
                    tr("Crate", "包名"),
                    tr("Version", "版本"),
                    tr("Reported", "实测版本输出"),
                    tr("Binary Path", "安装路径"),
                ],
                &rows,
                &[false, false, false, false],
            )
        ));
    }
    if !blocks.is_empty() {
        return blocks.join("\n\n");
    }
    let pairs = [(
        tr("Action", "操作"),
        doc["action"].as_str().unwrap_or("-").to_owned(),
    )];
    format!(
        "{}\n{}\n{}",
        section_title(p, "rt-crates"),
        render_kv(p, &pairs),
        render_generic(p, doc, |_| 50)
    )
}

fn dispatch(args: &[String], quiet: bool) -> Result<Value, String> {
    let sub = args.first().map(String::as_str).unwrap_or("");
    let opts = parse_cli_options(&args[1..])?;
    match sub {
        "push" => {
            let (_, packages) = execute_push(&opts, quiet)?;
            Ok(json!({
                "ok": true,
                "action": "push",
                "dryRun": opts.dry_run,
                "packages": packages
            }))
        }
        "pull" => {
            let installed = execute_pull(&opts, None, quiet)?;
            Ok(json!({
                "ok": true,
                "action": "pull",
                "installed": installed
            }))
        }
        "sync" => {
            let (pushed, packages) = execute_push(&opts, quiet)?;
            let installed = if opts.dry_run {
                Vec::new()
            } else {
                execute_pull(&opts, Some(&pushed), quiet)?
            };
            let mut out = json!({
                "ok": true,
                "action": "sync",
                "dryRun": opts.dry_run,
                "packages": packages
            });
            if !installed.is_empty() {
                out["installed"] = Value::Array(installed);
            }
            Ok(out)
        }
        other => Err(tr_format!(
            "Unknown subcommand '{}'. Expected: push, pull, sync",
            "未知子命令 '{}'. 可选: push, pull, sync",
            other
        )),
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = env::args().skip(1).collect();
    let opts = terminal::parse("rt_crates", &raw);
    let result = if opts.help || matches!(opts.command(), "schema" | "version" | "") {
        let spec = terminal::complete_schema(schema());
        opts.reference(spec.clone()).map(|v| v.unwrap_or(spec))
    } else {
        dispatch(&opts.args, opts.quiet)
            .map_err(|e| rt_shared::diagnostics::ascii_punctuation_block(&e))
    };
    opts.finish(result, render_crates_output)
}
