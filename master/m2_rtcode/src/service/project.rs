use super::*;

impl ProjectService {
    pub fn current_fingerprint(&self) -> String {
        changes::fingerprint(&crate::project_schema::compact_project(&self.configuration))
    }

    pub fn is_dirty(&self) -> bool {
        self.current_fingerprint() != self.saved_fingerprint
    }

    pub fn open_project(&mut self, path: &Path) -> Result<(), String> {
        self.load_project(path, true)
    }

    pub(super) fn load_project(&mut self, path: &Path, notify: bool) -> Result<(), String> {
        self.load_project_inner(path, notify, true)
    }

    pub(super) fn load_project_inner(
        &mut self,
        path: &Path,
        notify: bool,
        require_sdk: bool,
    ) -> Result<(), String> {
        let resolved = paths::resolve_project_file(path);
        let bytes = std::fs::read(&resolved).map_err(|e| format!("读取工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析工程 JSON 失败: {e}"))?;
        if parsed["schemaVersion"].as_u64().is_some_and(|v| v > 3) {
            return Err("此工程格式较新, 请切换到支持该格式的版本, 原文件已保留".into());
        }
        if !crate::project_schema::is_v1(&parsed) {
            return Err("请选择 .rtcode.json 工程文件".into());
        }
        if require_sdk {
            self.updates
                .require(parsed["board"]["mcu"].as_str().unwrap_or_default())?;
        }
        self.last_build_status = None;
        self.project_path = Some(resolved);
        self.configuration = parsed;
        self.normalize_current();
        self.start_tracking();
        self.revision += 1;
        if notify {
            self.sync_local_daemons();
        }
        Ok(())
    }

    pub fn new_project(&mut self) {
        self.reset_project();
        self.sync_local_daemons();
    }

    pub(super) fn sdo_template(&self, params: &Value) -> Result<Value, String> {
        let explicit_path = params["path"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let stem = params["stem"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let target_path = if let Some(path) = explicit_path {
            path
        } else if let Some(stem) = stem {
            self.discover_workspace_projects()
                .into_iter()
                .find(|row| {
                    row["value"]
                        .as_str()
                        .is_some_and(|v| v.eq_ignore_ascii_case(stem))
                        || row["label"]
                            .as_str()
                            .is_some_and(|v| v.eq_ignore_ascii_case(stem))
                })
                .and_then(|row| row["path"].as_str().map(PathBuf::from))
                .ok_or_else(|| format!("找不到预设工程 {stem}"))?
        } else {
            return Err("请选择预设模板工程".into());
        };
        let resolved = paths::resolve_project_file(&target_path);
        let bytes = std::fs::read(&resolved).map_err(|e| format!("读取模板工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析模板工程失败: {e}"))?;
        if !crate::project_schema::is_v1(&parsed) {
            return Err("模板工程格式无效".into());
        }
        let expanded = crate::project_schema::expand_project(&parsed);
        let view = crate::build_view(&expanded);
        let entries = rtlink_profile::runtime_preview(&view);
        let name = parsed["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| resolved.file_stem().and_then(|s| s.to_str()))
            .unwrap_or("template")
            .to_owned();
        let mcu = expanded["target"]["mcu"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let board = expanded["target"]["board"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        Ok(json!({
            "name": name,
            "mcu": mcu,
            "board": board,
            "entries": entries
        }))
    }

    pub(super) fn reset_project(&mut self) {
        self.project_path = None;
        self.configuration = crate::Project::reference_new().configuration_document();
        if let Some(tasks) = self
            .configuration
            .pointer_mut("/design/schedule/tasks")
            .and_then(Value::as_array_mut)
        {
            tasks.retain(|t| t["id"].as_str() != Some("sound"));
        }
        let defaults = crate::project_schema::build_default_faults(&self.configuration);
        self.configuration["design"]["faults"] = Value::Array(defaults);
        self.normalize_current();
        self.start_tracking();
        self.revision += 1;
    }

    fn build_document(&self) -> Result<Value, String> {
        let parsed = configuration::Configuration::parse(self.configuration.clone())?;
        Ok(crate::project_document(
            &crate::Project::from_configuration(parsed),
        ))
    }

    pub(super) fn profile_view(&self) -> Value {
        let mut view = match self.build_document() {
            Ok(document) => crate::build_view(&document),
            Err(_) => crate::build_view(&self.configuration),
        };
        crate::pipeline::select_toolchain(&mut view, &self.toolchains_cache);
        view
    }

    pub(super) fn sync_local_daemons(&self) {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let devices_dir = paths::devices_directory(&self.root);
        let data_dir = paths::storage_directory(&self.root);
        rtlink_profile::sync_running_daemons(
            || self.profile_view(),
            &out_dir,
            &devices_dir,
            &data_dir,
            self.project_path.is_none(),
        );
    }

    pub fn save_project(&mut self, path_override: Option<&Path>) -> Result<PathBuf, String> {
        let target = match path_override
            .map(Path::to_path_buf)
            .or_else(|| self.project_path.clone())
        {
            Some(p) => p,
            None => {
                let name = self.configuration["name"]
                    .as_str()
                    .unwrap_or("NewProject")
                    .trim();
                rt_shared::fs_util::validate_safe_component(name, "工程名称")?;
                let dir = paths::projects_directory(&self.root).join(name);
                let target = dir.join(format!("{name}.rtcode.json"));
                if target.exists() {
                    return Err(format!(
                        "同名工程\"{name}\"已存在, 请先修改工程名称或另存为"
                    ));
                }
                target
            }
        };
        self.write_project_file(&target)?;
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, Some(&target));
        let view = self.profile_view();
        rtlink_profile::write_companion_profiles(&out_dir, &view)?.notify();
        self.project_path = Some(target.clone());
        self.saved_configuration = self.configuration.clone();
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        Ok(target)
    }

    pub(crate) fn write_project_file(&self, target: &Path) -> Result<(), String> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let compact_doc = crate::project_schema::compact_project(&self.configuration);
        let bytes = serde_json::to_vec_pretty(&compact_doc).map_err(|e| e.to_string())?;
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if target.try_exists().map_err(|e| e.to_string())? {
            let previous = std::fs::read(target).map_err(|e| e.to_string())?;
            if previous == bytes {
                return Ok(());
            }
            if let Ok(doc) = serde_json::from_slice::<Value>(&previous)
                && doc["schemaVersion"].as_u64().is_some_and(|v| v > 3)
            {
                return Err("不能覆盖较新格式的工程, 请另存为旧版副本".into());
            }
            if let Some(store) = rt_shared::updates::Store::installed()
                && let Ok(status) = store.status()
            {
                let dir = parent
                    .join(".rtstudio-backups")
                    .join(status.active.to_string());
                let backup = dir.join(target.file_name().ok_or("工程名无效")?);
                if !backup.try_exists().map_err(|e| e.to_string())? {
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    atomic_project_write(&backup, &previous, false)?;
                }
            }
        }
        atomic_project_write(target, &bytes, true)
    }

    pub(super) fn execute_with_progress(
        &mut self,
        compile: bool,
        full: bool,
        report: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        report("[准备] 校验工程配置与构建环境");
        self.library_check.clear();
        let result = self
            .run_codegen_or_build(compile, full, report)
            .map_err(|err| crate::friendly_error(&err));
        if let Err(err) = &result {
            self.last_build_status = Some(format!(
                "构建未通过 · {}",
                err.lines().next().unwrap_or_default()
            ));
            self.revision += 1;
        }
        result
    }

    fn run_codegen_or_build(
        &mut self,
        compile: bool,
        full: bool,
        report: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let document = self.build_document()?;
        let action = if compile && full {
            crate::pipeline::Action::Rebuild
        } else if compile {
            crate::pipeline::Action::Build
        } else {
            crate::pipeline::Action::Generate
        };
        crate::pipeline::run_at(action, &document, &self.root, &out_dir, Some(report))?;
        if compile {
            self.accept_build();
        }
        if compile && let Some(tools) = toolchains::cached(&self.root) {
            self.toolchains_cache = tools;
            self.toolchains_pending = false;
        }
        report("[完成] 刷新工程状态");
        let label = if compile && full {
            "全量编译成功"
        } else if compile {
            "增量编译成功"
        } else {
            "固件源码已生成"
        };
        let clean_out = out_dir
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_owned();
        self.last_build_status = Some(format!("{label}: {clean_out}"));
        self.revision += 1;
        Ok(json!({
            "ok": true,
            "title": label,
            "outputDir": clean_out,
            "state": self.build_project_state()
        }))
    }

    pub(super) fn active_equipment_index(&self, kind: &str) -> usize {
        let catalog_key = if kind == "actuators" {
            "activeActuatorId"
        } else {
            "activeDriverId"
        };
        let active_key = if kind == "actuators" {
            "actuatorId"
        } else {
            "driverId"
        };
        let active_asm_id = self.configuration["catalog"]["activeAssemblyId"]
            .as_str()
            .unwrap_or("");
        let active_id = self.configuration["catalog"][catalog_key]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.configuration["catalog"]["assemblies"]
                    .as_array()
                    .and_then(|asms| {
                        asms.iter()
                            .find(|a| a["id"].as_str() == Some(active_asm_id))
                            .or_else(|| asms.first())
                    })
                    .and_then(|a| a[active_key].as_str())
            })
            .unwrap_or("");
        self.configuration["catalog"][kind]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .position(|item| item["id"].as_str() == Some(active_id))
            })
            .unwrap_or(0)
    }

    pub(super) fn workspace_project_dirs(&self) -> Vec<PathBuf> {
        let mut raw = Vec::new();
        if let Some(folder) = self.project_path.as_deref().and_then(Path::parent) {
            for dir in [Some(folder), folder.parent()].into_iter().flatten() {
                if dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("projects"))
                {
                    raw.push(dir.to_owned());
                    break;
                }
            }
        }
        raw.push(paths::projects_directory(&self.root));
        raw.push(self.root.join("projects"));
        let mut dirs = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for dir in raw {
            let key = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            if seen.insert(key) {
                dirs.push(dir);
            }
        }
        dirs
    }

    pub(super) fn resolve_workspace_project(&self, stem: &str) -> Option<PathBuf> {
        let mut parts = Path::new(stem).components();
        if stem.is_empty()
            || !matches!(parts.next(), Some(std::path::Component::Normal(_)))
            || parts.next().is_some()
        {
            return None;
        }
        for dir in self.workspace_project_dirs() {
            let folder_file = dir.join(stem).join(format!("{stem}.rtcode.json"));
            if folder_file.is_file() {
                return Some(folder_file);
            }
            let flat_file = dir.join(format!("{stem}.rtcode.json"));
            if flat_file.is_file() {
                return Some(flat_file);
            }
        }
        None
    }

    pub(super) fn discover_workspace_projects(&self) -> Vec<Value> {
        let dirs = self.workspace_project_dirs();
        self.workspace_projects.list(&dirs)
    }
}

fn atomic_project_write(target: &Path, bytes: &[u8], overwrite: bool) -> Result<(), String> {
    use std::io::Write;
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    let saved = if overwrite {
        file.persist(target)
    } else {
        file.persist_noclobber(target)
    };
    saved.map(|_| ()).map_err(|e| format!("未覆盖原工程, {e}"))
}
