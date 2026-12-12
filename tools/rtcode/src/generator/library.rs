use super::{array, contracts, text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};
pub struct Library {
    root: PathBuf,
    pub manifest: Value,
    pub identity: Value,
}
impl Library {
    pub fn locate(workspace: &Path, assets: &Path) -> PathBuf {
        let configured = crate::paths::resolve_codebase(workspace);
        if configured.join("library.json").is_file() {
            return configured;
        }
        let bundled = assets.join("codebase");
        if bundled.join("library.json").is_file() {
            return bundled;
        }
        if assets.join("library.json").is_file() {
            return assets.to_path_buf();
        }
        if let Some(source) = assets.parent().and_then(Path::parent) {
            let library = source.join("codebase");
            if library.join("library.json").is_file() {
                return library;
            }
        }
        configured
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        let root =
            std::fs::canonicalize(root).map_err(|error| format!("C 代码库不存在: {error}"))?;
        let manifest_bytes = std::fs::read(root.join("library.json"))
            .map_err(|error| format!("无法读取 C 代码库 manifest: {error}"))?;
        if manifest_bytes.len() > 8 * 1024 * 1024 {
            return Err("C 代码库 manifest 超过大小限制".into());
        }
        let manifest: Value = serde_json::from_slice(&manifest_bytes)
            .map_err(|error| format!("C 代码库 manifest 无效: {error}"))?;
        if manifest["schemaVersion"] != 1
            || text(&manifest["id"]).is_empty()
            || text(&manifest["version"]).is_empty()
            || manifest["language"] != "c99"
        {
            return Err("不支持的 C 代码库版本或格式".into());
        }
        let modules = manifest["modules"]
            .as_array()
            .filter(|modules| !modules.is_empty() && modules.len() <= 128)
            .ok_or("C 代码库必须包含模块列表")?;
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        let mut paths = BTreeSet::new();
        for header in array(&manifest["sharedHeaders"]) {
            paths.insert(text(header).to_string());
        }
        for module in modules {
            let id = text(&module["id"]);
            let name = text(&module["name"]);
            if id.is_empty()
                || !ids.insert(id)
                || !names.insert(name)
                || !contracts::c_identifier(name)
                || !contracts::c_identifier(text(&module["base"]))
                || !matches!(
                    text(&module["layer"]),
                    "hardware" | "algorithm" | "application"
                )
                || text(&module["version"]).is_empty()
                || !module["implemented"].is_boolean()
            {
                return Err("C 代码库模块标识, 层级或版本无效".into());
            }
            if module["implemented"] == true {
                if !array(&module["sources"]).contains(&module["primarySource"])
                    || array(&module["headers"]).is_empty()
                {
                    return Err(format!("{id} 缺少主源码或头文件"));
                }
                for role in ["input", "output", "state"] {
                    contracts::render(&module["contracts"][role])?;
                }
            }
            for key in ["sources", "headers"] {
                for path in array(&module[key]) {
                    paths.insert(text(path).to_string());
                }
            }
            if let Some(path) = module["headerTemplate"].as_str() {
                paths.insert(path.to_string());
            }
        }
        let mut target_ids = HashSet::new();
        for target in array(&manifest["targets"]) {
            if text(&target["id"]).is_empty()
                || !target_ids.insert(text(&target["id"]))
                || text(&target["version"]).is_empty()
            {
                return Err("C 代码库目标标识或版本无效".into());
            }
        }
        for entry in array(&manifest["targetFiles"]) {
            if !target_ids.contains(text(&entry["target"]))
                || !matches!(
                    text(&entry["layer"]),
                    "hardware" | "algorithm" | "application"
                )
            {
                return Err("C 代码库目标文件所属目标或层级无效".into());
            }
            Self::relative(text(&entry["destination"]))?;
            paths.insert(text(&entry["source"]).to_string());
        }
        let mut library = Self {
            root,
            manifest,
            identity: Value::Null,
        };
        for module in array(&library.manifest["modules"]) {
            if let Some(template) = module["headerTemplate"].as_str() {
                let definitions = ["input", "output", "state"]
                    .iter()
                    .map(|role| contracts::render(&module["contracts"][role]))
                    .collect::<Result<Vec<_>, _>>()?
                    .join("\n");
                let expected = library
                    .read_text(template)?
                    .replace("@CONTRACTS@", &definitions);
                if expected != library.read_text(text(&module["headers"][0]))? {
                    return Err(format!(
                        "{} 的公开头文件与模板/契约不一致, 请同步代码库 ABI",
                        text(&module["id"])
                    ));
                }
            }
        }
        let mut hasher = Sha256::new();
        hasher.update(b"ABD-C-LIBRARY-1\0");
        hasher.update(&manifest_bytes);
        let mut files = Vec::new();
        for path in paths {
            let data = library.read(&path)?;
            hasher.update((path.len() as u64).to_le_bytes());
            hasher.update(path.as_bytes());
            hasher.update((data.len() as u64).to_le_bytes());
            hasher.update(&data);
            files.push(json!({"path":path,"size":data.len(),"sha256":format!("{:x}",Sha256::digest(&data))}));
        }
        library.identity = json!({"id":library.manifest["id"],"version":library.manifest["version"],"sha256":format!("{:x}",hasher.finalize()),"files":files});
        Ok(library)
    }
    pub fn read(&self, relative: &str) -> Result<Vec<u8>, String> {
        let relative = Self::relative(relative)?;
        let path = std::fs::canonicalize(self.root.join(relative))
            .map_err(|error| format!("{}: {error}", relative.display()))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err("C 代码库文件路径越界".into());
        }
        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
            return Err("C 代码库单个文件超过大小限制".into());
        }
        std::fs::read(path).map_err(|e| e.to_string())
    }
    pub fn read_text(&self, relative: &str) -> Result<String, String> {
        String::from_utf8(self.read(relative)?).map_err(|_| "C 代码库源码必须为 UTF-8".into())
    }

    pub fn module_source(&self, module: &Value) -> Result<String, String> {
        array(&module["sources"])
            .iter()
            .map(|path| self.read_text(text(path)))
            .collect::<Result<Vec<_>, _>>()
            .map(|sources| sources.join("\n"))
    }
    fn relative(relative: &str) -> Result<&Path, String> {
        let path = Path::new(relative);
        if path.as_os_str().is_empty()
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("C 代码库文件路径必须位于库目录内".into());
        }
        Ok(path)
    }
    pub fn target_files(&self, id: &str) -> Result<Vec<&Value>, String> {
        fn visit<'a>(
            library: &'a Library,
            id: &str,
            visiting: &mut HashSet<String>,
            result: &mut Vec<&'a Value>,
        ) -> Result<(), String> {
            if !visiting.insert(id.to_string()) {
                return Err("C 代码库目标继承存在循环".into());
            }
            let target = array(&library.manifest["targets"])
                .iter()
                .find(|target| target["id"] == id)
                .ok_or_else(|| format!("C 代码库没有目标 {id}"))?;
            for parent in array(&target["inherits"]) {
                visit(library, text(parent), visiting, result)?;
            }
            for entry in array(&library.manifest["targetFiles"])
                .iter()
                .filter(|entry| entry["target"] == id)
            {
                result.retain(|previous| previous["destination"] != entry["destination"]);
                result.push(entry);
            }
            visiting.remove(id);
            Ok(())
        }
        let mut result = Vec::new();
        visit(self, id, &mut HashSet::new(), &mut result)?;
        Ok(result)
    }
    pub fn copy_target(&self, id: &str, destination: &Path) -> Result<(), String> {
        for file in self.target_files(id)? {
            super::write(
                &destination.join(Self::relative(text(&file["destination"]))?),
                self.read(text(&file["source"]))?,
            )?;
        }
        Ok(())
    }
}
