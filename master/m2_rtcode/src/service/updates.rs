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
    "https://github.com/huigang39/ABD-FOC-Releases/releases/latest/download/components.json";
const LIMIT: u64 = 256 * 1024;
const COMPONENTS: [(&str, &str); 5] = [
    ("app", "ABD-FOC"),
    ("codebase", "源码库"),
    ("stm32h7", "STM32H7 SDK"),
    ("hpm5e", "HPM5E SDK"),
    ("ethercat-ssc", "EtherCAT SSC"),
];

pub(super) fn label(id: &str) -> &str {
    COMPONENTS
        .iter()
        .find(|(key, _)| *key == id)
        .map_or(id, |(_, title)| title)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    #[serde(alias = "schema_version")]
    schema_version: u32,
    components: BTreeMap<String, Asset>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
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
    checked: bool,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > LIMIT {
        return Err("更新清单过大".into());
    }
    serde_json::from_reader(file.take(LIMIT)).map_err(|e| format!("更新清单格式错误, {e}"))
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
    if rt_shared::updates::installed_base().is_some() || !path.exists() {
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
        .map_err(|e| format!("无法启动 curl, {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "下载失败, {}",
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
        serde_json::from_value(data).map_err(|e| format!("更新清单无效, {e}"))?;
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
            return Err(format!("{id} 的下载地址, 版本, 大小或校验值无效"));
        }
    }
    Ok(assets)
}

fn verify(path: &Path, asset: &Asset) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let n = io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    if n != asset.size || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&asset.sha256) {
        return Err("组件大小或 SHA-256 校验失败, 已保留当前版本".into());
    }
    Ok(())
}

fn signed_assets(path: &Path) -> Result<BTreeMap<String, Asset>, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > LIMIT {
        return Err("组件清单过大".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("组件清单过大".into());
    }
    let raw = rt_shared::updates::verify_components(&bytes)?;
    let assets = validate_manifest(
        serde_json::from_slice(&raw).map_err(|e| e.to_string())?,
        &secure_url(SOURCE)?,
    )?;
    if assets.iter().any(|(id, asset)| {
        !COMPONENTS.iter().any(|(name, _)| *name == id)
            || !asset
                .url
                .starts_with("https://github.com/huigang39/ABD-FOC-Releases/releases/download/v")
    }) {
        return Err("组件清单含未授权的发布地址或组件".into());
    }
    Ok(assets)
}

fn component_cache(app: &Path) -> PathBuf {
    let digest = fs::read(app.join("master/m2_rtcode/catalog/components.json"))
        .or_else(|_| fs::read(app.join("catalog/components.json")))
        .or_else(|_| {
            fs::read(
                app.parent()
                    .unwrap_or(app)
                    .join("Resources/catalog/components.json"),
            )
        })
        .map(|data| format!("{:x}", Sha256::digest(data)))
        .unwrap_or_else(|_| "dev".into());
    paths::data_directory()
        .join("updates")
        .join(format!("components-{digest}.json"))
}

fn app_dir() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(Path::to_owned)
        .ok_or("无法确定应用目录".into())
}

fn merge_checked_assets(
    existing: &BTreeMap<String, Asset>,
    mut incoming: BTreeMap<String, Asset>,
) -> (BTreeMap<String, Asset>, bool) {
    let mut kept_newer = false;
    for (id, prev) in existing {
        if let Some(next) = incoming.get(id)
            && let (Ok(prev_ver), Ok(next_ver)) = (
                semver::Version::parse(&prev.version),
                semver::Version::parse(&next.version),
            )
            && next_ver < prev_ver
        {
            incoming.insert(id.clone(), prev.clone());
            kept_newer = true;
        }
    }
    (incoming, kept_newer)
}

impl Updates {
    pub(super) fn new(root: &Path) -> Self {
        let mut result = Self {
            root: root.to_owned(),
            ..Self::default()
        };
        if let Ok(app) = app_dir()
            && source(&app).is_ok_and(|url| url.as_str() == SOURCE)
        {
            let bundled = signed_assets(&app.join("master/m2_rtcode/catalog/components.json"))
                .or_else(|_| signed_assets(&app.join("catalog/components.json")))
                .or_else(|_| signed_assets(&root.join("master/m2_rtcode/catalog/components.json")))
                .or_else(|_| signed_assets(&root.join("catalog/components.json")))
                .unwrap_or_default();
            result.assets = match signed_assets(&component_cache(&app)) {
                Ok(cached) => merge_checked_assets(&bundled, cached).0,
                Err(_) => bundled,
            };
        }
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
            .map(|p| label(&p.id).to_owned())
            .unwrap_or_else(|| mcu.to_owned());
        Err(format!("此工程需要 {name}, 请先在\"组件管理\"中安装或导入"))
    }

    pub(super) fn check(&mut self) -> Result<String, String> {
        let app = app_dir()?;
        let url = source(&app)?;
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = tmp.path().join("components.json");
        fetch(&url, &path, LIMIT)?;
        let (assets, persist_cache) = if url.as_str() == SOURCE {
            let fetched = signed_assets(&path)?;
            let (merged, kept_newer) = merge_checked_assets(&self.assets, fetched);
            (merged, !kept_newer)
        } else {
            (validate_manifest(read_json(&path)?, &url)?, false)
        };
        if persist_cache {
            let dest = component_cache(&app);
            if let Some(parent) = dest.parent()
                && fs::create_dir_all(parent).is_ok()
                && let Ok(mut cache) = tempfile::NamedTempFile::new_in(parent)
                && let Ok(mut input) = fs::File::open(&path)
                && io::copy(&mut input, &mut cache).is_ok()
            {
                let _ = cache.persist(dest);
            }
        }
        self.assets = assets;
        self.checked = true;
        self.refresh();
        let n = self.rows.iter().filter(|r| r["available"] == true).count();
        let missing_online = self.rows.iter().any(|r| {
            r["ready"] != true
                && r["available"] != true
                && r["version"].as_str().is_some_and(|v| !v.is_empty())
        });
        Ok(if n > 0 {
            format!("有 {n} 个组件可以下载")
        } else if missing_online {
            "当前暂无可下载的兼容在线组件".into()
        } else {
            "在线组件均为最新版本".into()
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
            && (self
                .root
                .join("master/m2_rtcode/catalog/project_options.json")
                .is_file()
                || self.root.join("catalog/project_options.json").is_file());
        let reg = crate::platforms::registry();
        let mut sdk_roots = BTreeMap::new();
        if self.ready.contains("codebase") {
            sdk_roots.insert("codebase", codebase);
        }
        for platform in &reg.platforms {
            let sdk = if let Some(dir) = paths::configured_sdk(&platform.id) {
                crate::compiler::sdk::validate_for_platform(platform, &dir).map(Some)
            } else if dev || platform.backend == crate::platforms::Backend::Generic {
                match platform.backend {
                    crate::platforms::Backend::Stm32h7 => {
                        crate::compiler::sdk::cube_sdk(&self.root).map(Some)
                    }
                    crate::platforms::Backend::Hpm5e => {
                        crate::compiler::sdk::hpm_sdk(&self.root).map(Some)
                    }
                    crate::platforms::Backend::Generic => {
                        crate::compiler_generic::sdk(&self.root, platform)
                    }
                }
            } else {
                continue;
            };
            if let Ok(root) = sdk {
                self.ready.insert(platform.id.clone());
                if let Some(root) = root {
                    sdk_roots.insert(platform.id.as_str(), root);
                }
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
        let extra = reg
            .platforms
            .iter()
            .filter(|p| !COMPONENTS.iter().any(|(id, _)| *id == p.id))
            .filter(|p| {
                p.build
                    .as_ref()
                    .is_some_and(|b| b.sdk_environment.is_some() || b.sdk_directory.is_some())
            })
            .map(|p| (p.id.as_str(), format!("{} SDK", p.name)))
            .collect::<Vec<_>>();
        for (id, label) in COMPONENTS
            .into_iter()
            .chain(extra.iter().map(|(id, name)| (*id, name.as_str())))
        {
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
                    version: rt_shared::updates::Store::installed()
                        .and_then(|s| s.status().ok())
                        .map(|s| s.active.to_string())
                        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into()),
                    sha256: String::new(),
                }
            } else {
                let configured = path.filter(|p| p.is_dir());
                let recorded = if configured.is_some() {
                    config.components.get(id).cloned()
                } else {
                    serde_json::from_value(bundled[id].clone()).ok()
                };
                let resolved = match configured.or_else(|| sdk_roots.get(id)) {
                    Some(root) => import::component_version(id, root, recorded),
                    None => recorded,
                };
                resolved.unwrap_or_else(|| ComponentVersion {
                    version: if configured.is_some() {
                        "本地导入"
                    } else {
                        "本机已安装"
                    }
                    .into(),
                    sha256: String::new(),
                })
            };
            let available = asset.is_some_and(|asset| {
                if id == "app" {
                    semver::Version::parse(&asset.version).ok()
                        > semver::Version::parse(&installed.version).ok()
                } else {
                    if id == "codebase"
                        && let (Ok(asset_ver), Ok(app_ver)) = (
                            semver::Version::parse(&asset.version),
                            semver::Version::parse(env!("CARGO_PKG_VERSION")),
                        )
                        && asset_ver < app_ver
                    {
                        return false;
                    }
                    if ready
                        && let (Ok(asset_ver), Ok(inst_ver)) = (
                            semver::Version::parse(&asset.version),
                            semver::Version::parse(&installed.version),
                        )
                        && asset_ver < inst_ver
                    {
                        return false;
                    }
                    !asset.sha256.eq_ignore_ascii_case(&installed.sha256)
                }
            });
            let mut previous = None;
            let versions = config
                .saved_versions(id)
                .into_iter()
                .map(|item| {
                    let saved = import::component_version(id, &item.root, item.version.clone())
                        .unwrap_or_else(|| ComponentVersion {
                            version: "本地导入".into(),
                            sha256: String::new(),
                        });
                    if config.previous.get(id).is_some_and(|p| p.root == item.root) {
                        previous = Some(saved.version.clone());
                    }
                    let online =
                        asset.is_some_and(|a| a.sha256.eq_ignore_ascii_case(&saved.sha256));
                    json!({"value":item.key(id), "label":saved.version,
                       "note":if saved.sha256.is_empty() { "本地" } else { "已安装" },
                       "latest":online})
                })
                .collect::<Vec<_>>();
            self.rows.push(json!({
                "id":id, "label":label, "ready":ready, "installed":installed.version, "versions":versions,
                "local": ready && installed.sha256.is_empty(),
                "previous":previous,
                "version":asset.map(|a|a.version.as_str()), "size":asset.map(|a|a.size), "available":available
            }));
        }
    }

    pub(super) fn import_local(&mut self, id: &str, source: &Path) -> Result<String, String> {
        if id == "app" || !self.rows.iter().any(|r| r["id"] == id) {
            return Err("请选择有效的构建组件".into());
        }
        import::install_component(id, source, self.known_version(id, source))
    }

    fn known_version(&self, id: &str, source: &Path) -> Option<ComponentVersion> {
        self.assets
            .get(id)
            .filter(|asset| {
                source
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == asset.size)
            })
            .filter(|asset| verify(source, asset).is_ok())
            .map(|asset| ComponentVersion {
                version: asset.version.clone(),
                sha256: asset.sha256.clone(),
            })
    }

    pub(super) fn install_batch(&mut self, params: &Value) -> Result<Vec<Value>, String> {
        let items = params["items"]
            .as_array()
            .filter(|a| (1..=32).contains(&a.len()))
            .ok_or("请选择 1 至 32 个组件包")?;
        if !self.checked
            && items
                .iter()
                .any(|item| item.get("path").is_none() && item["component"] != "app")
        {
            let _ = self.check();
        }
        self.refresh();
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut files = std::thread::scope(|scope| {
            let mut pending = BTreeMap::new();
            for item in items {
                let id = item["component"].as_str().unwrap_or("");
                if item.get("path").is_some()
                    || id == "app"
                    || pending.contains_key(id)
                    || !self
                        .rows
                        .iter()
                        .any(|r| r["id"] == id && r["available"] == true)
                {
                    continue;
                }
                let Some(asset) = self.assets.get(id) else {
                    continue;
                };
                let file = temp.path().join(format!("{}.zip", pending.len()));
                pending.insert(
                    id,
                    scope.spawn(move || {
                        fetch(&secure_url(&asset.url)?, &file, asset.size)?;
                        verify(&file, asset)?;
                        Ok::<_, String>(file)
                    }),
                );
            }
            pending
                .into_iter()
                .map(|(id, job)| {
                    (
                        id,
                        job.join().unwrap_or_else(|_| Err("组件下载中断".into())),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        });
        let mut done = std::collections::BTreeSet::new();
        let mut results = Vec::with_capacity(items.len());
        for item in items {
            let mut id = item["component"].as_str().unwrap_or("").to_owned();
            let result = (|| -> Result<(), String> {
                if id == "app" {
                    return Err("请通过版本列表更新工作台 (RTStudio)".into());
                }
                let source = match item.get("path") {
                    Some(v) => {
                        PathBuf::from(v.as_str().filter(|s| !s.is_empty()).ok_or("请选择安装包")?)
                    }
                    None => files
                        .remove(id.as_str())
                        .ok_or("该组件没有可安装的更新或已选择")??,
                };
                if id.is_empty() {
                    import::install_detected(&source, |detected| {
                        id = detected.to_owned();
                        if done.contains(&id) {
                            return Err("本批次已安装同一组件".into());
                        }
                        Ok(self.known_version(&id, &source))
                    })?;
                } else {
                    if done.contains(&id) {
                        return Err("本批次已安装同一组件".into());
                    }
                    self.import_local(&id, &source)?;
                }
                done.insert(id.clone());
                Ok(())
            })();
            let name = if id.is_empty() {
                item["path"]
                    .as_str()
                    .and_then(|s| Path::new(s).file_name()?.to_str())
                    .unwrap_or("安装包")
            } else {
                label(&id)
            };
            results.push(
                json!({"component":id,"label":name,"ok":result.is_ok(),"error":result.err()}),
            );
        }
        self.refresh();
        Ok(results)
    }

    pub(super) fn download(&mut self, id: &str) -> Result<String, String> {
        if !self.checked {
            let _ = self.check();
        }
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
                "下载已校验, 请关闭 RTStudio 和命令行工具后运行 {}",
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
        json!({"schemaVersion":1, "components":{"codebase":{
            "version":"2.7.1","size":3,"sha256":format!("{:x}", Sha256::digest(b"abc")),
            "url":"https://example.com/a/codebase.zip"
        }}})
    }

    #[test]
    fn bundled_components_are_signed_and_tampering_is_rejected() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("catalog/components.json");
        let assets = signed_assets(&path).unwrap();
        assert_eq!(
            assets.keys().map(String::as_str).collect::<Vec<_>>(),
            ["codebase", "hpm5e", "stm32h7"]
        );
        let temp = tempfile::tempdir().unwrap();
        let mut signed = read_json(&path).unwrap();
        signed["body"] = json!("e30=");
        let bad = temp.path().join("bad.json");
        fs::write(&bad, signed.to_string()).unwrap();
        assert!(signed_assets(&bad).is_err());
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

    #[test]
    fn older_online_codebase_asset_is_not_offered_as_available_update() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut updates = Updates {
            root: repo_root,
            ..Updates::default()
        };
        updates.assets.insert(
            "codebase".into(),
            Asset {
                version: "0.0.1".into(),
                sha256: "4e41a0bfe2299fdb6cddce488c4be85e8c5e3e418d34f8eb0ba610aa114934bd".into(),
                size: 477438,
                url: "https://github.com/huigang39/ABD-FOC-Releases/releases/download/v0.0.1/ABD-FOC-Codebase-0.0.1.zip".into(),
            },
        );
        updates.refresh();
        let row = updates
            .rows
            .iter()
            .find(|r| r["id"] == "codebase")
            .expect("codebase row");
        assert_eq!(row["available"], false);
    }

    #[test]
    fn checking_older_online_manifest_never_downgrades_newer_bundled_asset() {
        let mut existing = BTreeMap::new();
        existing.insert(
            "codebase".into(),
            Asset {
                version: "0.0.2".into(),
                sha256: "b".repeat(64),
                size: 500,
                url: "https://github.com/huigang39/ABD-FOC-Releases/releases/download/v0.0.2/ABD-FOC-Codebase-0.0.2.zip".into(),
            },
        );
        let mut older = BTreeMap::new();
        older.insert(
            "codebase".into(),
            Asset {
                version: "0.0.1".into(),
                sha256: "a".repeat(64),
                size: 400,
                url: "https://github.com/huigang39/ABD-FOC-Releases/releases/download/v0.0.1/ABD-FOC-Codebase-0.0.1.zip".into(),
            },
        );
        let (merged, kept_newer) = merge_checked_assets(&existing, older);
        assert!(kept_newer);
        assert_eq!(merged["codebase"].version, "0.0.2");

        let mut same_ver_new_hash = BTreeMap::new();
        same_ver_new_hash.insert(
            "codebase".into(),
            Asset {
                version: "0.0.2".into(),
                sha256: "c".repeat(64),
                size: 510,
                url: "https://github.com/huigang39/ABD-FOC-Releases/releases/download/v0.0.2/ABD-FOC-Codebase-0.0.2.zip".into(),
            },
        );
        let (merged_same, kept_same) = merge_checked_assets(&existing, same_ver_new_hash);
        assert!(!kept_same);
        assert_eq!(merged_same["codebase"].sha256, "c".repeat(64));
    }
}
