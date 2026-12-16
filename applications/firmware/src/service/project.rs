use super::*;

impl ProjectService {
    pub fn current_fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(&self.configuration).unwrap_or_default();
        crate::compiler::sha256(&bytes)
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

    pub(super) fn load_project_inner(&mut self, path: &Path, notify: bool, require_sdk: bool) -> Result<(), String> {
        let resolved = paths::resolve_project_file(path);
        let bytes = std::fs::read(&resolved).map_err(|e| format!("读取工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析工程 JSON 失败: {e}"))?;
        if !crate::project_v3::is_v3(&parsed) {
            return Err("请选择 .rtcode.json 工程文件".into());
        }
        if require_sdk {
            self.updates.require(parsed["board"]["mcu"].as_str().unwrap_or_default())?;
        }
        self.last_build_status = None;
        self.project_path = Some(resolved);
        self.configuration = parsed;
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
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
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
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
        rtlink_profile::sync_running_daemons(|| self.profile_view(), &out_dir);
    }

    pub fn save_project(&mut self, path_override: Option<&Path>) -> Result<PathBuf, String> {
        let target = match path_override
            .map(Path::to_path_buf)
            .or_else(|| self.project_path.clone())
        {
            Some(p) => p,
            None => {
                let name = self.configuration["name"].as_str().unwrap_or("NewProject");
                let dir = self.root.join("projects").join(name);
                dir.join(format!("{name}.rtcode.json"))
            }
        };
        self.write_project_file(&target)?;
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, Some(&target));
        let view = self.profile_view();
        rtlink_profile::write_companion_profiles(&out_dir, &view)?.notify();
        self.project_path = Some(target.clone());
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        Ok(target)
    }

    pub(crate) fn write_project_file(&self, target: &Path) -> Result<(), String> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let compact_v3 = crate::project_v3::compact_to_v3(&self.configuration);
        let bytes = serde_json::to_vec_pretty(&compact_v3).map_err(|e| e.to_string())?;
        std::fs::write(target, bytes).map_err(|e| e.to_string())
    }

    pub(super) fn execute_with_progress(
        &mut self,
        compile: bool,
        report: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        report("[准备] 校验工程配置与构建环境");
        self.library_check.clear();
        let result = self.run_codegen_or_build(compile, report).map_err(|err| crate::friendly_error(&err));
        if let Err(err) = &result {
            self.last_build_status = Some(format!("构建未通过 · {}",err.lines().next().unwrap_or_default()));
            self.revision += 1;
        }
        result
    }

    fn run_codegen_or_build(
        &mut self,
        compile: bool,
        report: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let document = self.build_document()?;
        let action = if compile {
            crate::pipeline::Action::Build
        } else {
            crate::pipeline::Action::Generate
        };
        crate::pipeline::run_at(action, &document, &self.root, &out_dir, Some(report))?;
        if compile && let Some(tools) = toolchains::cached(&self.root) {
            self.toolchains_cache = tools;
            self.toolchains_pending = false;
        }
        report("[完成] 刷新工程状态");
        let label = if compile {
            "固件编译成功"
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

    pub(super) fn discover_workspace_projects(&self) -> Vec<Value> {
        let mut projects = self.workspace_projects.list(&self.root.join("projects"));
        projects.retain(|row| row["note"].as_str().is_some_and(|mcu|self.updates.supports(mcu)));
        projects
    }
}
