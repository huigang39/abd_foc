mod cache {
    use serde_json::{Value, json};
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    pub(super) fn path(root: &Path) -> PathBuf {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        crate::paths::data_directory()
            .join("toolchains")
            .join(format!("{}.json", super::path_id("workspace", &root)))
    }

    fn bundle(root: &Path) -> String {
        crate::compiler::sha256(
            &fs::read(root.join("runtime/build-environment.json")).unwrap_or_default(),
        )
    }

    pub(super) fn load(path: &Path, root: &Path) -> Option<Vec<Value>> {
        if fs::metadata(path).ok()?.len() > 2 * 1024 * 1024 {
            return None;
        }
        let saved: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        if saved["format"] != "abd-toolchains/2" || saved["bundle"] != bundle(root) {
            return None;
        }
        let mut items = saved["items"].as_array()?.clone();
        for item in &mut items {
            if item["id"].as_str()?.is_empty()
                || item["version"].as_str()?.is_empty()
                || item["driver"].as_str()?.is_empty()
            {
                return None;
            }
            let executable = item["executable"].as_str()?.to_owned();
            if !Path::new(&executable).is_file() {
                item["supported"] = false.into();
                item["reason"] = format!(
                    "已缓存的编译器文件不存在: {executable}. 请点击\"重新扫描\"后选择可用安装"
                )
                .into();
            }
        }
        Some(items)
    }

    pub(super) fn save(path: &Path, root: &Path, items: &[Value]) -> Result<(), String> {
        let parent = path.parent().ok_or("编译器缓存目录无效")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let temp = parent.join(format!(".toolchains-{}.tmp", uuid::Uuid::new_v4()));
        let bytes = serde_json::to_vec(
            &json!({"format":"abd-toolchains/2", "bundle":bundle(root), "items":items}),
        )
        .map_err(|error| error.to_string())?;
        let result = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.map_err(|error| format!("无法保存本机编译器列表: {}. {error}", path.display()))
    }
}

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
        || crate::platforms::registry()
            .platforms
            .iter()
            .any(|p| name == format!("{}-gcc", p.compiler_target))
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
        .map(|p| PathBuf::from(crate::compiler::text(&p)))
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

pub fn optimization_levels_for(driver: &str, version: &str) -> Vec<&'static str> {
    let major = version
        .trim()
        .split('.')
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .filter(|v| *v > 0);
    if driver == "armcc" {
        vec!["O0", "O1", "O2", "O3", "Os"]
    } else if driver == "gcc" && major.is_some_and(|v| v < 12) {
        vec!["O0", "Og", "O1", "O2", "O3", "Os"]
    } else {
        vec!["O0", "Og", "O1", "O2", "O3", "Os", "Oz"]
    }
}

pub fn optimization_levels(item: &Value) -> Vec<&'static str> {
    let driver = item["driver"]
        .as_str()
        .or_else(|| item["compiler"].as_str())
        .unwrap_or("");
    let version = item["version"].as_str().unwrap_or("");
    optimization_levels_for(driver, version)
}

pub fn fallback_optimization_level(current: &str, supported: &[&str]) -> &'static str {
    if current == "Oz" && supported.contains(&"Os") {
        "Os"
    } else if current == "Og" && supported.contains(&"O1") {
        "O1"
    } else {
        "O2"
    }
}

pub fn matches_id(item: &Value, selected: &str) -> bool {
    !selected.is_empty() && item["id"] == selected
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

pub fn firmware_unavailable_reason(item: &Value) -> &str {
    if item["supported"] != true {
        item["reason"].as_str().unwrap_or("编译器或配套工具不完整")
    } else if !firmware_ready(item) {
        "此固件需要 GNU Arm GCC 或 Arm Compiler 6.22 及以上的 6.x 版本"
    } else {
        ""
    }
}

pub fn cached(root: &Path) -> Option<Vec<Value>> {
    cache::load(&cache::path(root), root)
}

pub fn discover(root: &Path) -> Result<Vec<Value>, String> {
    match cached(root) {
        Some(items) => Ok(items),
        None => refresh(root),
    }
}

pub fn refresh(root: &Path) -> Result<Vec<Value>, String> {
    let items = scan_installed(root);
    cache::save(&cache::path(root), root, &items)?;
    Ok(items)
}

fn scan_installed(root: &Path) -> Vec<Value> {
    let mut visited = HashMap::new();
    let mut files = HashSet::new();
    scan(
        &root.join("runtime/toolchains"),
        4,
        &mut visited,
        &mut files,
    );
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
    inspect_candidates(root, &files)
}

fn inspect_candidates(root: &Path, files: &[PathBuf]) -> Vec<Value> {
    let mut items: Vec<_> = files
        .iter()
        .filter_map(|file| inspect_at(root, file).ok())
        .collect();

    items.sort_by_key(|item| {
        (
            !firmware_ready(item),
            item["bundled"] != true,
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
fn inspect_at(root: &Path, file: &Path) -> Result<Value, String> {
    let mut item = inspect(file)?;
    if root
        .join("runtime/toolchains")
        .canonicalize()
        .ok()
        .is_some_and(|base| file.canonicalize().is_ok_and(|path| path.starts_with(base)))
    {
        item["id"] = json!(format!(
            "bundled-{}-{}-{}",
            item["driver"].as_str().unwrap(),
            item["target"].as_str().unwrap(),
            item["version"].as_str().unwrap()
        ));
        item["bundled"] = true.into();
    }
    Ok(item)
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
    let mut license_missing = false;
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
        let description = match version_command(
            file,
            &[if driver == "armcc" {
                "--vsn"
            } else {
                "--version"
            }],
        ) {
            Ok(description) => description,
            Err(description) if description.contains("Failed to check out a license") => {
                license_missing = true;
                description
            }
            Err(error) => return Err(error),
        };
        static ARM_VERSION_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(
                r"(?i)(?:version|Compiler(?: for Embedded)?[,]?)\s*(\d+(?:\.\d+){1,3})(?:[^\r\n]*?build\s*(\d+))?",
            )
            .expect("valid arm compiler version regex")
        });
        let cap = ARM_VERSION_RE
            .captures(&description)
            .ok_or("无法识别 Arm Compiler 版本")?;
        let mut version = cap[1].to_string();
        if let Some(build) = cap.get(2) {
            version.push('.');
            version.push_str(build.as_str());
        }
        (version, "arm-none-eabi".into())
    };
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("编译器版本无效".into());
    }
    let registered_target = crate::platforms::registry()
        .platforms
        .iter()
        .any(|p| p.compiler_target == target);
    if !registered_target
        && target != "arm-none-eabi"
        && !(target.starts_with("riscv") && target.ends_with("-elf"))
    {
        return Err("编译器目标无效".into());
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
    let nano_specs_missing = driver == "gcc"
        && version_command(file, &["-print-file-name=nano.specs"])
            .map(|out| out.is_empty() || out == "nano.specs" || !Path::new(&out).is_file())
            .unwrap_or(true);
    let supported = (registered_target
        || target == "arm-none-eabi"
        || (target.starts_with("riscv") && driver == "gcc"))
        && archiver.is_some()
        && !license_missing
        && !nano_specs_missing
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
    Ok(
        json!({"id":id,"compiler":family,"driver":driver,"version":version,"target":target,"supported":supported,"ltoSupported":lto,
        "optimizationLevels": optimization_levels_for(driver, &version),
        "label":format!("{} {version}",if driver=="gcc"{if target=="arm-none-eabi"{"GNU Arm GCC"}else if target.starts_with("riscv"){"RISC-V GCC"}else{target.as_str()}}else{"Arm Compiler"}),"location":file.parent().and_then(Path::parent).and_then(Path::file_name).map(|s|s.to_string_lossy()),
        "executable":path,"archiver":archiver,"ltoArchiver":lto_archiver,
        "prefix":if driver=="gcc" {Some(path.trim_end_matches("gcc.exe").trim_end_matches("gcc"))} else {None},
        "reason":if license_missing{"Arm Compiler 尚未授权, 激活授权后重新扫描, 或选择 GNU Arm GCC"}else if nano_specs_missing{"缺少 newlib-nano (nano.specs), 请安装完整版工具链或使用内置编译器"}else if supported{""}else{"编译器目标或归档工具未满足构建要求"}}),
    )
}
pub fn public(item: &Value) -> Value {
    let mut v = item.clone();
    for key in ["executable", "prefix", "archiver", "ltoArchiver"] {
        v.as_object_mut().unwrap().remove(key);
    }
    v
}

fn target_architecture(project: &Value) -> Value {
    let mcu = project["target"]["mcu"].as_str().unwrap_or_default();
    crate::configuration::mcu_definition(mcu)["architecture"].clone()
}

pub(crate) fn project_report(project: &Value, mut tools: Vec<Value>) -> Value {
    let mut target = project["target"].clone();
    target["architecture"] = target_architecture(project);
    for tool in &mut tools {
        tool["matchesTarget"] = json!(matches_target(tool, project));
        tool["firmwareReady"] = json!(firmware_ready(tool));
    }
    json!({"target": target, "toolchains": tools})
}

pub fn matches_target(item: &Value, project: &Value) -> bool {
    if let Some(platform) = crate::platforms::for_project(project) {
        return item["target"] == platform.compiler_target
            && (platform.backend != crate::platforms::Backend::Generic
                || item["driver"] == "gcc"
                || item["driver"] == "armclang"
                    && platform
                        .build
                        .as_ref()
                        .is_some_and(|b| b.armclang.is_some()));
    }
    if target_architecture(project) == "riscv" {
        item["target"]
            .as_str()
            .is_some_and(|t| t.starts_with("riscv"))
    } else {
        item["target"] == "arm-none-eabi"
    }
}

pub fn selection_label(project: &Value) -> String {
    let family = match project["build"]["compiler"].as_str() {
        Some("armclang" | "armcc") => "Arm Compiler",
        Some("gcc") if target_architecture(project) == "riscv" => "RISC-V GCC",
        Some("gcc") => "GNU Arm GCC",
        _ => "编译器",
    };
    format!(
        "{family} {}",
        project["build"]["version"].as_str().unwrap_or("")
    )
    .trim()
    .to_owned()
}

pub fn resolve(root: &Path, project: &Value) -> Result<Value, String> {
    let build = &project["build"];
    let items: Vec<_> = discover(root)?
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
        return Err(format!(
            "工程选择的 {} 安装未匹配到本机缓存中的唯一安装, 请重新选择编译器; 安装或移动工具后请点击\"重新扫描\"",
            selection_label(project)
        ));
    }
    if items[0]["supported"] != true {
        return Err(items[0]["reason"].as_str().unwrap_or("编译器不支持").into());
    }

    let executable = items[0]["executable"].as_str().ok_or("编译器路径缺失")?;
    let current = inspect_at(root, Path::new(executable))
        .map_err(|error| format!("所选编译器无法使用: {executable}. {error}"))?;
    if current["id"] != items[0]["id"] || current["version"] != items[0]["version"] {
        return Err(format!(
            "所选编译器安装或版本已变化: {executable}. 请点击\"重新扫描\"后重新选择"
        ));
    }
    if current["supported"] != true {
        return Err(firmware_unavailable_reason(&current).into());
    }
    Ok(current)
}

#[test]
fn toolchain_report_uses_the_mcu_architecture_without_an_installed_compiler() {
    for (mcu, arch) in [("HPM5E3Y", "riscv"), ("STM32H745II", "arm")] {
        let project = json!({"target": {"mcu": mcu}});
        let report = project_report(&project, Vec::new());
        assert_eq!(report["target"]["architecture"], arch);
        assert_eq!(report["target"]["mcu"], mcu);
        assert!(report["toolchains"].as_array().unwrap().is_empty());
    }
}

#[test]
fn optimization_levels_follow_compiler_driver_and_gcc_version() {
    assert_eq!(
        optimization_levels_for("armclang", "6.22"),
        vec!["O0", "Og", "O1", "O2", "O3", "Os", "Oz"]
    );
    assert_eq!(
        optimization_levels_for("gcc", "13.3.1"),
        vec!["O0", "Og", "O1", "O2", "O3", "Os", "Oz"]
    );
    assert_eq!(
        optimization_levels_for("gcc", "10.3.1"),
        vec!["O0", "Og", "O1", "O2", "O3", "Os"]
    );
    assert_eq!(
        optimization_levels_for("armcc", "5.06"),
        vec!["O0", "O1", "O2", "O3", "Os"]
    );
    assert_eq!(
        fallback_optimization_level("Oz", &["O0", "Og", "O1", "O2", "O3", "Os"]),
        "Os"
    );
    assert_eq!(
        fallback_optimization_level("Og", &["O0", "O1", "O2", "O3", "Os"]),
        "O1"
    );
}
