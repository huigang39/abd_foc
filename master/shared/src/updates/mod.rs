mod package;
mod progress;
pub use progress::{Phase, Progress};
mod sdk;
pub use sdk::sdk_version;
mod switch;
#[cfg(test)]
mod tests;
mod versions;
pub use package::{create_key, public_key, publish, sign_components, verify_components};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub use switch::{ready, route};

type Result<T> = std::result::Result<T, String>;
pub const ROOT_FILE: &str = "rtstudio-release.json";
const FEED: &str = "app-update.json";
const BASE: &str = "RTSTUDIO_INSTALLED_BASE";
const CHANNEL: &str = "windows-x86_64";
const MAX_FEED: u64 = 4 * 1024 * 1024;
const MAX_APP: u64 = 512 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub schema: u32,
    pub repository: String,
    pub version: Version,
    pub public_key: String,
}
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
struct State {
    active: Option<Version>,
    previous: Option<Version>,
    pending: Option<Version>,
    trial: Option<Version>,
    paused: bool,
    last_check: u64,
    notice: String,
    highest: Option<Version>,
}
#[derive(Clone)]
pub struct Store {
    base: PathBuf,
    home: PathBuf,
    root: Root,
    tracker: progress::Tracker,
}

#[derive(Serialize, PartialEq, Eq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub active: Version,
    pub previous: Option<Version>,
    pub pending: Option<Version>,
    pub paused: bool,
    pub notice: String,
    pub trial: bool,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn limited(path: &Path, n: u64) -> Result<Vec<u8>> {
    if fs::metadata(path).map_err(err)?.len() > n {
        return Err("版本文件超过大小限制".into());
    }
    fs::read(path).map_err(err)
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or("缺少版本目录")?;
    fs::create_dir_all(dir).map_err(err)?;
    let mut f = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    f.write_all(bytes).map_err(err)?;
    f.as_file().sync_all().map_err(err)?;
    f.persist(path).map_err(err)?;
    Ok(())
}
fn repo_ok(repo: &str) -> bool {
    let parts: Vec<_> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
pub fn installed_base() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_owned();
    if dir.join(ROOT_FILE).is_file() {
        return Some(dir);
    }
    let root = PathBuf::from(std::env::var_os(BASE)?);
    (root.is_absolute() && root.join(ROOT_FILE).is_file()).then_some(root)
}
impl Store {
    pub fn installed() -> Option<Self> {
        let base = installed_base()?;
        let home = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ABD-FOC/updates/apps");
        let mut store = Self::load(base, &home).ok()?;
        store.tracker = progress::Tracker::installed();
        Some(store)
    }
    fn load(base: PathBuf, parent: &Path) -> Result<Self> {
        let bytes = limited(&base.join(ROOT_FILE), 8192)?;
        let root: Root = serde_json::from_slice(&bytes).map_err(err)?;
        if root.schema != 1
            || !repo_ok(&root.repository)
            || package::decode(&root.public_key)?.len() != 32
        {
            return Err("更新源或发布公钥不正确".into());
        }
        let mut h = Sha256::new();
        h.update(base.as_os_str().as_encoded_bytes());
        h.update(root.repository.as_bytes());
        h.update(root.public_key.as_bytes());
        h.update(root.version.to_string());
        let home = parent.join(&format!("{:x}", h.finalize())[..24]);
        Ok(Self {
            base,
            home,
            root,
            tracker: Default::default(),
        })
    }
    pub fn repository(&self) -> &str {
        &self.root.repository
    }
    fn lock(&self, name: &str) -> Result<fs::File> {
        fs::create_dir_all(&self.home).map_err(err)?;
        let f = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.home.join(name))
            .map_err(err)?;
        f.try_lock()
            .map_err(|_| "另一项版本操作正在进行, 请稍后重试".to_owned())?;
        Ok(f)
    }
    fn state(&self) -> Result<State> {
        let path = self.home.join("state.json");
        let mut s: State = if path.try_exists().map_err(err)? {
            serde_json::from_slice(&limited(&path, 32768)?)
                .map_err(|_| "版本记录损坏, 使用安装版")?
        } else {
            State::default()
        };
        s.active.get_or_insert_with(|| self.root.version.clone());
        Ok(s)
    }
    fn change<T>(&self, edit: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let _lock = self.lock("state.lock")?;
        let mut s = self.state()?;
        let result = edit(&mut s)?;
        atomic(
            &self.home.join("state.json"),
            &serde_json::to_vec_pretty(&s).map_err(err)?,
        )?;
        Ok(result)
    }
    pub fn status(&self) -> Result<Status> {
        let s = self.state()?;
        Ok(Status {
            active: s.trial.clone().or(s.active).unwrap(),
            previous: s.previous,
            pending: s.pending,
            paused: s.paused,
            notice: s.notice,
            trial: s.trial.is_some(),
        })
    }
    pub fn pause(&self, paused: bool) -> Result<()> {
        self.change(|s| {
            s.paused = paused;
            s.last_check = 0;
            Ok(())
        })
    }
    pub fn cancel(&self) -> Result<()> {
        self.change(|s| {
            s.pending = None;
            s.notice = "已取消切换".into();
            s.paused = true;
            Ok(())
        })
    }
    pub fn rollback(&self) -> Result<()> {
        let status = self.status()?;
        let version = status.previous.ok_or("没有可切换的旧版本")?;
        self.verified(&version)?;
        self.change(|s| {
            if s.trial.is_some() || s.previous.as_ref() != Some(&version) {
                return Err("版本状态已变化, 请重新查看".into());
            }
            s.notice = format!("下次启动切换至 {version}, 已暂停自动更新");
            s.pending = Some(version);
            s.paused = true;
            Ok(())
        })
    }
    fn stage(&self, feed: &[u8], archive: &Path, automatic: bool) -> Result<Version> {
        let doc = self.unpack(feed, archive)?;
        self.schedule(doc.version, automatic)
    }
    fn schedule(&self, v: Version, automatic: bool) -> Result<Version> {
        self.tracker.phase(Phase::Schedule);
        self.change(|s| {
            if s.trial.is_some()
                || (automatic
                    && (s.paused
                        || s.pending.is_some()
                        || s.active.as_ref() >= Some(&v)
                        || s.highest.as_ref() > Some(&v)))
            {
                return Err("版本状态已改变, 保留当前版本".into());
            }
            if s.active.as_ref() == Some(&v) {
                return Err("已在使用该版本".into());
            }
            if s.active.as_ref() > Some(&v) || !v.pre.is_empty() {
                s.paused = true;
            }
            s.highest = std::cmp::max(s.highest.take(), Some(v.clone()));
            s.pending = Some(v.clone());
            s.notice = if s.paused {
                format!("下次启动切换至 {v}, 自动更新已暂停")
            } else {
                format!("{v} 已就绪, 下次启动生效")
            };
            Ok(v)
        })
    }
    pub fn import(&self, path: &Path) -> Result<Version> {
        let _guard = self.lock("download.lock")?;
        let _task = self.tracker.start(None);
        let data = limited(path, MAX_FEED)?;
        let doc = self.decode_release(&data)?;
        self.tracker.target(&doc.version);
        let archive = path.with_file_name(doc.archive_name());
        self.stage(&data, &archive, false)
    }
    pub fn check(&self, automatic: bool) -> Result<()> {
        let _guard = self.lock("download.lock")?;
        let s = self.state()?;
        if s.pending.is_some()
            || s.trial.is_some()
            || (automatic && (s.paused || now().saturating_sub(s.last_check) < 12 * 3600))
        {
            return Ok(());
        }
        let _task = self.tracker.start(None);
        self.change(|s| {
            s.last_check = now();
            Ok(())
        })?;
        let result = self.online(&s, automatic);
        if let Err(e) = &result {
            let _ = self.change(|s| {
                if s.pending.is_none() {
                    s.notice = format!("更新未完成, {}", e.chars().take(120).collect::<String>());
                }
                Ok(())
            });
        }
        result
    }
    pub fn stage_tag(&self, tag: &str) -> Result<Version> {
        let version = versions::parse_tag(tag).ok_or("版本号无效")?;
        let _guard = self.lock("download.lock")?;
        let _task = self.tracker.start(Some(version.clone()));
        if version == self.root.version || self.home.join(version.to_string()).exists() {
            self.tracker.phase(Phase::VerifyLocal);
            self.verified(&version)?;
            return self.schedule(version, false);
        }
        let temp = tempfile::tempdir_in(&self.home).map_err(err)?;
        let url = format!(
            "https://github.com/{}/releases/download/v{version}",
            self.repository()
        );
        let file = temp.path().join(FEED);
        download(&format!("{url}/{FEED}"), &file, MAX_FEED)?;
        let data = limited(&file, MAX_FEED)?;
        let doc = self.decode_release(&data)?;
        if doc.version != version {
            return Err("清单与所选版本不匹配".into());
        }
        self.stage_remote(&data, &doc, temp.path(), false)
    }
    fn stage_remote(
        &self,
        data: &[u8],
        doc: &package::Release,
        dir: &Path,
        automatic: bool,
    ) -> Result<Version> {
        self.tracker.target(&doc.version);
        if self.cached_release(doc, data)? {
            return self.schedule(doc.version.clone(), automatic);
        }
        let archive = dir.join(doc.archive_name());
        let url = format!(
            "https://github.com/{}/releases/download/v{}/{}",
            self.repository(),
            doc.version,
            doc.archive_name()
        );
        self.tracker.download(&archive, doc.size);
        download(&url, &archive, doc.size)?;
        self.stage(data, &archive, automatic)
    }
    fn stable_manifest(&self, dir: &Path) -> Result<(Vec<u8>, package::Release)> {
        let url = format!("https://github.com/{}/releases", self.repository());
        let file = dir.join(FEED);
        download(&format!("{url}/latest/download/{FEED}"), &file, MAX_FEED)?;
        let data = limited(&file, MAX_FEED)?;
        let doc = self.decode_release(&data)?;
        if !doc.version.pre.is_empty() {
            return Err("稳定通道不接收预发布版本".into());
        }
        Ok((data, doc))
    }
    fn online(&self, s: &State, automatic: bool) -> Result<()> {
        let temp = tempfile::tempdir_in(&self.home).map_err(err)?;
        let (data, doc) = self.stable_manifest(temp.path())?;
        if Some(&doc.version) < s.highest.as_ref().filter(|v| v.pre.is_empty()) {
            return Err("发布记录早于已验证的版本".into());
        }
        if Some(&doc.version) <= s.active.as_ref() {
            return self.change(|s| {
                s.notice = "已是最新版本".into();
                Ok(())
            });
        }
        self.stage_remote(&data, &doc, temp.path(), automatic)?;
        Ok(())
    }
}
fn download(url: &str, file: &Path, max: u64) -> Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or("未找到系统目录")?;
        let mut cmd = std::process::Command::new(PathBuf::from(root).join("System32/curl.exe"));
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("curl");
    let s = cmd
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "12",
            "--speed-limit",
            "1",
            "--speed-time",
            "25",
            "--max-time",
            if file.extension().is_some_and(|ext| ext == "json") {
                "35"
            } else {
                "240"
            },
            "--max-filesize",
        ])
        .arg(max.to_string())
        .arg("--output")
        .arg(file)
        .arg("--url")
        .arg(url)
        .output()
        .map_err(err)?;
    if !s.status.success() {
        let source = if file.extension().is_some_and(|ext| ext == "zip") {
            "更新包"
        } else {
            "版本信息"
        };
        return Err(match s.status.code() {
            Some(28) => format!("{source}下载超时, 请检查网络后重试或使用离线更新"),
            Some(6 | 7) => "无法连接 GitHub, 请检查网络后重试或使用离线更新".into(),
            Some(22) => format!("无法获取{source}, 请刷新版本列表后重试"),
            _ => format!("{source}下载失败 ({})", s.status),
        });
    }
    if fs::metadata(file).map_err(err)?.len() > max {
        return Err("下载超过大小限制".into());
    }
    Ok(())
}
