fn main() {
    println!("cargo:rerun-if-env-changed=RTSTUDIO_VERIFIER_FILE");
    let file = std::env::var_os("RTSTUDIO_VERIFIER_FILE")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| {
                    let home = std::path::PathBuf::from(home);
                    let current = home.join(".abd-foc-release/developer.verifier");
                    let legacy = home.join(".rtstudio-release/developer.verifier");
                    if current.is_file() {
                        current
                    } else {
                        println!("cargo:rerun-if-changed={}", current.display());
                        legacy
                    }
                })
        });
    if let Some(file) = file {
        println!("cargo:rerun-if-changed={}", file.display());
        if let Ok(verifier) = std::fs::read_to_string(file) {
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
    println!("cargo:rerun-if-changed=../../assets/app.rc");
    println!("cargo:rerun-if-changed=../../assets/app.manifest.xml");
    println!("cargo:rerun-if-changed=../../assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("RTSTUDIO_RELEASE_VERSION")
            .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
        let numeric = version.split('-').next().unwrap().split('.')
            .map(|part| part.parse::<u16>().expect("invalid Windows version"))
            .collect::<Vec<_>>();
        assert!(numeric.len() == 3 && version.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)));
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(out.join("abd_version.h"), format!(
            "#define ABD_NUMERIC_VERSION {},{},{},0\n#define ABD_VERSION_TEXT \"{version}\"\n",
            numeric[0], numeric[1], numeric[2]
        )).expect("failed to write Windows application version");
        embed_resource::compile_for("../../assets/app.rc", ["rtstudio"], embed_resource::ParamsIncludeDirs([out]))
            .manifest_required()
            .expect("failed to embed rtstudio application icon and manifest");
    }
}
