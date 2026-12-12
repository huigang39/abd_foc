pub mod project {
    use serde_json::{Value, json};

    pub fn project_document(project: &crate::Project) -> Value {
        let mut owned = project.clone();
        owned.ensure_configuration();
        owned.sync_configuration();
        owned.document().clone()
    }

    pub fn build_view(project: &Value) -> Value {
        let mut view = project.clone();
        crate::configuration::migrate_module_ids(&mut view);
        if view["build"]["firmwareTarget"] == "minimum-foc-v1" {
            view["build"]["firmwareTarget"] = json!("foc-v1");
        }
        if matches!(
            view["build"]["firmwareTarget"].as_str(),
            Some("foc-v1" | "minimum-foc-v1")
        ) {
            crate::firmware_policy::initialize(&mut view);
            crate::speed_feedback::migrate(&mut view);
        }
        if let Some(drivers) = view["catalog"]["drivers"].as_array_mut() {
            for driver in drivers {
                if let Some(fields) = driver.as_object_mut() {
                    fields.remove("deployment");
                }
                if !driver["busVoltageRangeV"].is_null() {
                    let text = driver["busVoltageRangeV"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    let (min, max) = text
                        .split_once('-')
                        .and_then(|(min, max)| {
                            Some((
                                min.trim().parse::<f64>().ok()?,
                                max.trim().parse::<f64>().ok()?,
                            ))
                        })
                        .unwrap_or((0.0, 0.0));
                    driver["busVoltageMinV"] = json!(min);
                    driver["busVoltageMaxV"] = json!(max);
                }
                if let Some(fields) = driver.as_object_mut() {
                    fields.remove("busVoltageRangeV");
                }
            }
        }
        if matches!(
            view["build"]["firmwareTarget"].as_str(),
            Some("foc-v1" | "minimum-foc-v1")
        ) {
            let timeout = crate::firmware_policy::command_timeout_us(&view)
                .ok()
                .filter(|&us| us > 0)
                .map(|us| json!(us / 1000))
                .unwrap_or(Value::Null);
            if timeout.is_number() && view["design"]["protocol"].is_object() {
                view["design"]["protocol"]["timeoutMs"] = timeout.clone();
            }
            if let Some(parameters) =
                view["instances"]["app-communication"]["parameters"].as_object_mut()
            {
                parameters.insert("timeoutMs".into(), timeout.clone());
                for bus in parameters
                    .get_mut("buses")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    if let Some(bus) = bus.as_object_mut() {
                        bus.insert("timeoutMs".into(), timeout.clone());
                    }
                }
            }
        }
        view
    }


}

pub mod pipeline {
    use crate::{build_view, cli, project_document, workspace_root};
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    pub fn sync_toolchain(view: &mut Value, root: &Path) -> Result<(), String> {
        let list: Vec<Value> = crate::toolchains::discover(root)?;
        select_toolchain(view, &list);
        Ok(())
    }

    pub fn select_toolchain(view: &mut Value, list: &[Value]) {
        let family = view["build"]["compiler"].as_str().unwrap_or("");
        let usable: Vec<&Value> = list
            .iter()
            .filter(|item| crate::toolchains::firmware_ready(item))
            .filter(|item| crate::toolchains::matches_target(item, view))
            .filter(|item| !matches!(family, "gcc" | "armclang") || item["compiler"] == family)
            .collect();
        let selected = view["build"]["toolchainId"].as_str().unwrap_or("");

        if !selected.is_empty()
            && usable
                .iter()
                .any(|item| crate::toolchains::matches_id(item, selected))
        {
            return;
        }
        let version = view["build"]["version"].as_str().unwrap_or("");
        let toolchain = usable
            .iter()
            .copied()
            .find(|item| version.is_empty() || item["version"] == version);
        let mut assign = |toolchain: &Value| {
            view["build"]["compiler"] = toolchain["compiler"].clone();
            view["build"]["version"] = toolchain["version"].clone();
            view["build"]["toolchainId"] = toolchain["id"].clone();
        };
        if let Some(toolchain) = toolchain {
            assign(toolchain);
        }
    }

    fn run_rtcode(
        action: &str,
        project: &Value,
        output: &Path,
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let root = workspace_root();
        let mut view = build_view(project);
        if action == "build" {
            sync_toolchain(&mut view, &root)?;
        }
        let staged =
            std::env::temp_dir().join(format!("abd-foc-project-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(
            &staged,
            serde_json::to_vec(&view).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let staged = StagedProject(staged);
        if action != "inspect" {
            std::fs::create_dir_all(output)
                .map_err(|error| crate::core_diagnostics::io_error("创建构建目录", output, &error))?;
        }
        let args = vec![
            action.to_owned(),
            "--root".to_owned(),
            root.canonicalize()
                .unwrap_or_else(|_| root.clone())
                .display()
                .to_string(),
            "--project".to_owned(),
            staged.0.display().to_string(),
            "--output".to_owned(),
            output
                .canonicalize()
                .unwrap_or_else(|_| output.to_path_buf())
                .display()
                .to_string(),
        ];
        cli::run(&args, progress)
    }

    pub fn inspect(project: &crate::Project) -> Result<Value, String> {
        run_rtcode(
            "inspect",
            &project_document(project),
            &std::env::temp_dir(),
            None,
        )
    }

    pub fn generate(project: &crate::Project, output: &Path) -> Result<Value, String> {
        run_rtcode("generate", &project_document(project), output, None)
    }

    pub fn generate_with_progress(
        project: &crate::Project,
        output: &Path,
        progress: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        run_rtcode(
            "generate",
            &project_document(project),
            output,
            Some(progress),
        )
    }

    pub fn build(project: &crate::Project, output: &Path) -> Result<Value, String> {
        run_rtcode("build", &project_document(project), output, None)
    }

    pub fn build_with_progress(
        project: &crate::Project,
        output: &Path,
        progress: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Value, String> {
        run_rtcode("build", &project_document(project), output, Some(progress))
    }

    struct StagedProject(PathBuf);

    impl Drop for StagedProject {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

pub mod diagnostics {
    pub fn friendly_error(error: &str) -> String {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(error) else {
            if crate::core_diagnostics::split(error).1.is_some() {
                return error.to_owned();
            }
            if !error.contains(['\n', '\r']) && error.chars().count() <= 120 && error.starts_with("请")
            {
                return error.to_owned();
            }
            return crate::core_diagnostics::message(
                "生成或编译固件失败",
                "请检查配置和构建环境",
                error,
            );
        };
        let issues: Vec<String> = value["issues"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter(|issue| issue["level"] == "error")
                    .filter_map(|issue| issue["message"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if issues.is_empty() {
            return crate::core_diagnostics::message("构建未完成", "请检查构建环境", error);
        }
        let preview = issues
            .first()
            .map(|first| first.chars().take(80).collect::<String>())
            .unwrap_or_default();
        crate::core_diagnostics::message(
            format!("配置有 {} 项问题, 暂时无法构建", issues.len()),
            format!("请先处理: {preview}"),
            issues.join("\n"),
        )
    }


}
