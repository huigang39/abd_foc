use crate::store::write_atomic;
use abd_core::Project;
use std::{fs, path::Path};

pub fn load_project(path: &Path) -> Result<Project, String> {
    let read_error = |error| abd_core::diagnostics::io_error("打开工程", path, &error);
    let metadata = fs::metadata(path).map_err(read_error)?;
    if metadata.len() > 4 * 1024 * 1024 {
        return Err(abd_core::tr!("rtstore.project_too_large").into());
    }
    let value: serde_json::Value = serde_json::from_slice(&fs::read(path).map_err(read_error)?)
        .map_err(|error| {
            abd_core::diagnostics::message(
                "工程文件格式不正确。",
                format!(
                    "请检查第 {} 行、第 {} 列，或重新选择工程 JSON 文件。",
                    error.line(),
                    error.column()
                ),
                format!("{}\n{error}", path.display()),
            )
        })?;
    if value.get("schemaVersion").is_some() {
        return abd_core::configuration::Configuration::parse(value).map(Project::from_configuration);
    }
    let mut p: Project = serde_json::from_value(value)
        .map_err(|e| abd_core::tr!("rtstore.invalid_project_format", error = e))?;
    if p.schema_version != 1 {
        return Err(abd_core::tr!(
            "rtstore.unsupported_project_version",
            version = p.schema_version
        ));
    }
    if let Some(config) = &mut p.configuration {
        *config = abd_core::configuration::Configuration::parse(config.0.clone())?;
    }
    Ok(p)
}
pub fn save_project(path: &Path, project: &Project) -> Result<(), String> {
    if let Some(config) = &project.configuration {
        let mut doc = config.0.clone();
        doc["schemaVersion"] = serde_json::json!(2);
        doc["name"] = serde_json::json!(project.name);
        doc["revision"] = serde_json::json!(project.revision);
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        let parsed: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| abd_core::tr!("rtstore.unsavable_number").to_owned())?;
        abd_core::configuration::Configuration::parse(parsed)?;
        return write_atomic(path, &bytes);
    }
    let bytes = serde_json::to_vec_pretty(project).map_err(|e| e.to_string())?;
    serde_json::from_slice::<Project>(&bytes)
        .map_err(|_| abd_core::tr!("rtstore.unsavable_number").to_owned())?;
    write_atomic(path, &bytes)
}
