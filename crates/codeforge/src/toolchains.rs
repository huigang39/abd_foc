use crate::process;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

fn compiler_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.trim_end_matches(".exe");
    matches!(name, "arm-none-eabi-gcc" | "armclang" | "armcc")
        || name.starts_with("riscv") && name.ends_with("-elf-gcc")
}
fn scan(dir: &Path, depth: u8, visited: &mut HashSet<PathBuf>, files: &mut HashSet<PathBuf>) {
    if visited.len() >= 3000 {
        return;
    }
    let Ok(real) = dir.canonicalize() else { return };
    if !visited.insert(real.clone()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(real) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_file() && compiler_name(&name) {
            if let Ok(path) = path.canonicalize() {
                files.insert(path);
            }
        } else if depth > 0
            && path.is_dir()
            && ![
                "pack",
                "packs",
                "include",
                "lib",
                "libexec",
                "share",
                "doc",
                "docs",
                "node_modules",
                "examples",
            ]
            .contains(&name.to_ascii_lowercase().as_str())
        {
            scan(&path, depth - 1, visited, files);
        }
    }
}
pub fn sibling(compiler: &Path, stem: &str) -> Option<PathBuf> {
    [format!("{stem}.exe"), stem.into()]
        .iter()
        .map(|name| compiler.parent().unwrap().join(name))
        .find(|p| p.is_file())
}
pub fn discover(root: &Path) -> Vec<Value> {
    let mut visited = HashSet::new();
    let mut files = HashSet::new();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        scan(&dir, 0, &mut visited, &mut files);
    }
    for key in [
        "ACTUATOR_GCC_PREFIX",
        "GCC_ARM_PATH",
        "ARM_COMPILER_PATH",
        "ARM_COMPILER6_PATH",
        "ACTUATOR_ARMCLANG",
    ] {
        if let Ok(value) = std::env::var(key) {
            for candidate in [
                value.clone(),
                format!("{value}gcc"),
                format!("{value}gcc.exe"),
            ] {
                let path = PathBuf::from(candidate);
                if path.is_file()
                    && compiler_name(&path.file_name().unwrap().to_string_lossy())
                    && let Ok(path) = path.canonicalize()
                {
                    files.insert(path);
                }
            }
            scan(Path::new(&value), 4, &mut visited, &mut files);
        }
    }
    let mut roots = vec![root.join(".workbench-local/toolchains")];
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(folder) = std::env::var(key)
            && let Ok(entries) = std::fs::read_dir(folder)
        {
            for entry in entries.flatten() {
                if ["arm", "gnu arm", "keil", "mdk"].iter().any(|prefix| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with(prefix)
                }) {
                    roots.push(entry.path());
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        for name in [
            "gcc-arm-embedded",
            "arm-none-eabi-gcc",
            "gcc-arm-none-eabi",
            "arm-gnu-toolchain",
        ] {
            roots.push(PathBuf::from(&home).join("scoop/apps").join(name));
        }
    }
    if cfg!(windows) {
        roots.extend(
            [
                "C:/Keil_v5/ARM",
                "C:/Keil/ARM",
                "D:/Keil_v5/ARM",
                "D:/Keil/ARM",
            ]
            .map(PathBuf::from),
        );
    }
    for dir in roots {
        scan(&dir, 6, &mut visited, &mut files);
    }
    let mut files: Vec<_> = files.into_iter().collect();
    files.sort();
    files.iter().filter_map(|file| inspect(file).ok()).collect()
}
fn version_command(file: &Path, args: &[&str]) -> Result<String, String> {
    process::run(
        file,
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        file.parent().unwrap(),
        Duration::from_secs(4),
    )
    .map(|s| s.trim().into())
}
fn inspect(file: &Path) -> Result<Value, String> {
    let name = file
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .to_ascii_lowercase();
    let driver = if name == "armclang" {
        "armclang"
    } else if name == "armcc" {
        "armcc"
    } else {
        "gcc"
    };
    let family = if driver == "gcc" { "gcc" } else { "armclang" };
    let (version, target) = if driver == "gcc" {
        (
            version_command(file, &["-dumpfullversion", "-dumpversion"])?
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string(),
            version_command(file, &["-dumpmachine"])?,
        )
    } else {
        let description = version_command(
            file,
            &[if driver == "armcc" {
                "--vsn"
            } else {
                "--version"
            }],
        )?;
        let re=regex::Regex::new(r"(?i)(?:version|Compiler(?: for Embedded)?[,]?)\s*(\d+(?:\.\d+){1,3})(?:[^\r\n]*?build\s*(\d+))?").unwrap();
        let cap = re
            .captures(&description)
            .ok_or("无法识别 Arm Compiler 版本。")?;
        let mut version = cap[1].to_string();
        if let Some(build) = cap.get(2) {
            version.push('.');
            version.push_str(build.as_str());
        }
        (version, "arm-none-eabi".into())
    };
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("编译器版本无效。".into());
    }
    if target != "arm-none-eabi" && !(target.starts_with("riscv") && target.ends_with("-elf")) {
        return Err("编译器目标无效。".into());
    }
    let archive = if driver == "gcc" {
        format!("{}ar", name.trim_end_matches("gcc"))
    } else {
        "armar".into()
    };
    let archiver = sibling(file, &archive);
    let lto_archiver = if driver == "gcc" {
        sibling(file, &format!("{}gcc-ar", name.trim_end_matches("gcc")))
    } else {
        archiver.clone()
    };
    let parts: Vec<u32> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    let supported = target == "arm-none-eabi"
        && archiver.is_some()
        && (driver == "gcc"
            || driver == "armcc" && parts[0] == 5
            || driver == "armclang" && parts[0] == 6);
    let lto = supported
        && lto_archiver.is_some()
        && (driver == "gcc"
            || driver == "armclang" && parts[0] == 6 && parts.get(1).copied().unwrap_or(0) >= 22);

    let path = file
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();
    let normalized = if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.clone()
    };
    let id = format!(
        "toolchain-{}",
        &format!("{:x}", Sha256::digest(format!("{family}\0{normalized}")))[..24]
    );
    Ok(
        json!({"id":id,"compiler":family,"driver":driver,"version":version,"target":target,"supported":supported,"ltoSupported":lto,
        "optimizationLevels":if driver=="armcc"{vec!["O0","O1","O2","O3","Os"]}else{vec!["O0","Og","O1","O2","O3","Os","Oz"]},
        "label":format!("{} {version}",if driver=="gcc"{"GCC"}else{"Arm Compiler"}),"location":file.parent().and_then(Path::parent).and_then(Path::file_name).map(|s|s.to_string_lossy()),
        "executable":path,"archiver":archiver,"ltoArchiver":lto_archiver,
        "prefix":if driver=="gcc" {Some(path.trim_end_matches("gcc.exe").trim_end_matches("gcc"))} else {None},
        "reason":if supported{""}else{"编译器目标或归档工具未满足构建要求。"}}),
    )
}
pub fn public(item: &Value) -> Value {
    let mut v = item.clone();
    for key in ["executable", "prefix", "archiver", "ltoArchiver"] {
        v.as_object_mut().unwrap().remove(key);
    }
    v
}
pub fn resolve(root: &Path, project: &Value) -> Result<Value, String> {
    let build = &project["build"];
    let items: Vec<_> = discover(root)
        .into_iter()
        .filter(|i| {
            i["compiler"] == build["compiler"]
                && build["version"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || i["version"] == s.trim())
                && build["toolchainId"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || i["id"] == s)
        })
        .collect();
    if items.len() != 1 {
        return Err("所选编译器版本或安装路径已不可用或不唯一，请重新选择。".into());
    }
    if items[0]["supported"] != true {
        return Err(items[0]["reason"]
            .as_str()
            .unwrap_or("编译器不支持。")
            .into());
    }
    Ok(items[0].clone())
}
