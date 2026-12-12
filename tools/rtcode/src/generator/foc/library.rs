use crate::generator::foc::TARGET;
use crate::generator::{array, text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

pub(crate) struct Library {
    root: PathBuf,
    pub manifest: Value,
    pub identity: Value,
}

pub(crate) fn execution_cores<'a>(
    file: &Value,
    assignments: &'a Value,
    primary: &'a str,
    single_core: bool,
) -> BTreeSet<&'a str> {
    let mut cores = BTreeSet::from([primary]);
    if !single_core {
        for module in array(&file["executionModules"]) {
            cores.insert(assignments[text(module)].as_str().unwrap_or(primary));
        }
    }
    cores
}

impl Library {
    pub fn path(&self, relative: &str) -> Result<PathBuf, String> {
        if relative.is_empty()
            || Path::new(relative)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("新代码库文件必须使用库内相对路径".into());
        }
        let path = self
            .root
            .join(relative)
            .canonicalize()
            .map_err(|error| format!("新代码库文件 {relative} 无法读取: {error}"))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err("新代码库文件越出库目录".into());
        }
        Ok(path)
    }
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("最小 FOC 新代码库不存在: {error}"))?;
        let bytes = std::fs::read(root.join("library.json"))
            .map_err(|error| format!("最小 FOC 清单无法读取: {error}"))?;
        if bytes.len() > 1024 * 1024 {
            return Err("最小 FOC 代码库清单过大".into());
        }
        let manifest: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("最小 FOC 清单无效: {error}"))?;
        if text(&manifest["id"]).is_empty()
            || text(&manifest["version"]).is_empty()
            || manifest["files"]
                .as_array()
                .is_none_or(|files| files.is_empty() || files.len() > 4096)
        {
            return Err("最小 FOC 清单缺少版本或文件".into());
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
            let module_path = if id == "bootloader" {
                path
            } else {
                path.strip_prefix("firmware/")
                    .ok_or_else(|| format!("主固件源码必须位于 firmware 目录: {path}"))?
            };
            if let Some(execution) = file.get("distributedExecution")
                && (!path.ends_with(".c")
                    || !matches!(
                        execution.as_str(),
                        Some("participants" | "application" | "communication")
                    ))
            {
                return Err(format!("代码文件的双核执行策略无效: {path}"));
            }
            if let Some(executions) = file.get("executionModules") {
                let mut unique = BTreeSet::new();
                if !path.ends_with(".c")
                    || executions.as_array().is_none_or(|ids| {
                        ids.is_empty()
                            || ids.iter().any(|id| {
                                id.as_str().is_none_or(|id| {
                                    !unique.insert(id)
                                        || !array(&crate::configuration::catalog()["modules"])
                                            .iter()
                                            .any(|module| module["id"] == id)
                                })
                            })
                    })
                {
                    return Err(format!("代码文件的执行模块列表无效: {path}"));
                }
            }
            if let Some(execution) = file.get("executionModule")
                && execution.as_str().is_none_or(|id| {
                    !array(&crate::configuration::catalog()["modules"])
                        .iter()
                        .any(|module| module["id"] == id)
                })
            {
                return Err(format!("代码文件执行模块无效: {path}"));
            }
            let roots: Vec<&str> = match id {
                "common" => vec!["hardware/board/protocol"],
                "bootloader" => vec!["bootloader"],
                "actuator" => vec![
                    crate::module_layout::page_for_module(id)
                        .unwrap()
                        .directory(),
                ],
                _ => array(&crate::configuration::module(id)["firmware"]["sourceRoots"])
                    .iter()
                    .map(text)
                    .collect(),
            };
            if !paths.insert(path.to_owned())
                || !matches!(
                    Path::new(path).extension().and_then(|s| s.to_str()),
                    Some("c" | "h" | "inc" | "ld" | "sct" | "s")
                )
                || !roots
                    .iter()
                    .any(|root| module_path.starts_with(&format!("{root}/")))
                || !matches!(
                    text(&file["layer"]),
                    "hardware" | "algorithm" | "application" | "hw" | "algo" | "app"
                )
                || (!matches!(
                    text(&file["feature"]),
                    "" | "speed"
                        | "board-common"
                        | "ethercat"
                        | "canfd"
                        | "shared-memory"
                        | "bootloader"
                        | "rotor-observer"
                        | "flux-observer"
                        | "sliding-mode-observer"
                        | "sensorless-calibration"
                        | "sound"
                ) && !crate::platforms::registry()
                    .platforms
                    .iter()
                    .any(|p| p.source_feature == text(&file["feature"])))
            {
                return Err(format!("最小 FOC 文件归属或条件无效: {path}"));
            }

            if !matches!(id, "common" | "actuator" | "bootloader") {
                let owner = array(&crate::configuration::catalog()["modules"])
                    .iter()
                    .flat_map(|module| {
                        array(&module["firmware"]["sourceRoots"])
                            .iter()
                            .map(move |root| (text(&module["id"]), text(root)))
                    })
                    .filter(|(_, root)| module_path.starts_with(&format!("{root}/")))
                    .max_by_key(|(_, root)| root.len());
                if owner.is_none_or(|(owner, _)| owner != id) {
                    return Err(format!("代码文件归属与配置模块不一致: {path}"));
                }
                if crate::module_layout::page_for_module(id).is_none() {
                    return Err(format!("代码模块缺少配置页面归属: {id}"));
                }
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
                    Some("c" | "h" | "inc" | "ld" | "sct" | "s")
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
                "代码库清单与源码不一致; 未登记: {:?}; 文件缺失: {:?}",
                actual.difference(&paths).collect::<Vec<_>>(),
                paths.difference(&actual).collect::<Vec<_>>()
            ));
        }
        let fragments: BTreeSet<_> = array(&library.manifest["files"])
            .iter()
            .filter(|file| file["fragment"] == true)
            .map(|file| text(&file["path"]))
            .collect();
        let mut referenced = BTreeSet::new();
        for entry in library.manifest["composition"]
            .as_object()
            .ok_or("代码库缺少源码组合清单")?
            .values()
        {
            for fragment in entry["variants"]
                .as_object()
                .ok_or("源码组合缺少实现选项")?
                .values()
                .filter(|v| !v.is_null())
            {
                let path = fragment.as_str().ok_or("源码片段路径无效")?;
                if !fragments.contains(path) {
                    return Err(format!("源码组合引用未登记的实现片段: {path}"));
                }
                referenced.insert(path);
            }
        }
        if referenced != fragments {
            return Err("代码库包含未参与组合的实现片段".into());
        }
        crate::generator::source_composition::Composition::open(
            &library.root,
            &library.manifest["composition"],
            Default::default(),
        )?;
        let mut digest = Sha256::new();
        digest.update(&bytes);
        let schema =
            serde_json::to_vec(crate::configuration::catalog()).map_err(|e| e.to_string())?;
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
