use crate::firmware_image::flash_image;
use crate::{
    compiler::{encode_hex, sha256},
    compiler_foc::{Runner, external},
    generator::{array, text},
    toolchains,
};
use object::{Object, ObjectSymbol};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};
fn write(path: &Path, v: &Value) -> Result<(), String> {
    crate::generator::write_json(path, v)
}
fn file(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if Path::new(relative)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("构建源文件路径越界".into());
    }
    let p = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("{relative}: {e}"))?;
    if !p.starts_with(root) {
        return Err("构建源文件路径越界".into());
    }
    Ok(p)
}
fn hash_headers(
    root: &Path,
    directory: &Path,
    prefix: &str,
    hashes: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned();
        let path = file(root, &rel)?;
        if path.is_dir() {
            hash_headers(root, &path, prefix, hashes)?;
        } else if path.extension().is_some_and(|e| e == "h")
            && path.file_name().is_none_or(|n| n != "build_identity.h")
        {
            hashes.insert(
                format!("{prefix}/{rel}"),
                sha256(&fs::read(path).map_err(|e| e.to_string())?),
            );
        }
    }
    Ok(())
}
pub(crate) fn validate_sdk_dir(
    platform: &crate::platforms::Platform,
    candidate: &Path,
) -> Result<PathBuf, String> {
    let recipe = platform.build.as_ref().ok_or("平台缺少构建配置")?;
    let root = candidate
        .canonicalize()
        .map_err(|e| format!("SDK 路径无效: {e}"))?;
    for path in &recipe.sdk_sources {
        if !file(&root, path)?.is_file() {
            return Err(format!("SDK 缺少源文件: {path}"));
        }
    }
    for path in &recipe.sdk_include_dirs {
        if !file(&root, path)?.is_dir() {
            return Err(format!("SDK 缺少头文件目录: {path}"));
        }
    }
    Ok(root)
}

pub(crate) fn sdk(
    workspace: &Path,
    platform: &crate::platforms::Platform,
) -> Result<Option<PathBuf>, String> {
    if let Some(configured) = crate::paths::configured_sdk(&platform.id) {
        return validate_sdk_dir(platform, &configured).map(Some);
    }
    let recipe = platform.build.as_ref().ok_or("平台缺少构建配置")?;
    let configured = recipe
        .sdk_environment
        .as_ref()
        .and_then(std::env::var_os)
        .map(PathBuf::from);
    let sdk = configured
        .or_else(|| recipe.sdk_directory.as_ref().map(|p| workspace.join(p)))
        .map(|p| p.canonicalize().map_err(|e| format!("SDK 路径无效: {e}")))
        .transpose()?;
    if sdk.is_none()
        && let Some(environment) = &recipe.sdk_environment
    {
        return Err(format!(
            "未找到厂商 SDK ({environment}), 请在\"组件管理\"中导入平台 SDK 的 ZIP 或目录"
        ));
    }
    if let Some(root) = &sdk {
        validate_sdk_dir(platform, root)?;
    }
    Ok(sdk)
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn compile(
    workspace: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    spec: &Value,
    platform: &crate::platforms::Platform,
    full: bool,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    let recipe = platform.build.as_ref().ok_or("平台缺少构建配置")?;
    let generated: Value = serde_json::from_slice(
        &fs::read(root.join("build/reports/platform.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if generated["id"] != platform.id
        || generated["fingerprint"] != crate::generator::generic_board::fingerprint(platform)?
    {
        return Err("平台适配包已改变, 请重新生成工程".into());
    }
    let selected = toolchains::resolve(workspace, project)?;
    let arm = if selected["driver"] == "armclang" {
        recipe.armclang.as_ref()
    } else {
        None
    };
    if (selected["driver"] != "gcc" && arm.is_none())
        || selected["target"] != platform.compiler_target
    {
        return Err(format!(
            "{} 不支持当前工具链(目标架构 {})",
            platform.name, platform.compiler_target
        ));
    }
    let sdk = sdk(workspace, platform)?;
    let core = &platform.control_core;
    let report: Value = serde_json::from_slice(
        &fs::read(root.join("build/reports/runtime-config.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let compiler = PathBuf::from(text(&selected["executable"]));
    let build = root.join("build");
    fs::create_dir_all(build.join(format!("obj-{core}"))).map_err(|e| e.to_string())?;
    let host_libs = compiler
        .parent()
        .and_then(Path::parent)
        .map(|p| p.join("host-libs"));
    let environment = if arm.is_some() {
        let temp = build.join("tool-temp");
        fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
        ["TMP", "TEMP", "TMPDIR"]
            .into_iter()
            .map(|k| (k.to_owned(), external(&temp)))
            .collect()
    } else if cfg!(target_os = "macos")
        && let Some(ref host_libs) = host_libs
        && host_libs.is_dir()
    {
        vec![("DYLD_LIBRARY_PATH".into(), host_libs.display().to_string())]
    } else {
        vec![]
    };
    let runner = Runner {
        root,
        commands: Mutex::new(Vec::new()),
        environment,
        progress,
    };
    let mut includes = Vec::new();
    if let Some(sdk) = &sdk {
        for rel in &recipe.sdk_include_dirs {
            includes.push(file(sdk, rel)?);
        }
    }
    for rel in array(&spec["includeDirs"]) {
        includes.push(file(root, text(rel))?);
    }
    let mut sources = Vec::new();
    let mut hashes = BTreeMap::new();
    if let Some(sdk) = &sdk {
        for directory in includes.iter().filter(|p| p.starts_with(sdk)) {
            hash_headers(sdk, directory, "sdk", &mut hashes)?;
        }
    }
    hash_headers(root, &root.join("firmware"), "generated", &mut hashes)?;
    for (i, unit) in array(&spec["modules"]).iter().enumerate() {
        if unit["core"] != *core {
            return Err("通用固件包含未声明内核的模块".into());
        }
        let src = file(root, text(&unit["source"]))?;
        hashes.insert(
            text(&unit["source"]).to_owned(),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        sources.push((
            src,
            format!("module_{i}"),
            text(&unit["optimization"]).to_owned(),
            true,
        ));
    }
    for (i, rel) in recipe.sdk_sources.iter().enumerate() {
        let rel = arm.and_then(|a| a.source_overrides.get(rel)).unwrap_or(rel);
        let src = file(sdk.as_deref().ok_or("SDK 路径未配置")?, rel)?;
        hashes.insert(
            format!("sdk/{rel}"),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        sources.push((src, format!("sdk_{i}"), "O2".into(), false));
    }
    let layout = crate::generator::generic_board::flash(project, platform)?;
    let flash_bytes = layout[core]["maxBytes"]
        .as_u64()
        .ok_or("缺少固件 Flash 容量")?;
    let address = platform.debug.image_address;
    let code_address = platform.debug.code_address.unwrap_or(address);
    let linker = file(
        root,
        &format!(
            "{}/{}",
            if platform.root.is_some() {
                format!(
                    "firmware/s2_hardware/board/platform/packages/{}",
                    platform.id
                )
            } else {
                "firmware".into()
            },
            arm.map_or(&recipe.linker, |a| &a.linker)
        ),
    )?;
    hashes.insert(
        "linker".into(),
        sha256(&fs::read(&linker).map_err(|e| e.to_string())?),
    );
    let inputs = json!({"schema":"platform-gcc-build-v1","platform":platform,"package":generated,"project":manifest["projectFingerprint"],"library":manifest["codeLibrary"],"compiler":selected,"sources":hashes});
    let build_id = sha256(&serde_json::to_vec(&inputs).map_err(|e| e.to_string())?);
    sources.push((
        crate::layer_packages::write_identity(root, &build_id)?,
        "build_identity".into(),
        "O2".into(),
        true,
    ));
    let lto = spec["lto"].as_bool().ok_or(crate::terminal::tr(
        "Specify whether to enable LTO.",
        "请设置 LTO 开关",
    ))?;
    let mut base = arm.map_or_else(|| recipe.flags.clone(), |a| a.flags.clone());
    base.extend(
        [
            "-g3",
            "-ffunction-sections",
            "-fdata-sections",
            "-fno-common",
            "-fno-fast-math",
            "-fno-math-errno",
        ]
        .map(str::to_owned),
    );
    if lto && selected["ltoSupported"] != true {
        return Err("当前工具链不支持 LTO".into());
    }
    if lto {
        base.push(if arm.is_some() { "-flto" } else { "-flto=auto" }.into());
    }
    for path in includes {
        base.push(format!("-I{}", external(&path)));
    }
    let obj_dir = build.join(format!("obj-{core}"));
    let file_cache = crate::incremental::FileHashCache::new(runner.root);
    let compiler_key = format!("{}:{}", external(&compiler), text(&selected["version"]));
    let total_units = sources.len();
    progress(&super::progress::sources(core, 0, total_units));
    let build_unit = |(source, name, opt, strict): &(PathBuf, String, String, bool)| -> Result<(PathBuf, bool), String> {
        if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&opt.as_str()) {
            return Err(crate::terminal::tr_format!("Unsupported optimization level {opt}","不支持优化级别 {opt}"));
        }
        let obj = obj_dir.join(format!("{name}.o"));
        let mut args = base.clone();
        args.push(format!(
            "-{}",
            if arm.is_some() && opt == "Og" {
                "O1"
            } else {
                opt
            }
        ));
        if source.extension().is_some_and(|e| e == "c") {
            args.push("-std=gnu11".into());
            if *strict {
                args.extend(["-Wall", "-Wextra", "-Werror"].map(str::to_owned));
            }
        }
        args.extend(["-c".into(), external(source), "-o".into(), external(&obj)]);
        let uses_depfile = source
            .extension()
            .is_some_and(|e| e == "c" || e == "S");
        let (dep_path, sig_path) = crate::incremental::dep_and_sig_paths(&obj_dir, name);
        if !full && crate::incremental::is_up_to_date(
            &file_cache,
            &obj,
            uses_depfile.then_some(dep_path.as_path()),
            &sig_path,
            &compiler_key,
            &args,
            source,
            &[],
        ) {
            runner.record(&compiler, &args);
            return Ok((obj, true));
        }
        crate::incremental::invalidate(&sig_path)?;
        let mut run_args = args.clone();
        if uses_depfile {
            run_args.extend(["-MD".into(), "-MF".into(), external(&dep_path)]);
        }
        runner.run(&compiler, run_args)?;
        crate::incremental::save_signature(
            &file_cache,
            uses_depfile.then_some(dep_path.as_path()),
            &sig_path,
            &compiler_key,
            &args,
            source,
            &[],
        );
        Ok((obj, false))
    };
    let mut objects = Vec::new();
    let mut reused = 0usize;
    let results = super::workers::compile(&sources, build_unit, |built| {
        progress(&super::progress::sources(core, built, total_units))
    })?;
    for result in results {
        let (obj, was_cached) = result;
        if was_cached {
            reused += 1;
        }
        objects.push(obj);
    }
    if reused > 0 {
        let rebuilt = total_units.saturating_sub(reused);
        progress(&super::progress::incremental(
            core,
            total_units,
            rebuilt,
            reused,
        ));
    }
    progress(&super::progress::linking(core));
    let elf = build.join(format!("{core}.elf"));
    let bin = build.join(format!("{core}.bin"));
    let map = build.join(format!("{core}.map"));
    let link_sig = obj_dir.join(format!("{core}.link.sig"));
    let (link_tool, link_args) = if arm.is_some() {
        let armlink = toolchains::sibling(&compiler, "armlink").ok_or(crate::terminal::tr(
            "The AC6 installation is missing armlink.",
            "AC6 缺少 armlink",
        ))?;
        let mut args = vec![
            format!(
                "--entry={}",
                arm.and_then(|a| a.entry_symbol.as_deref())
                    .unwrap_or(&recipe.reset_symbol)
            ),
            format!("--scatter={}", external(&linker)),
            "--map".into(),
            "--symbols".into(),
            "--info=sizes".into(),
            format!("--list={}", external(&map)),
            format!("--output={}", external(&elf)),
        ];
        if lto {
            args.extend([
                "--lto".into(),
                format!(
                    "--lto_level={}",
                    crate::compiler_foc::arm_lto_level(text(&spec["optimization"]))?
                ),
            ]);
        }
        args.extend(objects.iter().map(|o| external(o)));
        (armlink, args)
    } else {
        let mut args = base.clone();
        args.extend(recipe.link_flags.clone());
        args.extend([
            format!("-T{}", external(&linker)),
            format!("-Wl,-Map={},--gc-sections", external(&map)),
        ]);
        args.extend(objects.iter().map(|o| external(o)));
        args.extend(
            [
                "-Wl,--start-group",
                "-lm",
                "-lc",
                "-lgcc",
                "-Wl,--end-group",
                "-o",
            ]
            .map(str::to_owned),
        );
        args.push(external(&elf));
        (compiler.clone(), args)
    };
    let mut linked_fresh = false;
    if !full
        && crate::incremental::is_link_up_to_date(
            &file_cache,
            &elf,
            &bin,
            &link_sig,
            &compiler_key,
            &link_args,
            &linker,
            &objects,
        )
    {
        runner.record(&link_tool, &link_args);
    } else {
        crate::incremental::invalidate(&link_sig)?;
        runner.run(&link_tool, link_args.clone())?;
        linked_fresh = true;
    }
    let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
    let obj = object::File::parse(elf_bytes.as_slice()).map_err(|e| e.to_string())?;
    let mcu_def = crate::configuration::mcu_definition(text(&project["target"]["mcu"]));
    let architecture = text(&mcu_def["architecture"]);
    let supported = matches!(
        (architecture, obj.architecture()),
        ("arm", object::Architecture::Arm) | ("riscv", object::Architecture::Riscv32)
    );
    if !supported
        || ![code_address, address]
            .into_iter()
            .any(|base| (u64::from(base)..u64::from(base) + flash_bytes).contains(&obj.entry()))
    {
        return Err("ELF 架构或启动入口与平台声明不符".into());
    }
    let mut symbols = json!({});
    crate::firmware_image::verify_uninitialized(
        &obj,
        &["identity", "host_mailbox", "sdo_mailbox"],
    )?;
    for symbol in obj.symbols() {
        if let Ok(name) = symbol.name()
            && symbol.address() != 0
            && !symbol.is_undefined()
        {
            symbols[format!("{core}.{name}")] =
                json!({"address":symbol.address(),"size":symbol.size()});
        }
    }
    for (name, addr, size) in [
        ("identity", u64::from(platform.debug.identity_address), 64),
        ("host_mailbox", u64::from(platform.debug.mailbox), 256),
        ("sdo_mailbox", u64::from(platform.debug.sdo_mailbox), 512),
    ] {
        if symbols[format!("{core}.{name}")]["address"] != addr
            || symbols[format!("{core}.{name}")]["size"] != size
        {
            return Err(format!("{name} 邮箱地址或 ABI 长度与平台声明不符"));
        }
    }
    let reset = symbols[format!("{core}.{}", recipe.reset_symbol)]["address"]
        .as_u64()
        .ok_or("ELF 缺少声明的启动符号")?;
    let entry_symbol = arm
        .and_then(|a| a.entry_symbol.as_deref())
        .unwrap_or(&recipe.reset_symbol);
    let entry = symbols[format!("{core}.{entry_symbol}")]["address"]
        .as_u64()
        .ok_or("ELF 缺少入口符号")?;
    if entry & !1 != obj.entry() & !1 {
        return Err("ELF 入口与声明的启动符号不一致".into());
    }
    let binary = flash_image(&elf_bytes, address, flash_bytes)?;
    if architecture == "arm"
        && (binary.len() < 8
            || u32::from_le_bytes(binary[4..8].try_into().unwrap()) as u64 != reset | 1
            || !(u64::from(code_address)..u64::from(code_address) + flash_bytes)
                .contains(&(reset & !1)))
    {
        return Err("ARM 复位向量与声明的启动符号或代码地址不符".into());
    }
    fs::write(&bin, &binary).map_err(|e| e.to_string())?;
    if linked_fresh {
        crate::incremental::save_link_signature(
            &file_cache,
            &link_sig,
            &compiler_key,
            &link_args,
            &linker,
            &objects,
        );
    }
    let hex = encode_hex(&[(address, binary.clone())])?;
    let hex_path = build.join(rt_shared::project::SLAVE_HEX_FILE);
    fs::write(&hex_path, &hex).map_err(|e| e.to_string())?;
    let slave_bin = build.join(rt_shared::project::SLAVE_BIN_FILE);
    fs::write(&slave_bin, &binary).map_err(|e| e.to_string())?;
    let mut artifacts = Vec::new();
    for (kind, path) in [
        ("bin", &bin),
        ("slave-image", &slave_bin),
        ("elf", &elf),
        ("hex", &hex_path),
        ("map", &map),
    ] {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        artifacts.push(json!({"kind":kind,"core":core,"path":path,"size":data.len(),"sha256":sha256(&data),"loadAddress":address}));
    }
    let images = json!([{"core":core,"address":address,"bytes":binary.len(),"bin":bin,"elf":elf,"entry":obj.entry(),"resetVector":reset | 1,"flashRanges":[{"address":address,"bytes":binary.len()}]}]);
    write(
        &build.join("reports/target-result.json"),
        &json!({"images":images,"symbols":symbols,"buildId":build_id}),
    )?;
    let config = &report["config"];
    let velocity = report["velocityEnabled"] == true;
    let updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"images":images,"flashaddresses":{(core):address},"flashLayout":layout,"toolchain":selected["label"],"toolchainId":selected["id"],"memoryPolicy":spec["memoryPolicy"],"effectiveCoreConfigs":spec["coreConfigs"],"identity":{"buildId":build_id,"mailboxAddress":platform.debug.identity_address,"imageAddress":address,"resetHandler":reset},"operationJlink":{"version":1,"address":platform.debug.mailbox,"size":256,"interface":platform.debug.interface.name()},"operationParameters":{"revision":1,"groups":if velocity {63}else{51}},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":config["supported_modes"],"modeMaskSchema":"cst-csv-pd-pp-pv-pt-hm-csp-asc","requiredSensorMask":if config["angle_source"] == 1 { if config["position_output_axis"] == true || config["position"]["full_closed_loop"] == true || (velocity && config["velocity_output_axis"] == true) {3} else {1} } else {0},"velocityFeedbackEnabled":velocity,"outputZeroEnabled":config["output_zero_enabled"],"torqueZeroEnabled":config["torque"]["zero_enabled"],"encoderNonlinearityEnabled":false,"dynamicPidEnabled":false,"electricalOffsetRecovery":platform.supports("calibrationBackup")},"operationTransports":{"jlink":true,"ethercat":false,"exclusiveControl":true,"revision":1},"firmwarePolicy":report["policy"],"target":{"adapter":platform.id,"protocol":"min-foc-jlink-v1"},"trace":{},"unsupported":[],"hardwareVerified":false,"compiledAt":chrono::Utc::now().to_rfc3339()});
    for (k, v) in updates.as_object().unwrap() {
        manifest[k] = v.clone();
    }
    runner.flush_commands()?;
    write(&build.join("reports/manifest.json"), manifest)?;
    write(
        &build.join("reports/target-dependencies.json"),
        &json!({"sdk":sdk,"identityInputs":inputs,"adapter":platform.id}),
    )?;
    progress(&super::progress::linked(core, total_units, binary.len()));
    Ok(
        json!({"id":manifest["id"],"root":root,"status":"built","artifacts":artifacts,"manifest":manifest}),
    )
}
