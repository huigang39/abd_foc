use std::{
    fs,
    path::{Path, PathBuf},
};

fn generate_workbench_bundle(out: &Path) {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let local_wb = manifest_dir.join("workbench");
    let wb_dir = if local_wb.is_dir() {
        local_wb
    } else {
        manifest_dir.join("../workbench")
    };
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
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    generate_workbench_bundle(&out);
    println!("cargo:rerun-if-env-changed=RTSTUDIO_VERIFIER_FILE");
    let file = std::env::var_os("RTSTUDIO_VERIFIER_FILE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".abd-foc-release/developer.verifier"))
        });
    if let Some(file) = file {
        println!("cargo:rerun-if-changed={}", file.display());
        if let Ok(verifier) = fs::read_to_string(file) {
            let verifier = verifier.trim();
            assert!(
                verifier.len() == 64
                    && verifier
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/'),
                "Invalid developer verifier"
            );
            println!("cargo:rustc-env=RTSTUDIO_DEVELOPER_VERIFIER={verifier}");
        } else if std::env::var_os("RTSTUDIO_RELEASE_VERSION").is_some() {
            panic!("Missing developer verifier for release");
        }
    }
    println!("cargo:rerun-if-env-changed=RTSTUDIO_RELEASE_VERSION");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest.xml");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("RTSTUDIO_RELEASE_VERSION")
            .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
        let numeric = version
            .split('-')
            .next()
            .unwrap()
            .split('.')
            .map(|part| part.parse::<u16>().expect("invalid Windows version"))
            .collect::<Vec<_>>();
        assert!(
            numeric.len() == 3
                && version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        );
        fs::write(
            out.join("app_version.h"),
            format!(
                "#define APP_NUMERIC_VERSION {},{},{},0\n#define APP_VERSION_TEXT \"{version}\"\n",
                numeric[0], numeric[1], numeric[2]
            ),
        )
        .expect("failed to write Windows application version");
        embed_resource::compile_for(
            "assets/app.rc",
            ["rtstudio"],
            embed_resource::ParamsIncludeDirs([out]),
        )
        .manifest_required()
        .expect("failed to embed rtstudio application icon and manifest");
    }
}
