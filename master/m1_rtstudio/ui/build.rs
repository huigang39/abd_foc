use std::{
    fs,
    path::{Path, PathBuf},
};

fn generate_workbench_bundle(out: &Path) {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let wb_dir = [
        manifest_dir.join("workbench"),
        manifest_dir.join("../workbench"),
        manifest_dir.join("../../workbench"),
    ]
    .into_iter()
    .find(|p| p.is_dir())
    .expect("master/workbench directory");
    let wb_file = wb_dir.join("workbench.rtstudio.json");
    let pages_dir = wb_dir.join("pages");
    println!("cargo:rerun-if-changed={}", wb_file.display());
    println!("cargo:rerun-if-changed={}", pages_dir.display());
    let wb_canonical = wb_file
        .canonicalize()
        .expect("master/workbench/workbench.rtstudio.json");
    let mut pages = Vec::new();
    for entry in fs::read_dir(&pages_dir).expect("master/workbench/pages") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "json") {
            println!("cargo:rerun-if-changed={}", path.display());
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let canonical = path.canonicalize().unwrap();
            pages.push((format!("pages/{name}"), canonical));
        }
    }
    pages.sort_by(|a, b| a.0.cmp(&b.0));
    let mut code = format!(
        "pub const WORKBENCH_JSON: &str = include_str!({:?});\npub const WORKBENCH_PAGES: &[(&str, &str)] = &[\n",
        wb_canonical
    );
    for (rel, path) in pages {
        code.push_str(&format!("    ({rel:?}, include_str!({:?})),\n", path));
    }
    code.push_str("];\n");
    fs::write(out.join("workbench_bundle.rs"), code).expect("write workbench_bundle.rs");
}

fn main() {
    println!("cargo:rerun-if-env-changed=RTSTUDIO_RELEASE_VERSION");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    generate_workbench_bundle(&out);
}
