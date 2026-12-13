use super::*;

impl ServeState {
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
        let resolved = paths::resolve_project_file(path);
        let bytes = std::fs::read(&resolved).map_err(|e| format!("读取工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析工程 JSON 失败: {e}"))?;
        let wrapped = parsed.get("configuration").is_some_and(Value::is_object);
        let cfg = if wrapped {
            parsed["configuration"].clone()
        } else {
            parsed.clone()
        };
        if !cfg.is_object()
            || cfg["schema"].as_str().is_some_and(|s| {
                s.starts_with("rtlink-profile/")
                    || s.starts_with("rtscope-profile/")
                    || s.starts_with("rtstudio-workbench/")
            })
        {
            return Err("请选择 .rtcode.json 工程文件".into());
        }
        self.last_build_status = None;
        self.last_profile_path = None;
        self.project_path = Some(resolved);
        self.wrapped = wrapped;
        self.raw_outer = wrapped.then_some(parsed);
        self.configuration = cfg;
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        if notify {
            self.sync_local_daemons();
        }
        Ok(())
    }

    pub fn new_project(&mut self) {
        self.project_path = None;
        self.wrapped = false;
        self.raw_outer = None;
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
        self.sync_local_daemons();
    }

    pub(super) fn sync_local_daemons(&self) {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let view = crate::build_view(&self.configuration);
        let mut inline_link = rtlink_profile::build_rtlink_profile(&view, None);
        inline_link["baseDir"] = json!(out_dir.display().to_string());
        let inline_scope = crate::rtscope_profile::build_rtscope_profile(&view);
        rtlink_profile::notify_local_daemons(None, Some(&inline_link), None, Some(&inline_scope));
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
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                dir.join(format!("{name}.rtcode.json"))
            }
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let compact_v3 = crate::project_v3::compact_to_v3(&self.configuration);
        let payload = if self.wrapped {
            let mut outer = self.raw_outer.clone().unwrap_or_else(|| json!({}));
            outer["configuration"] = compact_v3;
            outer
        } else {
            compact_v3
        };
        let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        self.project_path = Some(target.clone());
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;

        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, Some(&target));
        let view = crate::build_view(&self.configuration);
        if let Ok((link_path, _)) =
            rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None)
        {
            self.last_profile_path = Some(link_path);
        }
        Ok(target)
    }

    pub fn execute_codegen_or_build(&mut self, compile: bool) -> Result<Value, String> {
        self.execute_with_progress(compile, &|_| {})
    }

    pub(super) fn execute_with_progress(
        &mut self,
        compile: bool,
        report: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        report("[准备] 校验工程配置与构建环境");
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
        let view = crate::build_view(&self.configuration);
        let (prof_path, _) =
            rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None)?;
        self.last_profile_path = Some(prof_path);

        let parsed = configuration::Configuration::parse(self.configuration.clone())?;
        let proj = crate::Project::from_configuration(parsed);
        if compile {
            crate::build_with_progress(&proj, &out_dir, report)?;
        } else {
            crate::generate_with_progress(&proj, &out_dir, report)?;
        }
        report("[完成] 刷新工程状态");
        let label = if compile {
            "固件编译成功"
        } else {
            "固件源码已生成"
        };
        let _ = rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None);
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
        let mut opts = Vec::new();
        let proj_dir = self.root.join("projects");
        if let Ok(entries) = std::fs::read_dir(&proj_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for d in dirs {
                if d.is_dir()
                    && let Some(stem) = d.file_name().and_then(|s| s.to_str())
                {
                    let candidate = paths::resolve_project_file(&d);
                    if candidate.is_file() {
                        let mcu = std::fs::read(&candidate)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                            .and_then(|v| {
                                v.pointer("/board/mcu")
                                    .or_else(|| v.pointer("/target/mcu"))
                                    .or_else(|| v.pointer("/configuration/board/mcu"))
                                    .or_else(|| v.pointer("/configuration/target/mcu"))
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                            })
                            .unwrap_or_default();
                        opts.push(json!({
                            "value": stem,
                            "path": candidate,
                            "label": stem,
                            "note": mcu
                        }));
                    }
                }
            }
        }
        opts
    }
}
