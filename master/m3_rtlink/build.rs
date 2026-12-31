use std::{env, path::Path};

fn live_targets() {
    let local_catalog = Path::new("catalog/platforms");
    let catalog = if local_catalog.is_dir() {
        local_catalog
    } else {
        Path::new("../shared/catalog/platforms")
    };
    println!("cargo:rerun-if-changed={}", catalog.display());
    let mut rules = std::collections::BTreeMap::new();
    for file in std::fs::read_dir(catalog).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|s| s != "json") {
            continue;
        }
        let platform: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let debug = &platform["debug"];
        if let Some(core) = debug["liveSwdCore"].as_str() {
            let device = debug["device"].as_str().expect("missing debug device");
            assert!(!core.is_empty() && !device.is_empty());
            assert!(
                rules
                    .insert(device.to_ascii_lowercase(), core.to_owned())
                    .is_none()
            );
        }
    }
    let table = rules.into_iter().collect::<Vec<_>>();
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("live_targets.rs"), format!("&{table:?}")).unwrap();
}

fn main() {
    live_targets();
    println!("cargo:rerun-if-changed=native/ethercat");
    println!("cargo:rerun-if-changed=vendor/soem");
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let os = match target.as_str() {
        "windows" => "win32",
        "linux" => "linux",
        "macos" => "macosx",
        _ => panic!("EtherCAT currently supports Windows, Linux and macOS"),
    };
    let root = Path::new("vendor/soem");
    let configure = |b: &mut cc::Build| {
        b.include(root.join("soem"))
            .include(root.join("osal"))
            .include(root.join("osal").join(os))
            .include(root.join("oshw").join(os))
            .define("EC_VER1", None);
        if target == "windows" {
            b.define("WIN32", None)
                .define("_CRT_SECURE_NO_WARNINGS", None)
                .include(root.join("oshw/win32/wpcap/Include"));
        }
    };
    let mut vendor = cc::Build::new();
    configure(&mut vendor);
    vendor.warnings(false);
    for directory in [
        root.join("soem"),
        root.join("osal").join(os),
        root.join("oshw").join(os),
    ] {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let p = entry.path();
            if p.file_name().and_then(|n| n.to_str()) == Some("nicdrv.c") {
                continue;
            }
            if p.extension().is_some_and(|ext| ext == "c") {
                vendor.file(p);
            }
        }
    }
    vendor.compile("ethercat_soem");

    let mut native = cc::Build::new();
    configure(&mut native);
    native
        .warnings(true)
        .warnings_into_errors(true)
        .flag_if_supported("/wd4200")
        .flag_if_supported("/wd4201")
        .file("native/ethercat/bridge.c")
        .file("native/ethercat/bus_health.c")
        .file("native/ethercat/station_alias.c");
    if target == "windows" {
        native
            .file("native/ethercat/npcap.c")
            .file("native/ethercat/nicdrv_win32.c");
        println!("cargo:rustc-link-lib=ws2_32");
        println!("cargo:rustc-link-lib=winmm");
    } else {
        println!("cargo:rustc-link-lib=pthread");
        if target == "linux" {
            native.file("native/ethercat/nicdrv_linux.c");
        } else if target == "macos" {
            native.file("native/ethercat/nicdrv_macos.c");
            println!("cargo:rustc-link-lib=pcap");
        }
    }
    native.compile("ethercat_native");
}
