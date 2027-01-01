use std::{fs, path::PathBuf};

pub fn yita_dir() -> PathBuf {
    thread_local! {
        static ROOT: tempfile::TempDir = make_workspace();
    }
    ROOT.with(|root| root.path().join("projects/YITA_100P_C"))
}

fn make_workspace() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("projects/YITA_100P_C");
    let wb_dir = root.path().join("master/workbench");
    let pages_dir = wb_dir.join("pages");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&pages_dir).unwrap();
    let mut repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    while !repo.join("projects").is_dir() {
        repo = repo.parent().expect("repo root").to_path_buf();
    }
    fs::copy(
        repo.join("master/workbench/workbench.rtstudio.json"),
        wb_dir.join("workbench.rtstudio.json"),
    )
    .unwrap();
    for entry in fs::read_dir(repo.join("master/workbench/pages")).unwrap() {
        let p = entry.unwrap().path();
        if p.is_file() {
            fs::copy(&p, pages_dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let source = include_bytes!("../../projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    fs::write(dir.join("YITA_100P_C.rtcode.json"), source).unwrap();
    let raw = serde_json::from_slice(source).unwrap();
    let view = rtcode::build_view(&rtcode::project_schema::expand_project(&raw));
    rtcode::rtlink_profile::write_companion_profiles(&dir, &view).unwrap();
    root
}
