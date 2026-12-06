use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_SOURCE: &str =
    "https://github.com/huigang39/abd_foc/releases/latest/download/latest.json";
pub const PLATFORM: &str = "windows-x86_64";
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
pub const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    version: String,
    #[serde(default)]
    notes: String,
    platforms: BTreeMap<String, Artifact>,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    pub notes: String,
    pub artifact: Artifact,
}

pub fn validate_url(value: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(value.trim()).map_err(|_| "更新地址格式不正确。")?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err("更新地址必须使用 HTTPS。".into());
    }
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err("更新地址不能包含用户名、密码或片段标记。".into());
    }
    Ok(url)
}

impl Artifact {
    pub fn validate(&self) -> Result<(), String> {
        validate_url(&self.url)?;
        if self.size == 0 || self.size > MAX_INSTALLER_BYTES {
            return Err("更新安装包的大小无效。".into());
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("更新信息缺少有效的 SHA-256 校验值。".into());
        }
        Ok(())
    }
}

pub fn parse(bytes: &[u8], current: &str) -> Result<Option<Release>, String> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("更新信息过大。".into());
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|e| format!("无法读取更新信息：{e}"))?;
    if manifest.schema_version != 1 {
        return Err("更新信息的格式版本不受支持。".into());
    }
    let version =
        Version::parse(manifest.version.trim_start_matches('v')).map_err(|_| "更新版本号无效。")?;
    let current = Version::parse(current).map_err(|_| "当前应用版本号无效。")?;

    if !version.pre.is_empty() || !version.cmp_precedence(&current).is_gt() {
        return Ok(None);
    }
    let mut artifact = manifest
        .platforms
        .get(PLATFORM)
        .cloned()
        .ok_or("该版本没有提供 Windows x64 安装包。")?;
    artifact.validate()?;
    artifact.sha256.make_ascii_lowercase();
    Ok(Some(Release {
        version,
        notes: manifest.notes,
        artifact,
    }))
}
