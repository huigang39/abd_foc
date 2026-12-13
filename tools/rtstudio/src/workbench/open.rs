use super::*;

fn companion(dir: &Path, stem: &str) -> Result<PathBuf, String> {
    ["rtcode.json", "json"]
        .into_iter()
        .map(|ext| dir.join(format!("{stem}.{ext}")))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("在 {} 中找不到 {stem}.rtcode.json", dir.display()))
}

pub fn resolve_selection(path: &Path) -> Result<LoadedWorkbench, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("请选择工程文件或工程目录")?;
    let dir = path.parent().ok_or("工程路径无效")?;
    let lower = name.to_ascii_lowercase();
    let selected = if path.is_dir() {
        companion(&path, name)?
    } else if !path.is_file() {
        return Err(format!("找不到文件 {}", path.display()));
    } else if let Some(suffix) = [".rtlink.json", ".rtscope.json"]
        .iter()
        .find(|s| lower.ends_with(**s))
    {
        companion(dir, &name[..name.len() - suffix.len()])?
    } else {
        path.clone()
    };
    let from_wb = lower.ends_with(".rtstudio.json");
    let file = if from_wb {
        Some(path.clone())
    } else {
        sibling_rtstudio_for_project(&selected)
    };
    let wb = if let Some(wb_file) = file {
        let doc = load_and_resolve_extends(&wb_file, 0)?;
        if !doc["workspaces"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            return Err(format!("工作台缺少页面定义，{}", wb_file.display()));
        }
        let base = wb_file.parent().ok_or("无法确定工作台所在目录")?;
        if from_wb && let Some(target) = doc["project"].as_str().filter(|s| !s.is_empty()) {
            let target = base.join(target);
            if !target.is_file() {
                return Err(format!("工作台引用的工程不存在，{}", target.display()));
            }
        }
        assemble_workbench(
            doc,
            Some(base.to_owned()),
            Some(wb_file),
            (!from_wb).then_some(selected.as_path()),
            None,
        )
    } else {
        load_workbench(None, Some(&selected), None)
    };
    let project = wb
        .project_path
        .as_deref()
        .ok_or("工作台没有关联工程，请选择 .rtcode.json 文件")?;
    let bytes = fs::read(project).map_err(|e| format!("读取 {} 失败，{e}", project.display()))?;
    let raw: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("解析 {} 失败，{e}", project.display()))?;
    let cfg = raw
        .get("configuration")
        .filter(|c| c.is_object())
        .unwrap_or(&raw);
    let known_schema = cfg["schema"]
        .as_str()
        .is_some_and(|s| s.starts_with("actuator-project/"));
    if !cfg.is_object()
        || (!known_schema
            && !["board", "target", "instances", "catalog", "design"]
                .iter()
                .any(|&k| cfg[k].is_object()))
    {
        return Err(format!(
            "{} 不是有效的工程文件，请选择 .rtcode.json 或 .rtstudio.json",
            project.display()
        ));
    }
    Ok(wb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_yita_selections_resolve_the_same_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let dir = root.join("projects/YITA_100P");
        for item in [
            "",
            "YITA_100P.rtcode.json",
            "YITA_100P.rtstudio.json",
            "YITA_100P.rtlink.json",
            "YITA_100P.rtscope.json",
        ] {
            let wb = resolve_selection(&dir.join(item)).unwrap();
            assert_eq!(wb.doc["name"], "YITA_100P");
            assert_eq!(wb.project_path, Some(dir.join("YITA_100P.rtcode.json")));
        }
    }

    #[test]
    fn bad_selections_do_not_reuse_a_workspace_project() {
        let root = std::env::temp_dir().join(format!("rtstudio-open-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("测试 工程.json");
        assert!(resolve_selection(&file).is_err());
        for bad in [
            "{",
            "{}",
            r#"{"name":"no project","schema":"rtlink-profile/v3"}"#,
        ] {
            fs::write(&file, bad).unwrap();
            assert!(resolve_selection(&file).is_err());
        }
        fs::write(&file, r#"{"configuration":{"target":{"mcu":"chip"}}}"#).unwrap();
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
        fs::remove_file(view).unwrap();
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
