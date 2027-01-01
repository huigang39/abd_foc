use super::*;
use rt_shared::project::{is_project_file, is_workbench_file};

pub fn remember_project(history: &Path, project: &Path) -> std::io::Result<()> {
    let path = std::path::absolute(project)?;
    if path.is_file() {
        fs::write(history, json!({"projectPath": path}).to_string())?;
    }
    Ok(())
}

pub fn load_startup_workbench(
    workbench: Option<&Path>,
    project: Option<&Path>,
    profile: Option<&Path>,
    history: &Path,
) -> Result<LoadedWorkbench, String> {
    if workbench.is_none() && project.is_none() && profile.is_none() {
        match fs::read(history) {
            Ok(bytes) => {
                let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                let path = saved["projectPath"].as_str().ok_or("工程路径记录无效")?;
                return resolve_selection(Path::new(path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(load_workbench(workbench, project, profile))
}

pub fn resolve_selection(path: &Path) -> Result<LoadedWorkbench, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("请选择工程文件或工程目录")?;
    let from_wb = path.is_file() && is_workbench_file(&path);
    let selected = if path.is_dir() {
        path.join(format!("{name}.rtcode.json"))
    } else if !path.is_file() {
        return Err(format!("找不到文件 {}", path.display()));
    } else if from_wb || is_project_file(&path) {
        path
    } else if let Some(project) = sibling(&path, "rtcode") {
        project
    } else {
        return Err("请选择 .rtcode.json 工程或 .rtstudio.json 工作台".into());
    };
    let wb = if let Some(wb_file) = sibling_workbench_for_project(&selected) {
        let doc = load_and_resolve_extends(&wb_file, 0)?;
        if !doc["workspaces"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            return Err(format!("工作台缺少页面定义, {}", wb_file.display()));
        }
        if from_wb && let Some(target) = doc["project"].as_str().filter(|s| !s.is_empty()) {
            let target = wb_file.with_file_name(target);
            if !target.is_file() {
                return Err(format!("工作台引用的工程不存在, {}", target.display()));
            }
        }
        assemble_workbench(
            doc,
            Some(wb_file),
            (!from_wb).then_some(selected.as_path()),
            None,
        )
    } else {
        assemble_workbench(default_document(), None, Some(&selected), None)
    };
    let project = wb
        .project_path
        .as_deref()
        .ok_or("工作台没有关联工程, 请选择 .rtcode.json 文件")?;
    let bytes = fs::read(project).map_err(|e| format!("读取 {} 失败, {e}", project.display()))?;
    let raw: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("解析 {} 失败, {e}", project.display()))?;
    if !(crate::ui::extension::current().validate_project)(&raw) {
        return Err(format!(
            "{} 不是有效的工程文件, 请选择 .rtcode.json 或 .rtstudio.json",
            project.display()
        ));
    }
    Ok(wb)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = r#"{"schema":"sample/v1","name":"Example"}"#;

    #[test]
    fn launch_restores_the_last_project_without_requiring_generated_files() {
        crate::ui::extension::with_test_default(|| {
            let dir = tempfile::tempdir().unwrap();
            let history = dir.path().join("last_project.json");
            let a = dir.path().join("工程 A.rtcode.json");
            let b = dir.path().join("工程 B.rtcode.json");
            for file in [&a, &b] {
                fs::write(file, PROJECT).unwrap();
                remember_project(&history, file).unwrap();
            }
            let restored = load_startup_workbench(None, None, None, &history).unwrap();
            assert_eq!(restored.project_path.as_ref(), Some(&b));
            assert!(restored.workbench_path.is_none());
            let explicit = load_startup_workbench(None, Some(&a), None, &history).unwrap();
            assert_eq!(explicit.project_path.as_ref(), Some(&a));
            fs::remove_file(&b).unwrap();
            assert!(load_startup_workbench(None, None, None, &history).is_err());
            fs::write(&history, "{").unwrap();
            assert!(load_startup_workbench(None, None, None, &history).is_err());
            assert!(empty_workbench().project_path.is_none());
            let wb = dir.path().join("example.rtstudio.json");
            fs::write(&wb, r#"{"workspaces":[{}],"project":"工程 A.rtcode.json"}"#).unwrap();
            let explicit = load_startup_workbench(Some(&wb), None, None, &history).unwrap();
            assert_eq!(explicit.workbench_path.as_ref(), Some(&wb));
        });
    }

    #[test]
    fn bad_selections_do_not_reuse_a_workspace_project() {
        crate::ui::extension::with_test_default(|| {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("测试 工程");
            fs::create_dir(&root).unwrap();
            let old = root.join("测试 工程.json");
            fs::write(&old, r#"{"configuration":{"target":{"mcu":"chip"}}}"#).unwrap();
            assert!(resolve_selection(&root).is_err());
            assert!(resolve_selection(&old).is_err());
            let file = root.join("测试 工程.rtcode.json");
            assert!(resolve_selection(&file).is_err());
            for bad in [
                "{",
                "{}",
                r#"{"schema":"sample/v1"}"#,
                r#"{"schema":"rtlink-profile/v1","schemaVersion":3}"#,
                r#"{"name":"no project","schema":"rtlink-profile/v1"}"#,
                r#"{"configuration":{"target":{"mcu":"chip"}}}"#,
                r#"{"schema":"sample/v0","target":{"mcu":"chip"}}"#,
            ] {
                fs::write(&file, bad).unwrap();
                assert!(resolve_selection(&file).is_err());
            }
            fs::write(&file, PROJECT).unwrap();
            let wb = resolve_selection(&file).unwrap();
            assert_eq!(wb.project_path, Some(file.clone()));
            assert!(wb.workbench_path.is_none());
            let view = root.join("测试 工程.rtstudio.json");
            fs::write(
                &view,
                r#"{"workspaces":[{}],"project":"missing.rtcode.json"}"#,
            )
            .unwrap();
            assert!(resolve_selection(&view).is_err());
        });
    }
}
