use crate::{
    compiler::sha256, generator::Generator, model::configuration_fingerprint, process, toolchains,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    time::Duration,
};

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
fn external(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(tail) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{tail}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(&value).to_owned()
    }
}
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn flags(
    driver: &str,
    core: &str,
    abi: &str,
    optimization: &str,
    lto: bool,
) -> Result<Vec<String>, String> {
    if !matches!(core, "cm7" | "cm4") {
        return Err("当前模块库编译器仅支持 Cortex-M7 / Cortex-M4。".into());
    }
    if !matches!(abi, "soft" | "softfp" | "hard") {
        return Err("每个内核必须明确配置浮点 ABI。".into());
    }
    if !matches!(optimization, "O0" | "O1" | "O2" | "O3" | "Os" | "Og" | "Oz") {
        return Err("模块优化等级无效。".into());
    }
    if driver == "armcc" {
        if lto || matches!(optimization, "Og" | "Oz") {
            return Err("Arm Compiler 5 不支持当前 LTO 或优化等级；请修改配置。".into());
        }
        let cpu = if core == "cm7" {
            "Cortex-M7"
        } else {
            "Cortex-M4"
        };
        let fpu = if abi == "soft" {
            "softvfp"
        } else if core == "cm7" {
            "fpv5_d16"
        } else {
            "fpv4-sp"
        };
        let mut flags = vec![
            "--c99".into(),
            "--thumb".into(),
            format!("--cpu={cpu}"),
            format!("--fpu={fpu}"),
            format!(
                "--apcs=/{}",
                if abi == "hard" { "hardfp" } else { "softfp" }
            ),
            "--enum_is_int".into(),
            "--split_sections".into(),
            "--fpmode=ieee_full".into(),
            "--diag_error=warning".into(),
        ];
        if optimization == "Os" {
            flags.extend(["-O2".into(), "-Ospace".into()]);
        } else {
            flags.push(format!("-{optimization}"));
        }
        return Ok(flags);
    }
    if !matches!(driver, "gcc" | "armclang") {
        return Err("模块编译器类型无效，不能静默切换编译器。".into());
    }
    let cpu = if core == "cm7" {
        "cortex-m7"
    } else {
        "cortex-m4"
    };
    let fpu = if core == "cm7" {
        "fpv5-d16"
    } else {
        "fpv4-sp-d16"
    };
    let mut flags: Vec<String> = [
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-fno-fast-math",
        "-ffunction-sections",
        "-fdata-sections",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    flags.extend([
        format!("-mcpu={cpu}"),
        "-mthumb".into(),
        format!("-mfpu={fpu}"),
        format!("-mfloat-abi={abi}"),
        format!("-{optimization}"),
    ]);
    if driver == "armclang" {
        flags.insert(0, "--target=arm-arm-none-eabi".into());
    }
    if lto {
        flags.push("-flto".into());
    }
    Ok(flags)
}

fn contained_source(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if relative.is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || path.extension().is_none_or(|e| e != "c")
    {
        return Err("模块源文件必须是生成目录内的相对 C 文件路径。".into());
    }
    let source = root.join(path).canonicalize().map_err(|e| e.to_string())?;
    if !source.starts_with(root) || !source.is_file() {
        return Err("模块源文件越出生成目录。".into());
    }
    Ok(source)
}

pub fn compile_selected(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    let identity = Generator::with_assets(workspace, assets).library_identity_for(project)?;
    if manifest["codeLibrary"]["sha256"] != identity["sha256"] {
        return Err("C 代码库已改变，请重新生成源码后编译。".into());
    }
    if manifest["projectFingerprint"] != configuration_fingerprint(project) {
        return Err("已保存配置与生成源码不一致，请重新生成。".into());
    }
    if project["build"]["encryptFirmware"] == true {
        return Err("签名加密发布与设备 Bootloader 尚未接入。".into());
    }
    let selected = toolchains::resolve(workspace, project)?;
    compile(root, manifest, project, &selected, progress)
}

pub(crate) fn compile(
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    selected: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let spec: Value = serde_json::from_slice(
        &fs::read(root.join("build-manifest.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if spec["projectFingerprint"] != configuration_fingerprint(project)
        || spec["codeLibrary"] != manifest["codeLibrary"]
        || spec["compiler"] != project["build"]["compiler"]
        || spec["version"] != project["build"]["version"]
        || spec["lto"] != project["build"]["lto"]
        || spec["coreConfigs"] != project["instances"]["bsp-platform"]["parameters"]["coreConfigs"]
    {
        return Err("模块构建清单与已保存配置不一致。".into());
    }
    if !text(&spec["mcu"]).starts_with("STM32H745") {
        return Err("模块归档适配目前支持 STM32H745 CM7 / CM4。".into());
    }
    let lto = spec["lto"].as_bool().ok_or("必须明确设置 LTO 开关。")?;
    if lto && selected["ltoSupported"] != true {
        return Err("所选编译器或归档器不支持当前 LTO 模块库流水线。".into());
    }
    let driver = text(&selected["driver"]);
    if spec["compiler"] != selected["compiler"]
        || !text(&spec["version"]).is_empty()
            && text(&spec["version"]).trim() != text(&selected["version"])
    {
        return Err("所选编译器与构建清单不一致。".into());
    }
    let compiler = PathBuf::from(selected["executable"].as_str().ok_or("编译器路径无效。")?);
    let archiver = PathBuf::from(
        selected[if lto { "ltoArchiver" } else { "archiver" }]
            .as_str()
            .ok_or("所选工具链缺少对应归档器。")?,
    );
    let modules = spec["modules"]
        .as_array()
        .filter(|m| !m.is_empty() && m.len() <= 128)
        .ok_or("构建清单缺少有效模块列表。")?;
    let mut units = Vec::new();
    let mut includes = BTreeSet::from([root.join("include")]);
    for directory in spec["includeDirs"].as_array().into_iter().flatten() {
        let relative = directory.as_str().ok_or("模块头文件目录必须是相对路径。")?;
        if relative.is_empty()
            || Path::new(relative)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("模块头文件目录必须在生成目录内。".into());
        }
        let directory = root
            .join(relative)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !directory.starts_with(&root) || !directory.is_dir() {
            return Err("模块头文件目录越出生成目录。".into());
        }
        includes.insert(directory);
    }
    let mut objects = BTreeSet::new();
    for unit in modules {
        let source = contained_source(&root, text(&unit["source"]))?;
        let core = text(&unit["core"]);
        let options = flags(
            driver,
            core,
            text(&spec["coreConfigs"][core]["floatAbi"]),
            text(&unit["optimization"]),
            lto,
        )?;
        let stem = source
            .file_stem()
            .ok_or("模块源文件名无效。")?
            .to_string_lossy();
        let output = root.join("build").join(core).join(format!("{stem}.o"));
        if !objects.insert(output.clone()) {
            return Err("同一内核模块对象文件名重复。".into());
        }
        includes.insert(source.parent().unwrap().to_path_buf());
        units.push((core.to_owned(), source, output, options));
    }
    let temporary = root.join("build/module-temp");
    fs::create_dir_all(&temporary).map_err(|e| e.to_string())?;
    let environment = if driver == "gcc" {
        Vec::new()
    } else {
        vec![
            ("TMP".into(), external(&temporary)),
            ("TEMP".into(), external(&temporary)),
            ("TMPDIR".into(), external(&temporary)),
        ]
    };
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("compiler.log"))
        .map_err(|e| e.to_string())?;
    let mut run = |executable: &Path, args: &[String]| -> Result<(), String> {
        let result = process::run_with_env(
            executable,
            args,
            &root,
            Duration::from_secs(180),
            &environment,
        );
        let output = match &result {
            Ok(output) | Err(output) => output,
        };
        writeln!(
            log,
            "{} {}\n{}",
            external(executable),
            args.join(" "),
            output
        )
        .map_err(|e| e.to_string())?;
        if !output.is_empty() {
            progress(output);
        }
        result.map(|_| ())
    };
    let mut commands = Vec::new();
    let mut outputs = BTreeMap::<String, Vec<PathBuf>>::new();
    for (core, source, object, mut args) in units {
        fs::create_dir_all(object.parent().unwrap()).map_err(|e| e.to_string())?;
        for include in &includes {
            args.extend(["-I".into(), external(include)]);
        }
        args.extend([
            "-c".into(),
            external(&source),
            "-o".into(),
            external(&object),
        ]);
        let arguments: Vec<_> = std::iter::once(external(&compiler))
            .chain(args.iter().cloned())
            .collect();
        commands.push(
            json!({"directory":external(&root),"file":external(&source),"arguments":arguments}),
        );
        write_json(&root.join("compile_commands.json"), &json!(commands))?;
        progress(&format!(
            "{core}: 编译 {}",
            source.file_name().unwrap().to_string_lossy()
        ));
        run(&compiler, &args)?;
        outputs.entry(core).or_default().push(object);
    }
    let mut artifacts = Vec::new();
    let mut archive_commands = Vec::new();
    for (core, objects) in outputs {
        let library = root
            .join("build")
            .join(&core)
            .join(format!("libmodules_{core}.a"));

        if library.exists() {
            fs::remove_file(&library).map_err(|e| e.to_string())?;
        }
        let mut args = vec![
            if driver == "gcc" {
                "rcs".into()
            } else {
                "--create".into()
            },
            external(&library),
        ];
        args.extend(objects.iter().map(|o| external(o)));
        archive_commands.push(
            std::iter::once(external(&archiver))
                .chain(args.iter().cloned())
                .collect::<Vec<_>>(),
        );
        progress(&format!(
            "{core}: 归档 {} 个目标文件至 libmodules_{core}.a",
            objects.len()
        ));
        run(&archiver, &args)?;
        let bytes = fs::read(&library).map_err(|e| e.to_string())?;
        if bytes.len() <= 8 || !bytes.starts_with(b"!<arch>\n") {
            return Err("归档器未生成有效模块静态库。".into());
        }
        artifacts.push(json!({"core":core,"kind":"library","path":external(&library),"size":bytes.len(),"sha256":sha256(&bytes)}));
    }
    let compiler = json!({"family":selected["compiler"],"driver":selected["driver"],"version":selected["version"],"executable":external(&compiler),"archiver":external(&archiver)});
    let result = json!({"status":"compiled","artifactKind":"module-library","firmwareReady":false,"compiler":compiler,"archiveCommands":archive_commands,"artifacts":artifacts});
    write_json(&root.join("compile-result.json"), &result)?;
    for (key, value) in result.as_object().unwrap() {
        manifest[key] = value.clone();
    }
    manifest["toolchain"] = format!("{} · {}", text(&selected["label"]), driver).into();
    manifest["toolchainId"] = selected["id"].clone();
    manifest["compiledAt"] = chrono::Utc::now()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        .into();
    write_json(&root.join("manifest.json"), manifest)?;
    progress("模块静态库编译完成，产物不含可烧录启动镜像。");
    let mut response = result;
    response["id"] = manifest["id"].clone();
    response["root"] = external(&root).into();
    response["manifest"] = manifest.clone();
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_preserve_compiler_abi_optimization_and_lto() {
        for core in ["cm7", "cm4"] {
            for abi in ["soft", "softfp", "hard"] {
                for driver in ["gcc", "armclang"] {
                    let f = flags(driver, core, abi, "O3", true).unwrap();
                    assert!(f.contains(&format!("-mfloat-abi={abi}")));
                    assert!(f.contains(&"-flto".into()));
                    assert!(f.contains(&"-O3".into()));
                    assert!(!f.contains(&"-ffast-math".into()));
                    assert_eq!(
                        f.contains(&"--target=arm-arm-none-eabi".into()),
                        driver == "armclang"
                    );
                }
            }
        }
        let arm5 = flags("armcc", "cm7", "softfp", "Os", false).unwrap();
        assert!(arm5.contains(&"--apcs=/softfp".into()));
        assert!(arm5.contains(&"--fpu=fpv5_d16".into()));
        assert!(arm5.contains(&"-Ospace".into()));
        for bad in [
            ("gcc", "rv32", "hard", "O2", false),
            ("gcc", "cm7", "unselected", "O2", false),
            ("armcc", "cm7", "hard", "Og", false),
            ("armcc", "cm7", "hard", "O2", true),
            ("clang", "cm7", "hard", "O2", false),
        ] {
            assert!(flags(bad.0, bad.1, bad.2, bad.3, bad.4).is_err());
        }
    }
    #[test]
    fn source_paths_cannot_escape_job() {
        let root =
            std::env::temp_dir().join(format!("abd-module-boundary-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("one.c"), "int one;").unwrap();
        let real = root.canonicalize().unwrap();
        assert!(contained_source(&real, "one.c").is_ok());
        for bad in ["../one.c", "./one.c", "/one.c", "one.h", "a/../../one.c"] {
            assert!(contained_source(&real, bad).is_err(), "{bad}");
        }
        fs::remove_file(root.join("one.c")).unwrap();
        fs::remove_dir(root).unwrap();
    }
    fn build_installed(driver: &str, lto: bool) {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let selected = toolchains::discover(workspace)
            .into_iter()
            .find(|v| {
                v["driver"] == driver
                    && v["supported"] == true
                    && (!lto || v["ltoSupported"] == true)
            })
            .expect("installed toolchain");
        let mut project = crate::generator::neo::expected().clone();

        project["instances"]["alg-feedback"]["parameters"]["velocityEstimation"] =
            "difference".into();
        for key in ["compiler", "version", "toolchainId"] {
            project["build"][key] = selected[if key == "toolchainId" { "id" } else { key }].clone();
        }
        project["build"]["lto"] = lto.into();
        project["build"]["encryptFirmware"] = false.into();
        let root = workspace
            .join(".workbench-local")
            .join(format!("rust-module-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let generator = Generator::with_assets(workspace, workspace);
        generator.write_project(&root, &project).unwrap();
        let mut manifest = json!({"id":"test","projectFingerprint":configuration_fingerprint(&project),"codeLibrary":generator.library_identity_for(&project).unwrap()});
        let built = compile_selected(
            workspace,
            workspace,
            &root,
            &mut manifest,
            &project,
            &|message| eprintln!("{message}"),
        )
        .unwrap();
        assert_eq!(built["firmwareReady"], false);
        assert_eq!(built["artifactKind"], "module-library");
        assert_eq!(built["artifacts"].as_array().unwrap().len(), 2);
        for artifact in built["artifacts"].as_array().unwrap() {
            assert_eq!(artifact["kind"], "library");
            let bytes = fs::read(text(&artifact["path"])).unwrap();
            assert_eq!(artifact["sha256"], sha256(&bytes));
        }
        eprintln!("Module archive output: {}", root.display());
    }
    #[test]
    #[ignore = "requires installed GNU Arm toolchain"]
    fn gcc_module_archives_with_and_without_lto() {
        build_installed("gcc", false);
        build_installed("gcc", true);
    }
    #[test]
    #[ignore = "requires licensed Arm Compiler 6.22+"]
    fn armclang_module_archives_with_and_without_lto() {
        build_installed("armclang", false);
        build_installed("armclang", true);
    }
}
