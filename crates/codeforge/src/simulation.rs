//! Build the generated firmware control chain for the host, replacing only its board boundary.
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

pub fn prepare(project: &rtcore::Project) -> Result<Value, String> {
    let workspace = crate::workspace_root();
    let document = crate::build_view(&project.configuration_document());
    let library = workspace.join("codebase");
    let report = crate::generator::foc::inspect(&library, &document);
    if report["sourceReady"] != true {
        return Err(format!(
            "当前工程不能生成可仿真的固件控制链：\n{}",
            report["sourceIssues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["message"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    let root = workspace
        .join("target/simulation")
        .join(uuid::Uuid::new_v4().to_string());
    let generated = crate::generator::foc::generate(&library, &root, &document)?;
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(library.join("library.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let selected: BTreeSet<_> = manifest["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| matches!(f["feature"].as_str().unwrap_or(""), "" | "speed"))
        .filter_map(|f| f["path"].as_str())
        .collect();
    let mut sources = Vec::new();
    let mut includes = BTreeSet::new();
    for file in generated["manifest"]["generatedFiles"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(path) = file["path"].as_str().map(PathBuf::from) else {
            continue;
        };
        if let Some(parent) = path.parent() {
            includes.insert(parent.to_path_buf());
        }
        let relative = path
            .strip_prefix(root.join("firmware"))
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"));
        if file["kind"] == "c"
            && relative.as_deref().is_some_and(|p| {
                selected.contains(p) || p == "application/runtime/project_config.c"
            })
        {
            sources.push(path);
        }
    }
    let wrapper = root.join("host.c");
    std::fs::write(&wrapper, include_str!("simulation/host.c")).map_err(|e| e.to_string())?;
    sources.push(wrapper);
    let output = root.join(if cfg!(target_os = "windows") {
        "controller.dll"
    } else if cfg!(target_os = "macos") {
        "controller.dylib"
    } else {
        "controller.so"
    });
    let compiler = host_compiler()?;
    let msvc = compiler
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("cl"));
    let mut command = Command::new(&compiler);
    command.current_dir(&root);
    if msvc {
        command.args(["/nologo", "/LD", "/std:c11", "/O2"]);
        for dir in &includes {
            command.arg(format!("/I{}", dir.display()));
        }
        command
            .args(&sources)
            .arg("/link")
            .arg(format!("/OUT:{}", output.display()));
    } else {
        command.args(["-std=c11", "-O2", "-fPIC", "-fvisibility=hidden"]);
        command.arg(if cfg!(target_os = "macos") {
            "-dynamiclib"
        } else {
            "-shared"
        });
        for dir in &includes {
            // Do not shadow glibc's <features.h> with the generated quoted header.
            command
                .arg(if dir == &root.join("firmware/include") {
                    "-iquote"
                } else {
                    "-I"
                })
                .arg(dir);
        }
        command.args(&sources).arg("-lm").arg("-o").arg(&output);
    }
    let result = command
        .output()
        .map_err(|e| format!("无法启动本机 C 编译器：{e}"))?;
    if !result.status.success() {
        return Err(format!(
            "仿真固件主机构建失败：\n{}\n{}",
            String::from_utf8_lossy(&result.stderr),
            String::from_utf8_lossy(&result.stdout)
        ));
    }
    let digest = crate::compiler::sha256(&std::fs::read(&output).map_err(|e| e.to_string())?);
    let binding = json!({"library":output,"sha256":digest,"fingerprint":project.digest(),
        "parameters":report["parameters"],"project":document,"source_identity":report["codeLibrary"]});
    std::fs::write(
        root.join("simulation-binding.json"),
        serde_json::to_vec_pretty(&binding).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(binding)
}
fn host_compiler() -> Result<PathBuf, String> {
    if let Some(cc) = std::env::var_os("CC").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(cc));
    }
    for name in ["cc", "clang", "gcc", "cl"] {
        if Command::new(name)
            .arg(if name == "cl" { "/?" } else { "--version" })
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Ok(Path::new(name).to_path_buf());
        }
    }
    Err("仿真固件需要本机 C 编译器（Clang、GCC 或 MSVC）。可用 CC 指定编译器路径。".into())
}
