use super::*;
use std::path::{Path, PathBuf};

pub struct CompanionProfiles {
    pub studio_path: PathBuf,
    pub link_path: PathBuf,
    pub scope_path: PathBuf,
    pub link: Value,
    pub scope: Value,
}

impl CompanionProfiles {
    pub fn notify(&self) {
        notify_local_daemons(Some(&self.link_path), None, Some(&self.scope_path), None);
    }
}

fn write_document(path: &Path, doc: &mut Value) -> Result<(), String> {
    let previous = std::fs::read(path).ok();
    if let Some(bytes) = &previous
        && let Ok(mut existing) = serde_json::from_slice::<Value>(bytes)
    {
        for key in ["custom", "overrides"] {
            if doc.get(key).is_some() && existing[key].is_object() {
                doc[key] = existing[key].take();
            }
        }
        if doc.get("extends").is_some()
            && existing["extends"].as_str().is_some_and(|s| !s.is_empty())
        {
            doc["extends"] = existing["extends"].take();
        }
    }
    let bytes = serde_json::to_vec_pretty(doc).map_err(|e| e.to_string())?;
    if previous.as_ref() != Some(&bytes) {
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

pub fn write_companion_profiles(
    output_dir: &Path,
    project: &Value,
) -> Result<CompanionProfiles, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let name = project["name"].as_str().unwrap_or("project");
    let stem = crate::rtscope_profile::safe_stem_name(name);
    let mut profiles = CompanionProfiles {
        studio_path: output_dir.join(format!("{stem}.rtstudio.json")),
        link_path: output_dir.join(format!("{stem}.rtlink.json")),
        scope_path: output_dir.join(format!("{stem}.rtscope.json")),
        link: build_rtlink_profile(project, None),
        scope: crate::rtscope_profile::build_rtscope_profile(project),
    };
    let mut studio = json!({
        "schema": "rtstudio-workbench/v1",
        "name": name,
        "extends": workbench_template(output_dir),
        "project": format!("{stem}.rtcode.json"),
        "rtlinkProfile": format!("{stem}.rtlink.json"),
        "rtscopeProfile": format!("{stem}.rtscope.json"),
        "overrides": {},
        "custom": {}
    });
    write_document(&profiles.scope_path, &mut profiles.scope)?;
    write_document(&profiles.link_path, &mut profiles.link)?;
    write_document(&profiles.studio_path, &mut studio)?;
    Ok(profiles)
}

fn workbench_template(output_dir: &Path) -> String {
    let template = "catalog/templates/joint-module.rtstudio.json";
    let depth = output_dir
        .canonicalize()
        .ok()
        .and_then(|directory| {
            directory
                .ancestors()
                .position(|parent| parent.join(template).is_file())
        })
        .unwrap_or(2);
    format!("{}{template}", "../".repeat(depth))
}

#[test]
fn workbench_inherits_nearest_catalog_and_preserves_custom_overrides() {
    let root = tempfile::tempdir().unwrap();
    let template = root
        .path()
        .join("catalog/templates/joint-module.rtstudio.json");
    std::fs::create_dir_all(template.parent().unwrap()).unwrap();
    std::fs::write(&template, "{}").unwrap();
    let dir = root.path().join("projects/subgroup/project");
    let mut project = crate::configuration::load_empty_template();
    project["name"] = json!("project");
    let file = write_companion_profiles(&dir, &project)
        .unwrap()
        .studio_path;
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
    let mut doc = read();
    assert_eq!(
        doc["extends"],
        "../../../catalog/templates/joint-module.rtstudio.json"
    );
    assert_eq!(
        dir.join(doc["extends"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        template.canonicalize().unwrap()
    );
    doc["extends"] = json!("local.json");
    doc["overrides"] = json!({"title":"Local"});
    std::fs::write(&file, doc.to_string()).unwrap();
    write_companion_profiles(&dir, &project).unwrap();
    assert_eq!(read(), doc);
}
