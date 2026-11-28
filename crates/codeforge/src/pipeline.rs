use crate::{build_view, cli, project_document, workspace_root};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn sync_toolchain(view: &mut Value, root: &Path) {
    let list: Vec<Value> = crate::toolchains::discover(root);
    select_toolchain(view, &list);
}

fn select_toolchain(view: &mut Value, list: &[Value]) {
    let family = view["build"]["compiler"].as_str().unwrap_or("");
    let usable: Vec<&Value> = list
        .iter()
        .filter(|item| crate::toolchains::firmware_ready(item))
        .filter(|item| crate::toolchains::matches_target(item, view))
        .filter(|item| !matches!(family, "gcc" | "armclang") || item["compiler"] == family)
        .collect();
    let selected = view["build"]["toolchainId"].as_str().unwrap_or("");
    // A saved installation is an explicit choice. A missing path must be
    // reselected, never replaced silently during a build.
    if !selected.is_empty() {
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

fn run_codeforge(
    action: &str,
    project: &Value,
    output: &Path,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let root = workspace_root();
    let mut view = build_view(project);
    if action == "build" {
        sync_toolchain(&mut view, &root);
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
            .map_err(|error| rtcore::diagnostics::io_error("创建构建目录", output, &error))?;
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

pub fn inspect(project: &rtcore::Project) -> Result<Value, String> {
    run_codeforge(
        "inspect",
        &project_document(project),
        &std::env::temp_dir(),
        None,
    )
}

pub fn generate(project: &rtcore::Project, output: &Path) -> Result<Value, String> {
    run_codeforge("generate", &project_document(project), output, None)
}

pub fn generate_with_progress(
    project: &rtcore::Project,
    output: &Path,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<Value, String> {
    run_codeforge(
        "generate",
        &project_document(project),
        output,
        Some(progress),
    )
}

pub fn build(project: &rtcore::Project, output: &Path) -> Result<Value, String> {
    run_codeforge("build", &project_document(project), output, None)
}

pub fn build_with_progress(
    project: &rtcore::Project,
    output: &Path,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<Value, String> {
    run_codeforge("build", &project_document(project), output, Some(progress))
}

struct StagedProject(PathBuf);

impl Drop for StagedProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiler_selection_does_not_silently_switch_families() {
        let gcc = serde_json::json!({"id":"gcc-1","compiler":"gcc","driver":"gcc","version":"13.2","supported":true,"target":"arm-none-eabi"});
        let arm = serde_json::json!({"id":"arm-1","compiler":"armclang","driver":"armclang","version":"6.22","supported":true,"target":"arm-none-eabi"});
        let mut project =
            serde_json::json!({"build":{"compiler":"armclang","toolchainId":"old-machine"}});
        select_toolchain(&mut project, std::slice::from_ref(&gcc));
        assert_eq!(project["build"]["compiler"], "armclang");
        select_toolchain(&mut project, &[gcc, arm]);
        assert_eq!(project["build"]["toolchainId"], "old-machine");
        project["build"]["toolchainId"] = "".into();
        select_toolchain(
            &mut project,
            &[
                serde_json::json!({"id":"arm-1","compiler":"armclang","driver":"armclang","version":"6.22","supported":true,"target":"arm-none-eabi"}),
            ],
        );
        assert_eq!(project["build"]["toolchainId"], "arm-1");
    }
}
