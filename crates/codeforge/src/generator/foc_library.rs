use super::foc::TARGET;
use super::{array, text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

pub(super) struct Library {
    root: PathBuf,
    pub manifest: Value,
    pub identity: Value,
}

impl Library {
    pub fn path(&self, relative: &str) -> Result<PathBuf, String> {
        if relative.is_empty()
            || Path::new(relative)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("新代码库文件必须使用库内相对路径。".into());
        }
        let path = self
            .root
            .join(relative)
            .canonicalize()
            .map_err(|error| format!("新代码库文件 {relative} 无法读取：{error}"))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err("新代码库文件越出库目录。".into());
        }
        Ok(path)
    }
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("最小 FOC 新代码库不存在：{error}"))?;
        let bytes = std::fs::read(root.join("library.json"))
            .map_err(|error| format!("最小 FOC 清单无法读取：{error}"))?;
        if bytes.len() > 1024 * 1024 {
            return Err("最小 FOC 代码库清单过大。".into());
        }
        let manifest: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("最小 FOC 清单无效：{error}"))?;
        if text(&manifest["id"]).is_empty()
            || text(&manifest["version"]).is_empty()
            || manifest["files"]
                .as_array()
                .is_none_or(|files| files.is_empty() || files.len() > 128)
        {
            return Err("最小 FOC 清单缺少版本或文件。".into());
        }
        let mut library = Self {
            root,
            manifest,
            identity: Value::Null,
        };
        let mut paths = BTreeSet::new();
        for file in array(&library.manifest["files"]) {
            let path = text(&file["path"]);
            let id = text(&file["moduleId"]);
            let roots: Vec<&str> = match id {
                "runtime" => vec!["application/runtime"],
                "common" => vec!["common"],
                _ => array(&rtcore::configuration::module(id)["firmware"]["sourceRoots"])
                    .iter()
                    .map(text)
                    .collect(),
            };
            if !paths.insert(path.to_owned())
                || !matches!(
                    Path::new(path).extension().and_then(|s| s.to_str()),
                    Some("c" | "h" | "ld" | "sct" | "s")
                )
                || !roots
                    .iter()
                    .any(|root| path.starts_with(&format!("{root}/")))
                || !matches!(
                    text(&file["layer"]),
                    "hardware" | "algorithm" | "application" | "foc" | "app"
                )
                || !matches!(
                    text(&file["feature"]),
                    "" | "speed" | "board-common" | "stm32h745-neo" | "hpm5e3y-ytd" | "ethercat"
                )
            {
                return Err(format!("最小 FOC 文件归属或条件无效：{path}"));
            }
        }
        fn inventory(
            root: &Path,
            directory: &Path,
            result: &mut BTreeSet<String>,
        ) -> Result<(), String> {
            for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                    inventory(root, &path, result)?;
                } else if matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("c" | "h" | "ld" | "sct" | "s")
                ) {
                    result.insert(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
            Ok(())
        }
        let mut actual = BTreeSet::new();
        inventory(&library.root, &library.root, &mut actual)?;
        if actual != paths {
            return Err(format!(
                "代码库清单与源码不一致；未登记：{:?}；文件缺失：{:?}",
                actual.difference(&paths).collect::<Vec<_>>(),
                paths.difference(&actual).collect::<Vec<_>>()
            ));
        }
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let schema =
            serde_json::to_vec(rtcore::configuration::catalog()).map_err(|e| e.to_string())?;
        digest.update(&schema);
        for path in paths {
            digest.update(path.as_bytes());
            digest.update([0]);
            digest.update(std::fs::read(library.path(&path)?).map_err(|error| error.to_string())?);
            digest.update([0]);
        }
        library.identity = json!({"id":library.manifest["id"],"version":library.manifest["version"],"sha256":format!("{:x}",digest.finalize()),"pipeline":TARGET});
        Ok(library)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_has_one_canonical_module_owner() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase");
        let library = Library::open(&source).unwrap();
        let temporary = std::env::temp_dir().join(format!("abd-library-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temporary).unwrap();
        for file in array(&library.manifest["files"]) {
            let path = text(&file["path"]);
            let destination = temporary.join(path);
            std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
            std::fs::copy(library.path(path).unwrap(), destination).unwrap();
        }
        let write_manifest = |manifest: &Value| {
            std::fs::write(
                temporary.join("library.json"),
                serde_json::to_vec(manifest).unwrap(),
            )
            .unwrap();
        };
        write_manifest(&library.manifest);
        assert!(Library::open(&temporary).is_ok());
        let mut wrong = library.manifest.clone();
        wrong["files"][0]["moduleId"] = json!("app-fault");
        write_manifest(&wrong);
        assert!(Library::open(&temporary).err().unwrap().contains("归属"));
        write_manifest(&library.manifest);
        std::fs::write(temporary.join("forgotten.c"), "void forgotten(void) {}\n").unwrap();
        assert!(
            Library::open(&temporary)
                .err()
                .unwrap()
                .contains("forgotten.c")
        );
        std::fs::remove_dir_all(temporary).unwrap();
    }
}
