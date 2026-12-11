pub mod solver;

use crate::compiler::text as command_path;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

pub fn prepare(project: &crate::Project) -> Result<Value, String> {
    let workspace = crate::workspace_root();
    let document = crate::build_view(&project.configuration_document());
    let library = crate::paths::resolve_codebase(&workspace);
    let report = crate::generator::foc::inspect(&library, &document);
    if report["sourceReady"] != true {
        return Err(format!(
            "当前工程不能生成可仿真的固件控制链:\n{}",
            report["sourceIssues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["message"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    let sim_base = if workspace.join("Cargo.toml").is_file() {
        workspace.join("target/simulation")
    } else {
        crate::paths::data_directory().join("build/simulation")
    };
    let root = sim_base.join(uuid::Uuid::new_v4().to_string());
    let generated = crate::generator::foc::generate(&library, &root, &document)?;
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(library.join("library.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let selected: BTreeSet<_> = manifest["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            matches!(f["feature"].as_str().unwrap_or(""), "" | "speed" | "sound")
                || matches!(
                    f["path"].as_str().unwrap_or("").strip_prefix("firmware/").unwrap_or(""),
                    "hardware/board/platform/core_exchange.c"
                        | "hardware/board/peripherals/current_client.c"
                        | "algorithms/current_loop/current_service.c"
                        | "application/scheduler/control_exchange.c"
                )
        })
        .filter_map(|f| f["path"].as_str()?.strip_prefix("firmware/"))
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
                selected.contains(p)
                    || matches!(
                        p,
                        "application/scheduler/project_config.c"
                            | "algorithms/current_loop/project_current_config.c"
                    )
            })
        {
            sources.push(path);
        }
    }
    let wrapper = root.join("host.c");
    std::fs::write(&wrapper, include_str!("host.c")).map_err(|e| e.to_string())?;
    sources.push(wrapper);
    let output = root.join(if cfg!(target_os = "windows") {
        "controller.dll"
    } else if cfg!(target_os = "macos") {
        "controller.dylib"
    } else {
        "controller.so"
    });
    let compiler = host_compiler()?;
    let msvc = uses_msvc_arguments(&compiler);
    let link_math = !msvc && !targets_msvc(&compiler)?;
    let mut command = host_command(&compiler);
    command.current_dir(&root);
    if msvc {
        command.args(["/nologo", "/LD", "/std:c11", "/O2"]);
        for dir in &includes {
            command.arg(format!("/I{}", command_path(dir)));
        }
        command
            .args(sources.iter().map(|path| command_path(path)))
            .arg("/link")
            .arg(format!("/OUT:{}", command_path(&output)));
    } else {
        command.args(["-std=c11", "-O2"]);
        if !cfg!(target_os = "windows") {
            command.args(["-fPIC", "-fvisibility=hidden"]);
        }
        command.arg(if cfg!(target_os = "macos") {
            "-dynamiclib"
        } else {
            "-shared"
        });
        for dir in &includes {
            command
                .arg(if dir == &root.join("firmware/hardware/board/config") {
                    "-iquote"
                } else {
                    "-I"
                })
                .arg(command_path(dir));
        }
        command.args(sources.iter().map(|path| command_path(path)));
        if link_math {
            command.arg("-lm");
        }
        command.arg("-o").arg(command_path(&output));
    }
    let result = command
        .output()
        .map_err(|e| format!("无法启动本机 C 编译器: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "仿真固件主机构建失败:\n{}\n{}",
            crate::process::decode_output(&result.stderr),
            crate::process::decode_output(&result.stdout)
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

fn uses_msvc_arguments(compiler: &Path) -> bool {
    compiler.file_stem().is_some_and(|name| {
        let name = name.to_string_lossy().to_ascii_lowercase();
        name == "cl" || name == "clang-cl" || name.starts_with("clang-cl-")
    })
}

fn host_command(compiler: &Path) -> Command {
    let mut command = Command::new(compiler);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.stdin(std::process::Stdio::null());
    command
}

fn targets_msvc(compiler: &Path) -> Result<bool, String> {
    let result = host_command(compiler)
        .arg("-dumpmachine")
        .output()
        .map_err(|e| format!("无法查询本机 C 编译器的目标平台: {e}"))?;
    let target = crate::process::decode_output(&result.stdout);
    if !result.status.success() || target.trim().is_empty() {
        return Err(format!(
            "无法识别本机 C 编译器 {} 的目标平台:\n{}\n{}",
            compiler.display(),
            target,
            crate::process::decode_output(&result.stderr)
        ));
    }

    Ok(target.trim().to_ascii_lowercase().contains("-msvc"))
}

fn host_compiler() -> Result<PathBuf, String> {
    if let Some(cc) = std::env::var_os("CC").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(cc));
    }
    for name in ["cc", "clang", "gcc", "cl", "clang-cl"] {
        let compiler = Path::new(name);
        if host_command(compiler)
            .arg(if uses_msvc_arguments(compiler) {
                "/?"
            } else {
                "--version"
            })
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Ok(Path::new(name).to_path_buf());
        }
    }
    Err("仿真固件需要本机 C 编译器(Clang, GCC 或 MSVC). 可用 CC 指定编译器路径".into())
}
