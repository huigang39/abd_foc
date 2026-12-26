use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::{
    rand::SystemRandom,
    signature::{self, Ed25519KeyPair, KeyPair},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const REQUIRED: [&str; 6] = [
    "rtstudio.exe",
    "rtcode.exe",
    "rtlink.exe",
    "rtscope.exe",
    "catalog/project_options.json",
    "catalog/ui.json",
];
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Signed {
    body: String,
    signature: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Release {
    schema: u32,
    platform: String,
    repository: String,
    pub version: Version,
    archive: String,
    pub size: u64,
    sha256: String,
    files: BTreeMap<String, String>,
}
pub(super) fn archive_name(version: &Version) -> String {
    format!("ABD-FOC-{version}-windows-x64.zip")
}
impl Release {
    pub fn archive_name(&self) -> &str {
        &self.archive
    }
}
pub(super) fn decode(s: &str) -> Result<Vec<u8>> {
    STANDARD.decode(s).map_err(err)
}
fn key(path: &Path) -> Result<Ed25519KeyPair> {
    Ed25519KeyPair::from_pkcs8(&limited(path, 8192)?).map_err(err)
}
pub fn create_key(path: &Path) -> Result<()> {
    let der = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(err)?;
    let mut file = fs::File::create_new(path).map_err(err)?;
    file.write_all(der.as_ref()).map_err(err)?;
    file.sync_all().map_err(err)
}
pub fn public_key(path: &Path) -> Result<String> {
    Ok(STANDARD.encode(key(path)?.public_key().as_ref()))
}

const COMPONENT_KEY: &str = "vzlkhBXHBeLcP4NO4IhDrWLUwMcYMvWChoBbG9ePqCk=";
const COMPONENT_DOMAIN: &[u8] = b"ABD-FOC components v1\0";

pub fn sign_components(input: &Path, output: &Path, secret: &Path) -> Result<()> {
    let raw = limited(input, 128 * 1024)?;
    let message = [COMPONENT_DOMAIN, &raw].concat();
    let data = serde_json::to_vec(&Signed {
        body: STANDARD.encode(&raw),
        signature: STANDARD.encode(key(secret)?.sign(&message).as_ref()),
    })
    .map_err(err)?;
    verify_components(&data)?;
    atomic(output, &data)
}

pub fn verify_components(bytes: &[u8]) -> Result<Vec<u8>> {
    let signed: Signed = serde_json::from_slice(bytes).map_err(|_| "无法解析组件清单")?;
    let raw = decode(&signed.body)?;
    signature::UnparsedPublicKey::new(&signature::ED25519, decode(COMPONENT_KEY)?)
        .verify(
            &[COMPONENT_DOMAIN, &raw].concat(),
            &decode(&signed.signature)?,
        )
        .map_err(|_| "组件清单签名无效")?;
    Ok(raw)
}

pub(super) fn valid_name(name: &str) -> bool {
    (REQUIRED.contains(&name)
        || name == "rtcloud.exe"
        || name == "rtcloud"
        || name == "THIRD-PARTY-NOTICES.md"
        || name.starts_with("licenses/")
        || (name.starts_with("master/m2_rtcode/catalog/")
            || name.starts_with("master/shared/catalog/")
            || name.starts_with("master/workbench/")
            || name.starts_with("catalog/"))
            && name.ends_with(".json"))
        && !name.contains(['\\', ':', '\0'])
        && name.len() < 512
        && name.split('/').all(|s| {
            !s.is_empty()
                && !s.ends_with(['.', ' '])
                && !crate::fs_util::is_windows_reserved_name(s)
        })
}
fn digest(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut fs::File::open(path).map_err(err)?, &mut h).map_err(err)?;
    Ok(format!("{:x}", h.finalize()))
}
fn tree(dir: &Path, base: &Path, files: &mut BTreeMap<String, String>) -> Result<()> {
    for item in fs::read_dir(dir).map_err(err)? {
        let entry = item.map_err(err)?;
        let p = entry.path();
        let kind = entry.file_type().map_err(err)?;
        if kind.is_symlink() {
            return Err("发布目录中发现链接".into());
        }
        if kind.is_dir() {
            tree(&p, base, files)?;
            continue;
        }
        let name = p
            .strip_prefix(base)
            .map_err(err)?
            .to_str()
            .ok_or("文件名无效")?
            .replace('\\', "/");
        if name == FEED || name == ROOT_FILE {
            continue;
        }
        if !kind.is_file() || !valid_name(&name) {
            return Err(format!("发布目录中含有未允许的文件 {name}"));
        }
        files.insert(name, digest(&p)?);
    }
    Ok(())
}
fn validate(doc: &Release) -> Result<()> {
    let mut unique = BTreeSet::new();
    if doc.schema != 1
        || doc.platform != CHANNEL
        || !repo_ok(&doc.repository)
        || doc.archive != archive_name(&doc.version)
        || !doc.version.build.is_empty()
        || doc.version.to_string().len() > 64
        || !(1..=MAX_APP).contains(&doc.size)
        || doc.files.len() > 10000
        || REQUIRED.iter().any(|&n| !doc.files.contains_key(n))
        || doc
            .files
            .keys()
            .any(|s| !valid_name(s) || !unique.insert(s.to_lowercase()))
    {
        return Err("应用包不完整或版本不兼容".into());
    }
    Ok(())
}
pub fn publish(dir: &Path, out: &Path, repo: &str, version: &str, secret: &Path) -> Result<()> {
    let signer = key(secret)?;
    let version = Version::parse(version).map_err(err)?;
    let mut files = BTreeMap::new();
    tree(dir, dir, &mut files)?;
    let mut doc = Release {
        schema: 1,
        platform: CHANNEL.into(),
        repository: repo.into(),
        archive: archive_name(&version),
        version: version.clone(),
        size: 1,
        sha256: String::new(),
        files,
    };
    validate(&doc)?;
    fs::create_dir_all(out).map_err(err)?;
    let zip = out.join(doc.archive_name());
    let mut writer = ZipWriter::new(fs::File::create(&zip).map_err(err)?);
    for name in doc.files.keys() {
        writer
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .map_err(err)?;
        io::copy(
            &mut fs::File::open(dir.join(name)).map_err(err)?,
            &mut writer,
        )
        .map_err(err)?;
    }
    writer.finish().map_err(err)?.sync_all().map_err(err)?;
    doc.size = fs::metadata(&zip).map_err(err)?.len();
    doc.sha256 = digest(&zip)?;
    validate(&doc)?;
    let raw = serde_json::to_vec(&doc).map_err(err)?;
    let signed = Signed {
        body: STANDARD.encode(&raw),
        signature: STANDARD.encode(signer.sign(&raw).as_ref()),
    };
    let bytes = serde_json::to_vec(&signed).map_err(err)?;
    if bytes.len() as u64 > MAX_FEED {
        return Err("应用清单过大".into());
    }
    atomic(&out.join(FEED), &bytes)?;
    let root = Root {
        schema: 1,
        version,
        repository: repo.into(),
        public_key: public_key(secret)?,
    };
    atomic(
        &dir.join(ROOT_FILE),
        &serde_json::to_vec_pretty(&root).map_err(err)?,
    )
}
impl Store {
    pub(super) fn decode_release(&self, bytes: &[u8]) -> Result<Release> {
        let s: Signed = serde_json::from_slice(bytes).map_err(|_| "无法解析发布清单")?;
        let raw = decode(&s.body)?;
        signature::UnparsedPublicKey::new(&signature::ED25519, decode(&self.root.public_key)?)
            .verify(&raw, &decode(&s.signature)?)
            .map_err(|_| "发布签名无效")?;
        let doc: Release = serde_json::from_slice(&raw).map_err(err)?;
        validate(&doc)?;
        if doc.repository != self.root.repository {
            return Err("更新包不属于当前发布源".into());
        }
        Ok(doc)
    }
    pub(super) fn verified(&self, v: &Version) -> Result<PathBuf> {
        if *v == self.root.version {
            return Ok(self.base.clone());
        }
        let dir = self.home.join(v.to_string());
        if dir.join(ROOT_FILE).exists() {
            return Err("更新包包含额外的启动配置".into());
        }
        let doc = self.decode_release(&limited(&dir.join(FEED), MAX_FEED)?)?;
        let mut files = BTreeMap::new();
        tree(&dir, &dir, &mut files)?;
        if doc.version != *v || files != doc.files {
            return Err("程序文件校验不通过".into());
        }
        Ok(dir)
    }
    pub(super) fn cached_release(&self, doc: &Release, data: &[u8]) -> Result<bool> {
        let dest = self.home.join(doc.version.to_string());
        if !dest.try_exists().map_err(err)? {
            return Ok(false);
        }
        self.tracker.phase(Phase::VerifyLocal);
        if limited(&dest.join(FEED), MAX_FEED)? != data {
            return Err("同版本文件与原发布内容不一致".into());
        }
        self.verified(&doc.version)?;
        Ok(true)
    }
    pub(super) fn unpack(&self, data: &[u8], archive: &Path) -> Result<Release> {
        self.tracker.phase(Phase::VerifyArchive);
        let doc = self.decode_release(data)?;
        if fs::metadata(archive).map_err(err)?.len() != doc.size || digest(archive)? != doc.sha256 {
            return Err("更新包长度或 SHA-256 不符".into());
        }
        let dest = self.home.join(doc.version.to_string());
        if self.cached_release(&doc, data)? {
            return Ok(doc);
        }
        let stage = tempfile::Builder::new()
            .prefix("staging-")
            .tempdir_in(&self.home)
            .map_err(err)?;
        let mut zip = ZipArchive::new(fs::File::open(archive).map_err(err)?).map_err(err)?;
        if zip.len() != doc.files.len() || zip.has_overlapping_files().map_err(err)? {
            return Err("应用包文件数量或布局异常".into());
        }
        let mut remaining = 1024u64 * 1024 * 1024;
        let total = zip.len();
        for i in 0..total {
            self.tracker.phase(Phase::Extract { done: i, total });
            let entry = zip.by_index(i).map_err(err)?;
            let name = entry.name();
            let expected = doc.files.get(name).ok_or("存在清单外文件")?;
            if !entry.is_file() || entry.is_symlink() || entry.enclosed_name().is_none() {
                return Err("不支持该文件类型".into());
            }
            let path = stage.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
            let mut file = fs::File::create_new(&path).map_err(err)?;
            let size = entry.size();
            remaining = remaining.checked_sub(size).ok_or("解压后超过 1 GiB")?;
            if io::copy(&mut entry.take(size + 1), &mut file).map_err(err)? != size
                || digest(&path)? != *expected
            {
                return Err("解压文件校验失败".into());
            }
        }
        atomic(&stage.path().join(FEED), data)?;
        fs::rename(stage.path(), &dest).map_err(err)?;
        Ok(doc)
    }
}
