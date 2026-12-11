use std::{env, path::Path};

fn main() {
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
    let mut build = cc::Build::new();
    build
        .include(root.join("soem"))
        .include(root.join("osal"))
        .include(root.join("osal").join(os))
        .include(root.join("oshw").join(os))
        .define("EC_VER1", None)
        .warnings(false)
        .file("native/ethercat/bridge.c")
        .file("native/ethercat/bus_health.c")
        .file("native/ethercat/station_alias.c");
    for directory in [
        root.join("soem"),
        root.join("osal").join(os),
        root.join("oshw").join(os),
    ] {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry.path().extension().is_some_and(|ext| ext == "c") {
                build.file(entry.path());
            }
        }
    }
    if target == "windows" {
        build
            .define("WIN32", None)
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .include(root.join("oshw/win32/wpcap/Include"))
            .file("native/ethercat/npcap.c");
        println!("cargo:rustc-link-lib=ws2_32");
        println!("cargo:rustc-link-lib=winmm");
    } else {
        println!("cargo:rustc-link-lib=pthread");
        if target == "macos" {
            println!("cargo:rustc-link-lib=pcap");
        }
    }
    build.compile("abd_soem");
}
