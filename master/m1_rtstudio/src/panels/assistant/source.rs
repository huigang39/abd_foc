use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const LIMIT: u64 = 2 * 1024 * 1024;
pub fn discover(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|p| {
            p.join("master/m2_rtcode/catalog/project_options.json")
                .is_file()
                && p.join("slave/library.json").is_file()
        })
        .map(Path::to_owned)
}
fn allowed(name: &str, write: bool) -> bool {
    let Some((dir, _)) = name.split_once('/') else {
        return false;
    };
    if name.len() > 320
        || name.split('/').any(|p| {
            p.is_empty()
                || p.starts_with('.')
                || p.ends_with([' ', '.'])
                || p.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                || p.chars().any(char::is_control)
                || matches!(
                    p,
                    "build" | "target" | "vendor" | "devices" | "data" | "node_modules"
                )
        })
    {
        return false;
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match dir {
        "slave" => matches!(
            ext.as_str(),
            "h" | "c" | "cpp" | "hpp" | "inc" | "ld" | "s" | "sct" | "json" | "md" | "txt"
        ),
        "test" => name.starts_with("test/t2_slave/") && matches!(ext.as_str(), "c" | "h"),
        "master" => {
            name == "master/workbench/ui.json"
                || name.starts_with("master/m2_rtcode/catalog/extensions/") && ext == "md"
                || ext == "json"
                    && (name.starts_with("master/shared/catalog/platforms/")
                        || ["extensions", "mcus", "boards", "actuators"]
                            .iter()
                            .any(|sub| {
                                name.starts_with(&format!("master/m2_rtcode/catalog/{sub}/"))
                            }))
                || !write
                    && ((ext == "rs" && name.contains("/src/"))
                        || (name.starts_with("master/workbench/") && ext == "json")
                        || (name.starts_with("master/m2_rtcode/catalog/") && ext == "json")
                        || (name.starts_with("master/shared/catalog/") && ext == "json"))
        }
        _ => false,
    }
}

fn resolve(root: &Path, name: &str, write: bool) -> Result<PathBuf, String> {
    if !allowed(name, write) {
        return Err(format!(
            "不允许访问 {name}. 只能修改固件, 声明式扩展和平台目录"
        ));
    }
    let mut path = root.to_owned();
    for part in name.split('/') {
        #[cfg(windows)]
        {
            if rt_shared::fs_util::is_windows_reserved_name(part) {
                return Err("设备路径不可用".into());
            }
        }
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) => {
                #[cfg(windows)]
                if std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0 {
                    return Err("目录联接不可用".into());
                }
                if m.is_symlink()
                    || (!m.is_dir() && !m.is_file())
                    || !path.canonicalize().is_ok_and(|p| p.starts_with(root))
                {
                    return Err("只支持源码库内普通文件".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(root.join(name))
}

fn contents(path: &Path) -> Result<Option<String>, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let m = fs::metadata(path).map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > LIMIT {
        return Err("只支持 2 MiB 以内的 UTF-8 源文件".into());
    }
    fs::read_to_string(path)
        .map(Some)
        .map_err(|e| e.to_string())
}
#[derive(Clone)]
struct Change {
    before: Option<String>,
    after: String,
}

#[derive(Clone, Default)]
pub struct Edits(BTreeMap<String, Change>);

pub struct FileDiff {
    pub path: String,
    pub created: bool,
    pub added: usize,
    pub deleted: usize,
    pub patch: String,
}

impl Edits {
    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn paths(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
    pub fn sides(&self, path: &str) -> Option<(&str, &str)> {
        let change = self.0.get(path)?;
        Some((change.before.as_deref().unwrap_or_default(), &change.after))
    }

    pub fn diff(&self) -> Vec<FileDiff> {
        self.0
            .iter()
            .map(|(name, c)| {
                let old = c.before.as_deref().unwrap_or("");
                let diff = similar::TextDiff::from_lines(old, &c.after);
                let (mut added, mut deleted) = (0, 0);
                for op in diff.ops() {
                    if op.tag() != similar::DiffTag::Equal {
                        added += op.new_range().len();
                        deleted += op.old_range().len();
                    }
                }
                let patch = diff
                    .unified_diff()
                    .context_radius(3)
                    .header(
                        if c.before.is_some() {
                            name
                        } else {
                            "/dev/null"
                        },
                        name,
                    )
                    .to_string();
                FileDiff {
                    path: name.clone(),
                    created: c.before.is_none(),
                    added,
                    deleted,
                    patch,
                }
            })
            .collect()
    }

    pub(super) fn read(&self, root: &Path, path: &str) -> Result<String, String> {
        if let Some(c) = self.0.get(path) {
            return Ok(c.after.clone());
        }
        contents(&resolve(root, path, false)?)?.ok_or_else(|| format!("{path} 不存在"))
    }
    fn replace(&mut self, root: &Path, name: &str, old: &str, new: &str) -> Result<String, String> {
        if self.0.len() >= 64 && !self.0.contains_key(name) {
            return Err("每次最多修改 64 个文件".into());
        }
        if self
            .0
            .keys()
            .any(|k| k != name && k.eq_ignore_ascii_case(name))
        {
            return Err("文件名大小写冲突".into());
        }
        let path = resolve(root, name, true)?;
        let before = match self.0.get(name) {
            Some(c) => c.before.clone(),
            None => contents(&path)?,
        };
        let current = self.0.get(name).map(|c| &c.after).or(before.as_ref());
        let after = match current {
            None if old.is_empty() => new.replace("\r\n", "\n"),
            None => return Err("新建文件时 old 需为空".into()),
            Some(s) => {
                let adapt = |s1: &str| {
                    let n = s1.replace("\r\n", "\n");
                    if s.contains("\r\n") {
                        n.replace('\n', "\r\n")
                    } else {
                        n
                    }
                };
                let old = adapt(old);
                if old.is_empty() || s.matches(&old).take(2).count() != 1 {
                    return Err("old 必须唯一匹配当前内容, 请先读取原文".into());
                }
                s.replacen(&old, &adapt(new), 1)
            }
        };
        if after.trim().is_empty() || after.len() > LIMIT as usize || after.contains('\0') {
            return Err("修改结果为空, 过大或不是文本".into());
        }
        if before.as_ref() == Some(&after) {
            self.0.remove(name);
        } else {
            self.0.insert(name.to_owned(), Change { before, after });
        }
        Ok(format!("已暂存 {name}, 尚未写入"))
    }

    pub fn tool(&mut self, root: &Path, tool: &str, args: &Value) -> Result<String, String> {
        let get = |k: &str| args[k].as_str().ok_or_else(|| format!("缺少 {k}"));
        let path = get("path")?;
        let start = args["start"].as_u64().unwrap_or(1).saturating_sub(1) as usize;
        match tool {
            "studio_edit" => self.replace(root, path, get("old")?, get("new")?),
            "studio_read" => Ok(lines(&self.read(root, path)?, start)),
            "studio_find" => {
                let query = get("query")?;
                let mut names: BTreeSet<String> = self.paths().into_iter().collect();
                for top in [
                    "slave",
                    "master/m2_rtcode/catalog",
                    "master/shared/catalog",
                    "master/workbench",
                    "master",
                    "test/t2_slave",
                ] {
                    if path.starts_with(top) || top.starts_with(path) {
                        visit(root, top, path, &mut names);
                    }
                }
                let mut rows = Vec::new();
                let mut skip = start;
                for name in names.into_iter().filter(|n| n.starts_with(path)) {
                    if query.is_empty() {
                        if skip > 0 {
                            skip -= 1;
                            continue;
                        }
                        rows.push(name);
                    } else if let Ok(s) = self.read(root, &name) {
                        for (i, line) in s.lines().enumerate().filter(|(_, l)| l.contains(query)) {
                            if skip > 0 {
                                skip -= 1;
                                continue;
                            }
                            rows.push(format!(
                                "{name}:{} {}",
                                i + 1,
                                line.trim().chars().take(180).collect::<String>()
                            ));
                            if rows.len() == 80 {
                                break;
                            }
                        }
                    }
                    if rows.len() == 80 {
                        break;
                    }
                }
                if rows.len() == 80 {
                    rows.push(format!("下一页 start={}", start + 81))
                }
                Ok(rows.join("\n"))
            }
            _ => Err("未知源码工具".into()),
        }
    }
    fn json(&self, root: &Path, path: &str) -> Result<Value, String> {
        serde_json::from_str(&self.read(root, path)?).map_err(|e| format!("{path} {e}"))
    }
    pub fn design(&self) -> Result<Option<crate::ui::theme::live::Style>, String> {
        self.0
            .get("master/workbench/ui.json")
            .map(|c| {
                let value = serde_json::from_str(&c.after).map_err(|e| e.to_string())?;
                crate::ui::theme::live::Style::parse(value)
            })
            .transpose()
    }
    pub fn platforms(&self) -> Result<Vec<Value>, String> {
        self.0
            .iter()
            .filter(|(name, _)| name.starts_with("master/shared/catalog/platforms/"))
            .map(|(name, c)| {
                let before = c
                    .before
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok());
                let after: Value =
                    serde_json::from_str(&c.after).map_err(|e| format!("{name} {e}"))?;
                Ok(serde_json::json!({"before":before.as_ref().and_then(|b|b.get("id")),"after":after}))
            })
            .collect()
    }
    pub fn validate(&self, root: &Path) -> Result<(), String> {
        if let Some(style) = self.design()? {
            style.validate_pages(&self.json(root, "master/workbench/workbench.rtstudio.json")?)?;
            if self.0.len() == 1 {
                return Ok(());
            }
        }
        for name in self.0.keys().filter(|n| n.ends_with(".json")) {
            let doc = self.json(root, name)?;
            if let Some(rel) = name.strip_prefix("master/m2_rtcode/catalog/")
                && rel.matches('/').count() != 1
            {
                return Err(format!("{name} 必须直接放在对应的配置目录下"));
            }
            if let Some(rel) = name.strip_prefix("master/shared/catalog/")
                && rel.matches('/').count() != 1
            {
                return Err(format!("{name} 必须直接放在对应的配置目录下"));
            }
            if name.starts_with("master/m2_rtcode/catalog/mcus/")
                && (!doc["prefix"].is_string()
                    || !doc["mcu"].is_string()
                    || !doc["vendor"].is_string()
                    || !doc["cores"].is_array()
                    || !doc["routes"].is_array()
                    || !doc["memory"].is_object())
            {
                return Err(format!("{name} 缺少 MCU 能力, 内核, 引脚或存储布局"));
            }
        }
        let mut names = BTreeSet::new();
        visit(root, "master/m2_rtcode/catalog/extensions", "", &mut names);
        names.extend(
            self.paths()
                .into_iter()
                .filter(|n| n.starts_with("master/m2_rtcode/catalog/extensions/")),
        );
        let mut docs = Vec::new();
        for name in names.iter().filter(|n| n.ends_with(".json")) {
            if name
                .strip_prefix("master/m2_rtcode/catalog/extensions/")
                .is_none_or(|rel| rel.contains('/'))
            {
                return Err("扩展 JSON 应直接放在 master/m2_rtcode/catalog/extensions 下".into());
            }
            let doc = self.json(root, name)?;
            if doc["fields"].as_array().is_some_and(|f| !f.is_empty()) {
                let template = self.json(root, "master/workbench/workbench.rtstudio.json")?;
                if !template["workspaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|w| w["pages"].as_array().into_iter().flatten())
                    .any(|p| p["id"] == doc["page"])
                {
                    return Err(format!("{name} 的配置页不存在"));
                }
            }
            docs.push(doc);
        }
        let config = self.json(root, "master/m2_rtcode/catalog/project_options.json")?;
        rt_shared::model::extensions::validate(
            &docs,
            config["devices"].as_array().map_or(&[][..], Vec::as_slice),
        )?;
        let lib = self.json(root, "slave/library.json")?;
        let files = lib["files"].as_array().ok_or("缺少源码清单 files")?;
        for (name, c) in &self.0 {
            if c.before.is_none()
                && name.starts_with("slave/")
                && matches!(
                    name.rsplit('.').next(),
                    Some("c" | "h" | "s" | "ld" | "sct" | "inc")
                )
                && !files.iter().any(|f| f["path"] == name["slave/".len()..])
            {
                return Err(format!("{name} 尚未注册到 slave/library.json"));
            }
        }
        for doc in &docs {
            let Some(d) = doc.get("device") else { continue };
            if !files.iter().any(|f| {
                f["vendor"] == d["id"]
                    && f["path"].as_str().is_some_and(|n| {
                        n.ends_with(".c") && self.read(root, &format!("slave/{n}")).is_ok()
                    })
            }) {
                return Err(format!("设备 {} 缺少已注册的驱动源文件", d["id"]));
            }
        }
        Ok(())
    }

    pub fn apply(&self, root: &Path) -> Result<(), String> {
        self.validate(root)?;
        for (name, c) in &self.0 {
            if contents(&resolve(root, name, true)?)? != c.before {
                return Err(format!("{name} 已被修改, 请重新生成变更"));
            }
        }
        let mut done = Vec::<(&String, &Change)>::new();
        for (name, c) in &self.0 {
            if let Err(e) = publish(root, name, c.before.as_deref(), &c.after) {
                let mut conflicts = vec![];
                for (n, prev) in done.into_iter().rev() {
                    let result = match &prev.before {
                        Some(base) => publish(root, n, Some(&prev.after), base),
                        None => resolve(root, n, true).and_then(|p| {
                            if contents(&p)?.as_ref() != Some(&prev.after) {
                                return Err("文件已改变".into());
                            }
                            fs::remove_file(p).map_err(|e| e.to_string())
                        }),
                    };
                    if result.is_err() {
                        conflicts.push(n.as_str())
                    }
                }
                return Err(if conflicts.is_empty() {
                    format!("{name} 未写入, {e}")
                } else {
                    format!("{e}, 需检查未能回滚的文件 {}", conflicts.join(", "))
                });
            }
            done.push((name, c));
        }
        Ok(())
    }
}

fn publish(root: &Path, name: &str, expected: Option<&str>, text: &str) -> Result<(), String> {
    let path = resolve(root, name, true)?;
    let dir = path.parent().ok_or("路径无效")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    if contents(&resolve(root, name, true)?)?.as_deref() != expected {
        return Err("文件已改变".into());
    }
    if expected.is_some() {
        file.as_file()
            .set_permissions(
                fs::metadata(&path)
                    .map_err(|e| e.to_string())?
                    .permissions(),
            )
            .map_err(|e| e.to_string())?;
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    }
    .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn visit(root: &Path, dir: &str, prefix: &str, names: &mut BTreeSet<String>) {
    let path = root.join(dir);
    if dir.matches('/').count() > 24 || !path.canonicalize().is_ok_and(|p| p == path) {
        return;
    }
    let Ok(entries) = path.read_dir() else { return };
    for file in entries.flatten() {
        let Some(base) = file.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if base.starts_with('.')
            || matches!(
                base.as_str(),
                "build" | "target" | "vendor" | "node_modules"
            )
        {
            continue;
        }
        let name = format!("{dir}/{base}");
        if !name.starts_with(prefix) && !prefix.starts_with(&name) {
            continue;
        }
        if let Ok(t) = file.file_type() {
            if t.is_dir() {
                visit(root, &name, prefix, names)
            } else if t.is_file() && allowed(&name, false) {
                names.insert(name);
            }
        }
    }
}
pub fn lines(s: &str, start: usize) -> String {
    let mut out = String::new();
    for (i, line) in s.lines().enumerate().skip(start) {
        if i - start >= 160 || out.len() > 16000 {
            out.push_str(&format!("下一页 start={}", i + 1));
            break;
        }
        out.push_str(&format!(
            "{} {}\n",
            i + 1,
            line.chars().take(4096).collect::<String>()
        ));
    }
    out
}
