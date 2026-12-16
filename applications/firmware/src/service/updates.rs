//! User-initiated updates. Only the installed application's feed can provide download URLs.
use super::import;
use crate::paths::{self, BuildPaths, ComponentVersion};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};
use url::Url;

const SOURCE: &str =
    "https://github.com/huigang39/abd_foc/releases/latest/download/components.json";
const LIMIT: u64 = 256 * 1024;
const COMPONENTS: [(&str, &str); 6] = [
    ("app", "RTStudio 与命令行工具"),
    ("codebase", "源码库"),
    ("stm32h7", "STM32H7 SDK"),
    ("hpm5e", "HPM5E SDK"),
    ("psc3", "PSC3 SDK"),
    ("ethercat-ssc", "EtherCAT SSC"),
];

pub(super) fn label(id: &str) -> &str {
    COMPONENTS
        .iter()
        .find(|(key, _)| *key == id)
        .map_or(id, |(_, title)| title)
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    components: BTreeMap<String, Asset>,
}

#[derive(Deserialize)]
struct Asset {
    version: String,
    sha256: String,
    size: u64,
    url: String,
}

#[derive(Default)]
pub(super) struct Updates {
    assets: BTreeMap<String, Asset>,
    pub(super) rows: Vec<Value>,
    ready: std::collections::BTreeSet<String>,
    root: PathBuf,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > LIMIT {
        return Err("更新清单过大".into());
    }
    serde_json::from_reader(file.take(LIMIT)).map_err(|e| format!("更新清单格式错误，{e}"))
}

fn secure_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|_| "更新地址无效")?;
    if url.scheme() != "https"
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("更新地址必须使用 HTTPS 且不能包含登录信息".into());
    }
    Ok(url)
}

fn source(app: &Path) -> Result<Url, String> {
    let path = app.join("update-source.json");
    if !path.exists() {
        return secure_url(SOURCE);
    }
    let config = read_json(&path)?;
    if let Some(raw) = config["components"].as_str() {
        return secure_url(raw);
    }
    secure_url(config["source"].as_str().ok_or("缺少组件更新地址")?)?
        .join("components.json")
        .map_err(|e| e.to_string())
}

fn fetch(url: &Url, path: &Path, max: u64) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or("无法定位 Windows 系统目录")?;
        let mut cmd = Command::new(Path::new(&root).join("System32/curl.exe"));
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut command = Command::new("curl");
    let result = command
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--max-time",
            "210",
            "--max-filesize",
        ])
        .arg(max.to_string())
        .arg("--output")
        .arg(path)
        .arg("--url")
        .arg(url.as_str())
        .output()
        .map_err(|e| format!("无法启动 curl，{e}"))?;
    if !result.status.success() {
        return Err(format!(
            "下载失败，{}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > max {
        return Err("下载文件过大".into());
    }
    Ok(())
}

fn validate_manifest(data: Value, feed: &Url) -> Result<BTreeMap<String, Asset>, String> {
    let manifest: Manifest =
        serde_json::from_value(data).map_err(|e| format!("更新清单无效，{e}"))?;
    if manifest.schema_version != 1 || manifest.components.is_empty() {
        return Err("组件更新清单为空或版本不兼容".into());
    }
    let mut assets = manifest.components;
    assets.retain(|id, _| COMPONENTS.iter().any(|(key, _)| id == key));
    if assets.is_empty() {
        return Err("清单没有可识别的组件".into());
    }
    for (id, asset) in &assets {
        let url = secure_url(&asset.url)?;
        let ext = if id == "app" { ".exe" } else { ".zip" };
        if url.origin() != feed.origin()
            || !url.path().to_ascii_lowercase().ends_with(ext)
            || !(1..=2 * 1024 * 1024 * 1024).contains(&asset.size)
            || asset.sha256.len() != 64
            || !asset.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || asset.version.is_empty()
            || asset.version.len() > 64
            || !asset
                .version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c))
            || (id == "app" && semver::Version::parse(&asset.version).is_err())
        {
            return Err(format!("{id} 的下载地址、版本、大小或校验值无效"));
        }
    }
    Ok(assets)
}

fn verify(path: &Path, asset: &Asset) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let n = io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    if n != asset.size || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&asset.sha256) {
        return Err("组件大小或 SHA-256 校验失败，已保留当前版本".into());
    }
    Ok(())
}

fn app_dir() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(Path::to_owned)
        .ok_or("无法确定应用目录".into())
}

impl Updates {
    pub(super) fn new(root: &Path) -> Self {
        let mut result = Self {
            root: root.to_owned(),
            ..Self::default()
        };
        result.refresh();
        result
    }

    pub(super) fn supports(&self, mcu: &str) -> bool {
        crate::platforms::for_mcu(mcu).is_some_and(|p| self.ready.contains(&p.id))
    }

    pub(super) fn require(&self, mcu: &str) -> Result<(), String> {
        if mcu.is_empty() || self.supports(mcu) {
            return Ok(());
        }
        let name = crate::platforms::for_mcu(mcu)
            .map(|p| label(&p.id))
            .unwrap_or(mcu);
        Err(format!("此工程需要 {name}，请在「组件管理」中导入后再打开"))
    }

    pub(super) fn check(&mut self) -> Result<String, String> {
        self.assets.clear();
        let app = app_dir()?;
        let url = source(&app)?;
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = tmp.path().join("components.json");
        fetch(&url, &path, LIMIT)?;
        self.assets = validate_manifest(read_json(&path)?, &url)?;
        self.refresh();
        let n = self.rows.iter().filter(|r| r["available"] == true).count();
        Ok(if n == 0 {
            "所有组件均为最新版本".into()
        } else {
            format!("有 {n} 个组件可以下载")
        })
    }

    pub(super) fn refresh(&mut self) {
        self.ready.clear();
        self.ready.insert("app".to_owned());
        let codebase = paths::resolve_codebase(&self.root);
        if codebase.join("library.json").is_file() {
            self.ready.insert("codebase".to_owned());
        }
        let dev = self.root.join("Cargo.toml").is_file()
            && self.root.join("catalog/project_options.json").is_file();
        for platform in &crate::platforms::registry().platforms {
            let present = if let Some(dir) = paths::configured_sdk(&platform.id) {
                crate::compiler::sdk::validate_for_platform(platform, &dir).is_ok()
            } else if dev {
                match platform.backend {
                    crate::platforms::Backend::Stm32h7 => {
                        crate::compiler::sdk::cube_sdk(&self.root).is_ok()
                    }
                    crate::platforms::Backend::Hpm5e => {
                        crate::compiler::sdk::hpm_sdk(&self.root).is_ok()
                    }
                    crate::platforms::Backend::Generic => {
                        crate::compiler_generic::sdk(&self.root, platform).is_ok()
                    }
                }
            } else {
                false
            };
            if present {
                self.ready.insert(platform.id.clone());
            }
        }
        if crate::compiler::sdk::ssc_sdk(&self.root).is_ok() {
            self.ready.insert("ethercat-ssc".to_owned());
        }
        let config = BuildPaths::load();
        let bundled = app_dir()
            .ok()
            .and_then(|p| read_json(&p.join("components-installed.json")).ok())
            .unwrap_or_default();
        self.rows.clear();
        for (id, label) in COMPONENTS {
            let asset = self.assets.get(id);
            let ready = self.ready.contains(id);
            let path = if id == "codebase" {
                config.codebase.as_ref()
            } else {
                config.sdks.get(id)
            };
            let installed = if !ready {
                ComponentVersion {
                    version: "未安装".into(),
                    sha256: String::new(),
                }
            } else if id == "app" {
                ComponentVersion {
                    version: env!("CARGO_PKG_VERSION").into(),
                    sha256: String::new(),
                }
            } else if path.is_some_and(|p| p.is_dir()) {
                config
                    .components
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| ComponentVersion {
                        version: "本地导入".into(),
                        sha256: String::new(),
                    })
            } else {
                serde_json::from_value(bundled[id].clone()).unwrap_or_else(|_| ComponentVersion {
                    version: "本机已安装".into(),
                    sha256: String::new(),
                })
            };
            let available = asset.is_some_and(|asset| {
                if id == "app" {
                    semver::Version::parse(&asset.version).ok()
                        > semver::Version::parse(&installed.version).ok()
                } else {
                    !asset.sha256.eq_ignore_ascii_case(&installed.sha256)
                }
            });
            self.rows.push(json!({
                "id":id, "label":label, "ready":ready, "installed":installed.version,
                "version":asset.map(|a|&a.version), "size":asset.map(|a|a.size), "available":available
            }));
        }
    }

    pub(super) fn download(&mut self, id: &str) -> Result<String, String> {
        self.refresh();
        if !self
            .rows
            .iter()
            .any(|r| r["id"] == id && r["available"] == true)
        {
            return Err("请先检查更新并选择可更新的组件".into());
        }
        let asset = self.assets.get(id).ok_or("找不到组件")?;
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let file = tmp.path().join(if id == "app" {
            "app.exe"
        } else {
            "component.zip"
        });
        fetch(&secure_url(&asset.url)?, &file, asset.size)?;
        verify(&file, asset)?;
        if id == "app" {
            let dir = paths::data_directory().join("updates");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let name = format!("ABD-FOC-{}-app-update.exe", asset.version);
            let saved = dir.join(&name);
            let mut staged = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
            io::copy(
                &mut fs::File::open(file).map_err(|e| e.to_string())?,
                &mut staged,
            )
            .map_err(|e| e.to_string())?;
            staged.persist(&saved).map_err(|e| e.to_string())?;
            return Ok(format!(
                "下载已校验，请关闭 RTStudio 和命令行工具后运行 {}",
                saved.display()
            ));
        }
        let status = import::install_component(
            id,
            &file,
            Some(ComponentVersion {
                version: asset.version.clone(),
                sha256: asset.sha256.clone(),
            }),
        )?;
        self.refresh();
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Value {
        json!({"schema_version":1, "components":{"codebase":{
            "version":"2.7.1","size":3,"sha256":format!("{:x}", Sha256::digest(b"abc")),
            "url":"https://example.com/a/codebase.zip"
        }}})
    }

    #[test]
    fn only_accept_valid_components_from_the_configured_https_origin() {
        let source = secure_url("https://example.com/releases/components.json").unwrap();
        assert!(validate_manifest(manifest(), &source).is_ok());
        for url in [
            "http://example.com/codebase.zip",
            "https://other.com/a.zip",
            "file:///C:/bad.zip",
            "https://user@example.com/codebase.zip",
            "https://example.com/update.exe",
        ] {
            let mut doc = manifest();
            doc["components"]["codebase"]["url"] = json!(url);
            assert!(validate_manifest(doc, &source).is_err());
        }
        let mut doc = manifest();
        doc["components"]["codebase"]["size"] = json!(0);
        assert!(validate_manifest(doc, &source).is_err());
    }

    #[test]
    fn downloaded_data_must_match_the_size_and_hash() {
        let source = secure_url("https://example.com/updates.json").unwrap();
        let assets = validate_manifest(manifest(), &source).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("test.zip");
        fs::write(&file, b"abc").unwrap();
        verify(&file, &assets["codebase"]).unwrap();
        for bad in [b"".as_slice(), b"abb", b"abcd"] {
            fs::write(&file, bad).unwrap();
            assert!(verify(&file, &assets["codebase"]).is_err());
        }
    }
}
