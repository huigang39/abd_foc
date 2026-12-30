mod fingerprint;
use crate::generator::foc::TARGET;
use crate::generator::{array, text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Component, Path, PathBuf},
    sync::{Arc, LazyLock, RwLock},
    time::SystemTime,
};

type CachedLibraryEntry = (SystemTime, u64, Arc<Library>);
static LIBRARY_CACHE: LazyLock<RwLock<HashMap<PathBuf, CachedLibraryEntry>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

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
    pub fn clear_cache() {
        LIBRARY_CACHE
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub fn verify_files_exist(&self) -> Result<(), String> {
        for file in array(&self.manifest["files"]) {
            let rel = text(&file["path"]);
            if !self.root.join(rel).is_file() {
                return Err(crate::terminal::tr_format!(
                    "Missing file in firmware library: {rel}",
                    "源码库缺少清单文件: {rel}"
                ));
            }
        }
        Ok(())
    }

    pub fn path(&self, relative: &str) -> Result<PathBuf, String> {
        if relative.is_empty()
            || Path::new(relative)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(crate::terminal::tr_format!(
                "Expected a relative path under slave/, got {relative}",
                "请使用相对于 slave/ 的文件路径, 当前值为 {relative}"
            ));
        }
        let path = self.root.join(relative).canonicalize().map_err(|error| {
            crate::terminal::tr_format!(
                "Cannot read {relative} ({error})",
                "新代码库文件 {relative} 无法读取: {error}"
            )
        })?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err(crate::terminal::tr_format!(
                "Path must name a file under slave/: {relative}",
                "路径必须指向 slave/ 内的文件: {relative}"
            ));
        }
        Ok(path)
    }
    pub fn open(root: &Path) -> Result<Arc<Self>, String> {
        let root = root.canonicalize().map_err(|error| {
            crate::terminal::tr_format!(
                "Cannot open firmware library {} ({error})",
                "无法打开源码库 {} ({error})",
                root.display()
            )
        })?;
        let manifest_path = root.join("library.json");
        let manifest_stamp = manifest_path
            .metadata()
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if let Some((mtime, len)) = manifest_stamp {
            if let Some((cached_mtime, cached_len, cached)) = LIBRARY_CACHE
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(&root)
                .cloned()
                && cached_mtime == mtime
                && cached_len == len
                && cached.verify_files_exist().is_ok()
            {
                return Ok(cached);
            }
        }
        let loaded = Arc::new(Self::load_uncached(root.clone())?);
        if let Some((mtime, len)) = manifest_stamp {
            LIBRARY_CACHE
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .insert(root, (mtime, len, Arc::clone(&loaded)));
        }
        Ok(loaded)
    }

    fn load_uncached(root: PathBuf) -> Result<Self, String> {
        let bytes = std::fs::read(root.join("library.json")).map_err(|error| {
            crate::terminal::tr_format!(
                "Cannot read {} ({error})",
                "无法读取 {} ({error})",
                root.join("library.json").display()
            )
        })?;
        if bytes.len() > 1024 * 1024 {
            return Err(crate::terminal::tr(
                "slave/library.json exceeds the 1 MiB limit.",
                "源码清单 library.json 超过 1 MiB",
            )
            .into());
        }
        let manifest: Value = serde_json::from_slice(&bytes).map_err(|error| {
            crate::terminal::tr_format!(
                "Invalid slave/library.json ({error})",
                "无法解析源码清单 library.json: {error}"
            )
        })?;
        if text(&manifest["id"]).is_empty()
            || text(&manifest["version"]).is_empty()
            || manifest["files"]
                .as_array()
                .is_none_or(|files| files.is_empty() || files.len() > 4096)
        {
            return Err(crate::terminal::tr(
                "Check the ID, version and file list in slave/library.json.",
                "请检查源码清单 library.json 中的标识, 版本和文件列表",
            )
            .into());
        }
        let mut library = Self {
            root,
            manifest,
            identity: Value::Null,
        };
        let cat = crate::configuration::catalog();
        let modules = array(&cat["modules"]);
        let owners: Vec<_> = modules
            .iter()
            .flat_map(|module| {
                let id = text(&module["id"]);
                array(&module["firmware"]["sourceRoots"])
                    .iter()
                    .map(move |root| (id, format!("{}/", text(root))))
            })
            .collect();
        let mut paths = BTreeSet::new();
        for file in array(&library.manifest["files"]) {
            let path = text(&file["path"]);
            let id = text(&file["moduleId"]);
            let module_path = path;
            if let Some(execution) = file.get("distributedExecution")
                && (!path.ends_with(".c")
                    || !matches!(
                        execution.as_str(),
                        Some("participants" | "application" | "communication")
                    ))
            {
                return Err(crate::terminal::tr_format!(
                    "Invalid dual-core execution policy for {path}",
                    "代码文件的双核执行策略无效: {path}"
                ));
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
                    return Err(crate::terminal::tr_format!(
                        "Invalid execution module list for {path}",
                        "代码文件的执行模块列表无效: {path}"
                    ));
                }
            }
            if let Some(execution) = file.get("executionModule")
                && execution.as_str().is_none_or(|id| {
                    !array(&crate::configuration::catalog()["modules"])
                        .iter()
                        .any(|module| module["id"] == id)
                })
            {
                return Err(crate::terminal::tr_format!(
                    "Invalid execution module for {path}",
                    "代码文件执行模块无效: {path}"
                ));
            }
            let mod_def = crate::configuration::module(id);
            let roots: Vec<&str> = match id {
                "common" => match text(&file["layer"]) {
                    "algorithm" | "algo" => vec!["s3_algorithms/common"],
                    "hardware" | "hw" => vec!["s2_hardware/board/protocol"],
                    _ => Vec::new(),
                },
                "bootloader" => vec!["s1_boot"],
                "actuator" => vec![
                    crate::module_layout::page_for_module(id)
                        .unwrap()
                        .directory(),
                ],
                _ => array(&mod_def["firmware"]["sourceRoots"])
                    .iter()
                    .map(text)
                    .collect(),
            };
            if !paths.insert(path.to_owned()) {
                return Err(crate::terminal::tr_format!(
                    "Duplicate file in library.json: {path}",
                    "源码清单 library.json 重复列出了 {path}"
                ));
            }
            if !matches!(
                Path::new(path).extension().and_then(|s| s.to_str()),
                Some("c" | "h" | "inc" | "ld" | "sct" | "s")
            ) {
                return Err(crate::terminal::tr_format!(
                    "Unsupported file type in library.json: {path}",
                    "源码清单 library.json 中的文件类型不受支持: {path}"
                ));
            }
            let layer = text(&file["layer"]);
            if !matches!(
                layer,
                "boot" | "hardware" | "algorithm" | "application" | "hw" | "algo" | "app"
            ) {
                return Err(crate::terminal::tr_format!(
                    "Invalid layer '{layer}' for {path} in library.json",
                    "请检查源码清单 library.json 中 {path} 的分层设置, 无法识别 \"{layer}\""
                ));
            }
            if id == "bootloader" && path.starts_with("bootloader/") {
                let version = text(&library.manifest["version"]);
                return Err(crate::terminal::tr_format!(
                    "Firmware library {version} is incompatible with this version of RTCode. Import a matching source ZIP or slave directory in Component Manager.\n{path} uses the old directory layout. Boot files now belong under s1_boot/.",
                    "源码库 {version} 与当前 RTCode 不兼容. 请在\"组件管理\"中导入配套的源码库 ZIP 或 slave 目录.\n清单中的 {path} 使用了旧路径, 当前版本的引导文件应位于 s1_boot/ 目录下."
                ));
            }
            if !roots
                .iter()
                .any(|root| module_path.starts_with(&format!("{root}/")))
            {
                if !matches!(id, "common" | "bootloader" | "actuator") && mod_def.is_null() {
                    let version = text(&library.manifest["version"]);
                    let app_version = env!("CARGO_PKG_VERSION");
                    if version != app_version {
                        return Err(crate::terminal::tr_format!(
                            "Firmware library {version} is incompatible with RTCode {app_version} ({path} uses legacy module '{id}'). Import a matching {app_version} source library in Component Manager.",
                            "源码库 {version} 与当前 RTCode {app_version} 版本不兼容 ({path} 使用了旧版模块 \"{id}\"). 请在\"组件管理\"中导入 {app_version} 配套的源码库."
                        ));
                    }
                }
                return Err(crate::terminal::tr_format!(
                    "The path {path} does not match module '{id}'. Check path and moduleId in library.json.",
                    "文件 {path} 的目录与模块 \"{id}\" 不匹配. 请检查源码清单 library.json 中的 path 和 moduleId."
                ));
            }

            let feature = text(&file["feature"]);
            if !matches!(
                feature,
                "" | "velocity"
                    | "board-common"
                    | "ethercat"
                    | "canfd"
                    | "shared-memory"
                    | "algorithm-remote"
                    | "bootloader"
                    | "rotor-observer"
                    | "flux-observer"
                    | "sliding-mode-observer"
                    | "sensorless-calibration"
                    | "nonlinear-calibration"
                    | "friction-calibration"
                    | "harmonic-reducer-torque-ripple-calibration"
                    | "sound"
                    | "profiling"
                    | "event-log"
            ) && !crate::platforms::registry()
                .platforms
                .iter()
                .any(|p| p.source_feature == feature)
            {
                let reg = crate::platforms::registry();
                let errors = &reg.errors;
                if !errors.is_empty() {
                    let reason = errors.join("\n");
                    return Err(crate::terminal::tr_format!(
                        "Platform catalog error: {reason}. Unknown feature {feature} for {path}",
                        "平台资料加载失败: {reason}. 无法识别 {path} 所需的功能 {feature}"
                    ));
                }
                return Err(crate::terminal::tr_format!(
                    "Unknown feature {feature} for {path} in slave/library.json",
                    "源码清单中 {path} 的功能条件 {feature} 未定义"
                ));
            }

            if !matches!(id, "common" | "actuator" | "bootloader") {
                let owner = owners
                    .iter()
                    .filter(|(_, root)| module_path.starts_with(root))
                    .max_by_key(|(_, root)| root.len());
                if owner.is_none_or(|(owner, _)| *owner != id) {
                    return Err(crate::terminal::tr_format!(
                        "Source ownership does not match the configuration module for {path}",
                        "代码文件归属与配置模块不一致: {path}"
                    ));
                }
                let Some(page) = crate::module_layout::page_for_module(id) else {
                    return Err(crate::terminal::tr_format!(
                        "No configuration page owns module {id}",
                        "代码模块缺少配置页面归属: {id}"
                    ));
                };
                if !page.owns_source(module_path, text(&file["layer"])) {
                    return Err(crate::terminal::tr_format!(
                        "Firmware source does not belong to the directory or layer of {id}: {path}",
                        "固件源码目录或分层与模块 {id} 不一致: {path}"
                    ));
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
            let mut lines=vec![crate::terminal::tr("Firmware files differ from slave/library.json. Check that the library and manifest come from the same revision.","固件源码与 slave/library.json 不一致, 请检查源码和清单是否来自同一版本.").to_owned()];
            for file in paths.difference(&actual) {
                lines.push(crate::terminal::tr_format!(
                    "Missing file: {file}",
                    "缺少文件: {file}"
                ));
            }
            for file in actual.difference(&paths) {
                lines.push(crate::terminal::tr_format!(
                    "Unlisted file: {file}",
                    "清单未登记: {file}"
                ));
            }
            return Err(lines.join("\n"));
        }
        let fragments: BTreeSet<_> = array(&library.manifest["files"])
            .iter()
            .filter(|file| file["fragment"] == true)
            .map(|file| text(&file["path"]))
            .collect();
        let mut referenced = BTreeSet::new();
        for (name, entry) in
            library.manifest["composition"]
                .as_object()
                .ok_or(crate::terminal::tr(
                    "Missing composition section in slave/library.json.",
                    "代码库缺少源码组合清单",
                ))?
        {
            for (choice, fragment) in entry["variants"].as_object().ok_or_else(|| {
                crate::terminal::tr_format!(
                    "Missing variants for {name} in slave/library.json",
                    "slave/library.json 中 {name} 缺少实现选项"
                )
            })? {
                for path in
                    crate::generator::source::composition::fragments(name, choice, fragment)?
                {
                    if !fragments.contains(path) {
                        return Err(crate::terminal::tr_format!(
                            "Source {path} for {name} → {choice} is not registered in slave/library.json. Check the file list and path.",
                            "slave/library.json 中 {name} → {choice} 引用了未登记的文件 {path}. 请检查文件列表和路径."
                        ));
                    }
                    referenced.insert(path);
                }
            }
        }
        if referenced != fragments {
            let paths = fragments
                .difference(&referenced)
                .copied()
                .collect::<Vec<_>>()
                .join(", ");
            return Err(crate::terminal::tr_format!(
                "These source fragments are unused in slave/library.json: {paths}",
                "slave/library.json 未引用以下源码片段: {paths}"
            ));
        }
        crate::generator::source::composition::Composition::open(
            &library.root,
            &library.manifest["composition"],
            Default::default(),
        )?;
        let digest = library.fingerprint(&bytes, paths)?;
        library.identity = json!({
            "id": library.manifest["id"],
            "version": library.manifest["version"],
            "sha256": digest,
            "pipeline": TARGET
        });
        Ok(library)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::source::composition::{Components, Composition};

    #[test]
    fn legacy_boot_directory_points_to_the_incompatible_library() {
        let dir = tempfile::tempdir().unwrap();
        let path = "bootloader/core/boot_hash.c";
        let manifest = json!({"id":"abd-foc","version":"2.8.9","files":[{
            "moduleId":"bootloader","layer":"hardware","feature":"bootloader","path":path
        }]});
        std::fs::write(dir.path().join("library.json"), manifest.to_string()).unwrap();
        let error = Library::open(dir.path()).err().unwrap();
        for detail in ["2.8.9", "RTCode", path, "s1_boot/"] {
            assert!(error.contains(detail), "{error}");
        }
        assert!(error.contains("Component Manager") || error.contains("组件管理"));
    }

    #[test]
    fn legacy_v001_module_id_reports_library_version_incompatibility() {
        let dir = tempfile::tempdir().unwrap();
        let path = "s3_algorithms/calibration/angle/alignment.c";
        let manifest = json!({"id":"abd-foc","version":"0.0.1","files":[{
            "moduleId":"app-calibration","layer":"algorithm","path":path
        }]});
        std::fs::write(dir.path().join("library.json"), manifest.to_string()).unwrap();
        let error = Library::open(dir.path()).err().unwrap();
        for detail in ["0.0.1", env!("CARGO_PKG_VERSION"), "app-calibration", path] {
            assert!(error.contains(detail), "{error}");
        }
        assert!(error.contains("Component Manager") || error.contains("组件管理"));
    }

    #[test]
    fn invalid_source_list_identifies_slot_variant_and_index() {
        let mut manifest = json!({
            "firmware/transport.inc":{"select":"sound","variants":{"none":["part.inc",42]}}
        });
        let dir = tempfile::tempdir().unwrap();
        for wrong in [
            json!(["part.inc", 42]),
            json!(["part.inc", "  "]),
            json!([]),
        ] {
            manifest["firmware/transport.inc"]["variants"]["none"] = wrong.clone();
            let result = Composition::open(dir.path(), &manifest, Components::default());
            let err = result.err().unwrap();
            assert!(
                err.contains("library.json")
                    && err.contains("transport.inc")
                    && err.contains("none"),
                "{err}"
            );
            if wrong.as_array().unwrap().len() == 2 {
                assert!(err.contains('2'));
            }
        }
    }

    #[test]
    fn transport_composition_keeps_both_feedback_paths_and_one_command() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slave");
        let library = Library::open(&root).unwrap();
        for (ethercat, canfd) in [(true, true), (true, false), (false, true), (false, false)] {
            let components = Components {
                ethercat,
                canfd,
                ..Default::default()
            };
            let composition =
                Composition::open(&root, &library.manifest["composition"], components).unwrap();
            let src = composition
                .render("s4_application/scheduler/application_runtime.c")
                .unwrap();
            assert_eq!(src.contains("canfd_transport_feedback("), canfd);
            assert_eq!(src.contains("host_feedback(&ethercat_host"), ethercat);
            assert_eq!(src.contains("host_group_command("), ethercat && canfd);
            assert_eq!(src.matches("DriveCommand command =").count(), 1);
        }
    }

    #[test]
    fn profiling_and_event_log_composition_switches_are_zero_overhead_when_disabled() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slave");
        let library = Library::open(&root).unwrap();
        let disabled = Composition::open(
            &root,
            &library.manifest["composition"],
            Components::default(),
        )
        .unwrap();
        let prof_off = disabled
            .render("s4_application/scheduler/profiler.h")
            .unwrap();
        let ev_off = disabled
            .render("s4_application/scheduler/event_log.h")
            .unwrap();
        assert!(prof_off.contains("static inline bool profiler_is_enabled(void)"));
        assert!(ev_off.contains("static inline bool event_log_is_enabled(void)"));

        let enabled = Composition::open(
            &root,
            &library.manifest["composition"],
            Components {
                profiling: true,
                event_log: true,
                ..Default::default()
            },
        )
        .unwrap();
        let prof_on = enabled
            .render("s4_application/scheduler/profiler.h")
            .unwrap();
        let ev_on = enabled
            .render("s4_application/scheduler/event_log.h")
            .unwrap();
        assert!(!prof_on.contains("static inline bool profiler_is_enabled"));
        assert!(prof_on.contains("bool profiler_is_enabled(void);"));
        assert!(!ev_on.contains("static inline bool event_log_is_enabled"));
        assert!(ev_on.contains("bool event_log_is_enabled(void);"));
    }
}
