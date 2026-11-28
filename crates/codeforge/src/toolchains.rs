use crate::process;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

fn compiler_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.trim_end_matches(".exe");
    matches!(name, "arm-none-eabi-gcc" | "armclang" | "armcc")
        || name.starts_with("riscv") && name.ends_with("-elf-gcc")
}
fn scan(dir: &Path, depth: u8, visited: &mut HashMap<PathBuf, u8>, files: &mut HashSet<PathBuf>) {
    if visited.len() >= 3000 {
        return;
    }
    let Ok(real) = dir.canonicalize() else { return };
    if visited.get(&real).is_some_and(|seen| *seen >= depth) {
        return;
    }
    visited.insert(real.clone(), depth);
    let Ok(entries) = std::fs::read_dir(real) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_file() && compiler_name(&name) {
            files.insert(path);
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

pub fn firmware_ready(item: &Value) -> bool {
    if item["supported"] != true {
        return false;
    }
    match item["driver"].as_str() {
        Some("gcc") => true,
        Some("armclang") => {
            let mut parts = item["version"].as_str().unwrap_or("").split('.');
            parts.next().and_then(|v| v.parse::<u32>().ok()) == Some(6)
                && parts
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0)
                    >= 22
        }
        _ => false,
    }
}

pub fn matches_id(item: &Value, selected: &str) -> bool {
    !selected.is_empty()
        && (item["id"] == selected
            || item["legacyIds"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|id| id == selected)))
}

fn path_id(family: &str, path: &Path) -> String {
    let identity = path.to_string_lossy();
    let normalized = if cfg!(windows) {
        identity.to_lowercase()
    } else {
        identity.into_owned()
    };
    format!(
        "toolchain-{}",
        &format!("{:x}", Sha256::digest(format!("{family}\0{normalized}")))[..24]
    )
}

fn renamed_ids(family: &str, identity: &Path) -> Vec<String> {
    let previous: PathBuf = identity
        .components()
        .map(|component| {
            if component.as_os_str() == "abd_foc" {
                std::ffi::OsStr::new("adb_foc")
            } else {
                component.as_os_str()
            }
        })
        .collect();
    // Only accept an old ID when its path still resolves to this very executable.
    // A different compiler with the same version must never satisfy the binding.
    if previous != identity && previous.canonicalize().ok().as_deref() == Some(identity) {
        vec![path_id(family, &previous)]
    } else {
        vec![]
    }
}

pub fn firmware_unavailable_reason(item: &Value) -> &str {
    if item["supported"] != true {
        item["reason"]
            .as_str()
            .unwrap_or("编译器或配套工具不完整。")
    } else if !firmware_ready(item) {
        "此固件需要 GNU Arm GCC 或 Arm Compiler 6.22 及以上的 6.x 版本。"
    } else {
        ""
    }
}

pub fn discover(root: &Path) -> Vec<Value> {
    let mut visited = HashMap::new();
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
                if path.is_file() && compiler_name(&path.file_name().unwrap().to_string_lossy()) {
                    let path = path
                        .parent()
                        .and_then(|p| p.canonicalize().ok())
                        .map(|p| p.join(path.file_name().unwrap()))
                        .unwrap_or(path);
                    files.insert(path);
                }
            }
            scan(Path::new(&value), 4, &mut visited, &mut files);
        }
    }
    let mut roots = vec![
        root.join(".workbench-local/toolchains"),
        root.join(".tools/arm-gcc/bin"),
        root.join(".tools/hpm-riscv/bin"),
    ];
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(folder) = std::env::var(key)
            && let Ok(entries) = std::fs::read_dir(folder)
        {
            for entry in entries.flatten() {
                if ["arm", "gnu arm", "keil", "mdk", "stmicroelectronics"]
                    .iter()
                    .any(|prefix| {
                        entry
                            .file_name()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .starts_with(prefix)
                    })
                {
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
                "C:/ST",
                "D:/ST",
            ]
            .map(PathBuf::from),
        );
    }
    // Desktop apps do not necessarily inherit the user's shell PATH.
    for prefix in ["/opt/homebrew", "/usr/local", "/opt/local"] {
        roots.push(PathBuf::from(prefix).join("bin"));
        for directory in ["Cellar", "Caskroom", "opt"] {
            installation_roots(&PathBuf::from(prefix).join(directory), &mut roots);
        }
    }
    for directory in ["/Applications", "/opt", "/usr/local"] {
        installation_roots(Path::new(directory), &mut roots);
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home = PathBuf::from(home);
        for directory in [
            "Applications",
            ".platformio/packages",
            ".eide/tools",
            ".local/share",
            ".local/opt",
        ] {
            installation_roots(&home.join(directory), &mut roots);
        }
        roots.push(home.join(".local/bin"));
    }
    for dir in roots {
        scan(&dir, 10, &mut visited, &mut files);
    }
    let mut files: Vec<_> = files.into_iter().collect();
    files.sort();
    inspect_candidates(&files)
}

fn inspect_candidates(files: &[PathBuf]) -> Vec<Value> {
    let mut items: Vec<_> = files.iter().filter_map(|file| inspect(file).ok()).collect();
    // A package manager may expose the same executable through multiple paths.
    // Prefer the entry point with its companion tools (e.g. Homebrew's bin/).
    items.sort_by_key(|item| {
        (
            !firmware_ready(item),
            item["executable"].as_str().unwrap_or("").to_owned(),
        )
    });
    let mut ids = HashSet::new();
    items.retain(|item| ids.insert(item["id"].as_str().unwrap_or("").to_owned()));
    items
}

fn installation_roots(directory: &Path, roots: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if [
            "arm",
            "gcc",
            "keil",
            "mdk",
            "stm32",
            "stmicroelectronics",
            "toolchain",
        ]
        .iter()
        .any(|part| name.contains(part))
        {
            roots.push(entry.path());
        }
    }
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
    let supported = (target == "arm-none-eabi" || (target.starts_with("riscv") && driver == "gcc"))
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
    let identity = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let id = path_id(family, &identity);
    let legacy_ids = renamed_ids(family, &identity);
    Ok(
        json!({"id":id,"legacyIds":legacy_ids,"compiler":family,"driver":driver,"version":version,"target":target,"supported":supported,"ltoSupported":lto,
        "optimizationLevels":if driver=="armcc"{vec!["O0","O1","O2","O3","Os"]}else{vec!["O0","Og","O1","O2","O3","Os","Oz"]},
        "label":format!("{} {version}",if driver=="gcc"{if target=="arm-none-eabi"{"GNU Arm GCC"}else{"RISC-V GCC"}}else{"Arm Compiler"}),"location":file.parent().and_then(Path::parent).and_then(Path::file_name).map(|s|s.to_string_lossy()),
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
pub fn matches_target(item: &Value, project: &Value) -> bool {
    let architecture = &rtcore::configuration::mcu_definition(
        project["target"]["mcu"].as_str().unwrap_or(""),
    )["architecture"];
    if architecture == "riscv" {
        item["target"]
            .as_str()
            .is_some_and(|t| t.starts_with("riscv"))
    } else {
        item["target"] == "arm-none-eabi"
    }
}
pub fn resolve(root: &Path, project: &Value) -> Result<Value, String> {
    let build = &project["build"];
    let items: Vec<_> = discover(root)
        .into_iter()
        .filter(|i| {
            i["compiler"] == build["compiler"]
                && matches_target(i, project)
                && build["version"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || i["version"] == s.trim())
                && build["toolchainId"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || matches_id(i, s))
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiler_selection_follows_mcu_architecture() {
        let hpm = json!({"target":{"mcu":"HPM5E3YIGN1"}});
        let st = json!({"target":{"mcu":"STM32H745IIK6"}});
        let arm = json!({"target":"arm-none-eabi"});
        let rv = json!({"target":"riscv32-unknown-elf"});
        assert!(matches_target(&rv, &hpm));
        assert!(!matches_target(&arm, &hpm));
        assert!(matches_target(&arm, &st));
        assert!(!matches_target(&rv, &st));
    }

    #[cfg(unix)]
    #[test]
    fn renamed_project_accepts_only_the_same_compiler_through_its_old_path() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("abd-toolchain-rename-{}", uuid::Uuid::new_v4()));
        let old = root.join("adb_foc");
        let new = root.join("abd_foc");
        std::fs::create_dir_all(old.join(".tools/bin")).unwrap();
        let relative = Path::new(".tools/bin/arm-none-eabi-gcc");
        std::fs::write(old.join(relative), b"same compiler").unwrap();
        let previous = path_id("gcc", &old.join(relative));
        std::fs::rename(&old, &new).unwrap();
        symlink("abd_foc", &old).unwrap();
        let current = new.join(relative).canonicalize().unwrap();
        let item =
            json!({"id": path_id("gcc", &current), "legacyIds": renamed_ids("gcc", &current)});
        assert!(matches_id(&item, &previous));
        assert!(matches_id(&item, item["id"].as_str().unwrap()));
        assert!(!matches_id(
            &item,
            &path_id("gcc", &root.join("different-compiler"))
        ));
        std::fs::remove_file(&old).unwrap();
        assert!(renamed_ids("gcc", &current).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn package_manager_alias_keeps_companion_tools_and_deduplicates_installation() {
        use std::{
            fs,
            os::unix::fs::{PermissionsExt, symlink},
        };
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("abd-toolchains-{}", uuid::Uuid::new_v4()));
        let package = root.join("Cellar/arm-none-eabi-gcc/13.3/bin");
        let bin = root.join("bin");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir(&bin).unwrap();
        let compiler = package.join("arm-none-eabi-gcc");
        fs::write(
            &compiler,
            "#!/bin/sh\ncase \"$1\" in -dumpmachine) echo arm-none-eabi;; *) echo 13.3.1;; esac\n",
        )
        .unwrap();
        fs::set_permissions(&compiler, fs::Permissions::from_mode(0o755)).unwrap();
        let alias = bin.join("arm-none-eabi-gcc");
        symlink(&compiler, &alias).unwrap();
        fs::write(bin.join("arm-none-eabi-ar"), "").unwrap();
        fs::write(bin.join("arm-none-eabi-gcc-ar"), "").unwrap();
        assert!(!firmware_ready(&inspect(&compiler).unwrap()));
        let items = inspect_candidates(&[compiler, alias.clone()]);
        assert_eq!(items.len(), 1);
        assert!(firmware_ready(&items[0]));
        assert_eq!(items[0]["executable"], alias.to_string_lossy().as_ref());
        let mut files = HashSet::new();
        let mut visited = HashMap::new();
        scan(&root, 0, &mut visited, &mut files);
        scan(&root, 6, &mut visited, &mut files);
        assert!(files.contains(&alias));
        assert_eq!(
            inspect_candidates(&files.into_iter().collect::<Vec<_>>()).len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn firmware_requirements_exclude_old_arm_compilers_and_unsupported_targets() {
        for (driver, version, supported, ready) in [
            ("gcc", "13.2.1", true, true),
            ("gcc", "13.2.1", false, false),
            ("armcc", "5.06", true, false),
            ("armclang", "6.21", true, false),
            ("armclang", "6.22.0", true, true),
            ("armclang", "unknown", true, false),
        ] {
            let compiler = json!({"driver":driver, "version":version, "supported":supported});
            assert_eq!(firmware_ready(&compiler), ready, "{compiler}");
        }
    }
}
