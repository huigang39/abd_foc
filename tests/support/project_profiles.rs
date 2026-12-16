use std::{fs, path::PathBuf};

/// Generate the companions in a private workspace without notifying running daemons.
pub fn yita_dir() -> PathBuf {
    thread_local! {
        static ROOT: tempfile::TempDir = make_workspace();
    }
    ROOT.with(|root| root.path().join("projects/YITA_100P"))
}

fn make_workspace() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("projects/YITA_100P");
    let templates = root.path().join("catalog/templates");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&templates).unwrap();
    fs::write(
        templates.join("joint-module.rtstudio.json"),
        include_bytes!("../../catalog/templates/joint-module.rtstudio.json"),
    )
    .unwrap();
    let source = include_bytes!("../../projects/YITA_100P/YITA_100P.rtcode.json");
    fs::write(dir.join("YITA_100P.rtcode.json"), source).unwrap();
    let raw = serde_json::from_slice(source).unwrap();
    let view = actuator_firmware::build_view(&actuator_firmware::project_v3::expand_v3_to_internal(&raw));
    actuator_firmware::rtlink_profile::write_companion_profiles(&dir, &view).unwrap();
    root
}
