pub mod boards;
mod configuration_map;
pub mod contracts;
pub mod core_deployment;
pub mod drivers;
pub mod ethercat;
pub mod flash;
pub mod foc;
pub(crate) mod gate_driver;
pub mod modules;
pub mod schedule;
pub mod source;
pub mod timing;

pub use boards::{foc_board, hpm as hpm_board};
pub(crate) use boards::{generic as generic_board, stm32 as stm32_board};
pub(crate) use foc::{flux as foc_flux, library as foc_library, sliding as foc_sliding};
pub use foc::{policy as foc_policy, torque as foc_torque, torque_control as foc_torque_control};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub fn catalog() -> Arc<Value> {
    crate::runtime_configuration::catalog()
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
pub fn at<'a>(project: &'a Value, module: &str, key: &str) -> &'a Value {
    &project["instances"][module]["parameters"][key]
}
pub fn enabled(project: &Value, id: &str) -> bool {
    project["instances"][id]["enabled"] == true
}
pub fn issue(code: &str, message: &str, path: &str) -> Value {
    let module = if path.starts_with("design.moduleContracts.") {
        path.split('.').nth(2).unwrap_or("")
    } else if path == "target" {
        "hw-platform"
    } else {
        path.split('.').next().unwrap_or("")
    };
    let mut issue = json!({"code":code,"id":format!("generator-{code}-{path}"),"level":"error","title":"构建条件未满足","message":message,"path":path});
    if array(&catalog()["modules"])
        .iter()
        .any(|item| item["id"] == module)
    {
        issue["moduleId"] = module.into();
    }
    issue
}
pub(crate) fn write_with_notices(
    path: &Path,
    content: impl AsRef<[u8]>,
) -> Result<Vec<String>, String> {
    let content = content.as_ref();
    let (rendered, notices) = source::render::format_for_write(path, content)?;
    let final_bytes = rendered.as_deref().map_or(content, str::as_bytes);
    if path.is_file()
        && std::fs::read(path)
            .ok()
            .is_some_and(|existing| existing.as_slice() == final_bytes)
    {
        return Ok(notices);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, final_bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(notices)
}
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    write_with_notices(path, content).map(|_| ())
}
pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
}
pub struct Generator {
    firmware_root: PathBuf,
}
impl Generator {
    pub fn new(workspace: impl AsRef<Path>) -> Self {
        let workspace = workspace.as_ref();
        Self {
            firmware_root: crate::paths::resolve_codebase(workspace),
        }
    }
    pub fn with_assets(workspace: impl AsRef<Path>, assets: impl AsRef<Path>) -> Self {
        Self {
            firmware_root: foc::locate(workspace.as_ref(), assets.as_ref()),
        }
    }
    pub fn library_identity(&self) -> Result<Value, String> {
        foc::library_identity(&self.firmware_root)
    }
    pub fn module_source(&self, id: &str) -> Result<Value, String> {
        foc::module_source(&self.firmware_root, id)
    }
    pub fn inspect(&self, project: &Value) -> Value {
        foc::inspect(&self.firmware_root, project)
    }
    pub fn write_project(&self, root: &Path, project: &Value) -> Result<Vec<Value>, String> {
        foc::write_project(&self.firmware_root, root, project)
    }
    pub fn generate(&self, output: &Path, project: &Value) -> Result<Value, String> {
        foc::generate(&self.firmware_root, output, project)
    }
    pub(crate) fn generate_with_inspection(
        &self,
        output: &Path,
        project: &Value,
        inspection: Option<&Value>,
        write_manifest: bool,
    ) -> Result<Value, String> {
        foc::generate_with_inspection(
            &self.firmware_root,
            output,
            project,
            inspection,
            write_manifest,
        )
    }
}

#[cfg(test)]
mod write_tests {
    use super::*;

    #[test]
    fn unchanged_c_and_h_writes_strip_comments_in_memory_and_preserve_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let header = dir.path().join("sample.h");
        let source = dir.path().join("sample.c");
        let raw_h = concat!(
            "#ifndef SAMPLE_H\r\n#define SAMPLE_H\r\n",
            "/",
            "* block *",
            "/\r\nint foo(void);\r\n#endif\r\n"
        );
        let raw_c = concat!(
            "#include \"sample.h\"\r\n",
            "/",
            "/ line\r\nint foo(void) { return 7; }\r\n"
        );
        write(&header, raw_h).unwrap();
        write(&source, raw_c).unwrap();
        let h_text = std::fs::read_to_string(&header).unwrap();
        let c_text = std::fs::read_to_string(&source).unwrap();
        assert!(!h_text.contains("block"));
        assert!(!c_text.contains("line"));
        assert!(h_text.contains("#define SAMPLE_H\n\nint foo(void);\n\n#endif\n"));

        let past = filetime_backdate(&header);
        let past_c = filetime_backdate(&source);
        write(&header, raw_h).unwrap();
        write(&source, raw_c).unwrap();
        assert_eq!(
            std::fs::metadata(&header).unwrap().modified().unwrap(),
            past
        );
        assert_eq!(
            std::fs::metadata(&source).unwrap().modified().unwrap(),
            past_c
        );
    }

    fn filetime_backdate(path: &Path) -> std::time::SystemTime {
        let target = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let _ = file.set_modified(target);
        std::fs::metadata(path).unwrap().modified().unwrap()
    }
}
