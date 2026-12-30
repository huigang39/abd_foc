use crate::firmware_image::flash_image;
use crate::{
    compiler::{encode_hex, sha256},
    compiler_foc::{Runner, external},
    generator::{array, text},
    toolchains,
};
use object::{Object, ObjectSection, ObjectSymbol};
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
        return Err("HPM 源文件路径越界".into());
    }
    let p = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("{relative}: {e}"))?;
    if !p.starts_with(root) {
        return Err("HPM 源文件路径越界".into());
    }
    Ok(p)
}
fn hash_headers(
    root: &Path,
    directory: &Path,
    hashes: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_symlink() {
            return Err("HPM 源文件路径越界".into());
        }
        let path = entry.path();
        if file_type.is_dir() {
            hash_headers(root, &path, hashes)?;
        } else if file_type.is_file() && path.extension().is_some_and(|e| e == "h") {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned();
            hashes.insert(
                format!("sdk/{rel}"),
                sha256(&fs::read(&path).map_err(|e| e.to_string())?),
            );
        }
    }
    Ok(())
}
pub(crate) fn validate_sdk_dir(candidate: &Path) -> Result<PathBuf, String> {
    let check_one = |dir: &Path| -> Result<PathBuf, String> {
        let sdk = dir.canonicalize().map_err(|e| e.to_string())?;
        for relative in [
            "soc/HPM5E00/HPM5E3Y/hpm_soc.h",
            "soc/HPM5E00/HPM5E31/toolchains/gcc/start.S",
            "drivers/inc/hpm_adc16_drv.h",
        ] {
            file(&sdk, relative)?;
        }
        Ok(sdk)
    };
    if let Ok(valid) = check_one(candidate) {
        return Ok(valid);
    }
    if let Ok(entries) = fs::read_dir(candidate) {
        let mut subdirs: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        for sub in subdirs.into_iter().rev() {
            if let Ok(valid) = check_one(&sub) {
                return Ok(valid);
            }
        }
    }
    check_one(candidate)
}

pub(crate) fn sdk(workspace: &Path) -> Result<PathBuf, String> {
    if let Some(configured) = crate::paths::configured_sdk("hpm5e") {
        return validate_sdk_dir(&configured);
    }
    let candidate = std::env::var_os("HPM_SDK_BASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let bundled = workspace.join("runtime/sdks/hpm5e");
            if bundled.is_dir() {
                bundled
            } else {
                workspace.join(".tools/hpm-sdk")
            }
        });
    if !candidate.is_dir() {
        return Err(crate::terminal::tr(
            "HPM SDK not found. Select the SDK directory in the build settings.",
            "未找到 HPM SDK, 请在\"组件管理\"中导入平台 SDK 的 ZIP 或目录",
        )
        .into());
    }
    validate_sdk_dir(&candidate)
}
fn fast_source(module: &str, source: &Path, layered: bool) -> bool {
    let name = source
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    match module {
        "algo-current" | "algo-observer" => !matches!(
            name,
            "high_frequency_injection.c"
                | "hfi_observer.c"
                | "sensorless_drive.c"
                | "current_controller_config.c"
                | "torque_dob.c"
                | "torque_dob_config.c"
        ),
        "algo-modulation" | "algo-control" | "app-state" | "actuator" => true,
        "common" => name != "checksum.c",
        "app-fault" => name != "fault_selftest.c",
        "hw-drivers" => !matches!(
            name,
            "gw.c" | "drv8353.c" | "torque_sensor.c" | "ld.c" | "smh.c" | "kw.c" | "xh.c"
        ),
        "algo-filter" => !layered,
        "algo-compensator" => {
            !matches!(
                name,
                "friction_identification.c" | "friction_heating.c" | "friction_thermal.c"
            ) && (!layered
                || matches!(
                    name,
                    "vibration_damping.c"
                        | "vibration_damping_config.c"
                        | "torque_thermal_gradient.c"
                        | "torque_thermal_gradient_config.c"
                ))
        }
        "app-scheduler" => matches!(
            name,
            "algorithm_exchange.c"
                | "control_exchange.c"
                | "hardware_exchange.c"
                | "profiler.c"
                | "event_log.c"
        ),
        "hw-peripherals" => matches!(name, "yita.c" | "hardware_runtime.c" | "current_client.c"),
        "hw-platform" => matches!(name, "core_exchange.c" | "gpio.c" | "memory.c" | "uart.c"),
        _ => false,
    }
}

fn apply_fast_selectors(script: &str, fast_names: &[String]) -> String {
    if fast_names.is_empty() {
        return script.to_owned();
    }
    let text_selectors = fast_names
        .iter()
        .map(|name| format!("*{name} (.text .text.*)"))
        .collect::<Vec<_>>()
        .join("\n        ");
    let rodata_selectors = fast_names
        .iter()
        .map(|name| format!("*{name} (.rodata .rodata.* .srodata .srodata.*)"))
        .collect::<Vec<_>>()
        .join("\n        ");
    let updated = script.replace(
        "        *(.fast)",
        &format!("        {text_selectors}\n        *(.fast)"),
    );
    if updated.contains("        KEEP(*(.fast_ram.init.*))") {
        updated.replace(
            "        KEEP(*(.fast_ram.init.*))",
            &format!("        KEEP(*(.fast_ram.init.*))\n        {rodata_selectors}"),
        )
    } else {
        updated.replace(
            "        *(.fast)",
            &format!("        {rodata_selectors}\n        *(.fast)"),
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compile(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    spec: &Value,
    report: &Value,
    full: bool,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    let selected = toolchains::resolve(workspace, project)?;
    if selected["driver"] != "gcc" || !text(&selected["target"]).starts_with("riscv32") {
        return Err(crate::terminal::tr(
            "HPM5E3Y requires riscv32-unknown-elf GCC.",
            "HPM5E3Y 需要 riscv32-unknown-elf GCC",
        )
        .into());
    }
    let sdk = sdk(workspace)?;
    let compiler = PathBuf::from(text(&selected["executable"]));
    let objcopy_stem = format!(
        "{}objcopy",
        compiler
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .trim_end_matches("gcc")
    );
    let objcopy = toolchains::sibling(&compiler, &objcopy_stem);
    let build = root.join("build");
    fs::create_dir_all(build.join("obj-rv32")).map_err(|e| e.to_string())?;
    let host_libs = compiler
        .parent()
        .and_then(Path::parent)
        .map(|p| p.join("host-libs"));
    let environment = if cfg!(target_os = "macos")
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
    let soc = "soc/HPM5E00/HPM5E31";
    let mut sdk_sources: Vec<String> = [
        "system.c",
        "hpm_clock_drv.c",
        "hpm_sysctl_drv.c",
        "hpm_otp_drv.c",
        "hpm_pdgo_drv.c",
        "toolchains/gcc/start.S",
        "toolchains/gcc/initfini.c",
        "toolchains/reset.c",
        "toolchains/trap.c",
        "boot/hpm_bootheader.c",
    ]
    .iter()
    .map(|p| format!("{soc}/{p}"))
    .collect();
    let ethercat = crate::generator::foc_policy::ethercat_enabled(project);
    let ssc = if ethercat {
        Some(super::sdk::ssc_sdk(workspace)?)
    } else {
        None
    };
    for driver in ["adc16", "pwmv2", "pllctlv2", "uart", "ewdg", "pmp", "mcan"] {
        sdk_sources.push(format!("drivers/src/hpm_{driver}_drv.c"));
    }
    if ethercat {
        sdk_sources.push("drivers/src/hpm_esc_drv.c".into());
    }
    sdk_sources.push("arch/riscv/l1c/hpm_l1c_drv.c".into());
    let mut includes = Vec::new();
    for rel in [
        "drivers/inc",
        "arch",
        "arch/riscv/intc",
        "arch/riscv/l1c",
        "soc/HPM5E00/HPM5E3Y",
        "soc/HPM5E00/HPM5E31",
        "soc/HPM5E00/ip",
    ] {
        includes.push(sdk.join(rel));
    }
    for rel in array(&spec["includeDirs"]) {
        includes.push(file(root, text(rel))?);
    }
    if ethercat {
        includes.push(root.join("firmware/s4_application/communication/ethercat/vendor/ssc"));
        includes.push(root.join("firmware/s4_application/communication/ethercat/config"));
    }
    let layout = crate::generator::hpm_board::flash(project)?;
    let boot_config = crate::bootloader::resolve(project)?;
    let managed_bootloader = boot_config.is_some();
    let layered = layout.get("layers").is_some_and(Value::is_object);
    let mut sources = Vec::new();
    let mut hashes = BTreeMap::new();
    for directory in includes.iter().filter(|p| p.starts_with(&sdk)) {
        hash_headers(&sdk, directory, &mut hashes)?;
    }
    let flash_base = layout["rv32"]["address"]
        .as_u64()
        .ok_or(crate::terminal::tr(
            "Missing firmware flash start address.",
            "缺少固件 Flash 分区起始地址",
        ))?;
    let flash_bytes = layout["rv32"]["maxBytes"]
        .as_u64()
        .ok_or(crate::terminal::tr(
            "Missing firmware flash capacity.",
            "缺少固件 Flash 分区容量",
        ))?;
    let constrained_flash = layered || flash_bytes <= 512 * 1024;
    for (i, unit) in array(&spec["modules"]).iter().enumerate() {
        if unit["core"] != "rv32" {
            return Err("HPM 固件包含非 RV32 模块".into());
        }
        let src = file(root, text(&unit["source"]))?;
        hashes.insert(
            text(&unit["source"]).to_owned(),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        let module = text(&unit["moduleId"]);
        let exec_module = unit["executionModule"].as_str().unwrap_or(module);
        let layer = crate::layer_packages::module_layer(module);
        let raw_opt = text(&unit["optimization"]);
        let explicit_mod_opt = project["build"]["moduleOptimizations"]
            .get(module)
            .is_some();
        let base_fast = fast_source(exec_module, &src, layered);
        let fast = if raw_opt == "O0" {
            base_fast && matches!(exec_module, "algo-current" | "algo-modulation")
        } else if raw_opt == "Og" {
            base_fast
                && matches!(
                    exec_module,
                    "algo-current" | "algo-modulation" | "hw-peripherals" | "hw-platform"
                )
        } else {
            base_fast
        };
        let effective_opt = if !explicit_mod_opt
            && constrained_flash
            && !fast
            && matches!(raw_opt, "O0" | "Og" | "O3")
        {
            "Os"
        } else {
            raw_opt
        };
        sources.push((
            src,
            format!("module_{i}_{layer}"),
            effective_opt.to_owned(),
            true,
            layer,
            fast,
        ));
    }
    for (i, rel) in sdk_sources.iter().enumerate() {
        let src = file(&sdk, rel)?;
        hashes.insert(
            format!("sdk/{rel}"),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        sources.push((src, format!("sdk_{i}"), "Os".into(), false, "hw", false));
    }
    let linker = file(root, "firmware/s2_hardware/board/platform/hpm5e/rv32.ld")?;
    hashes.insert(
        "linker".into(),
        sha256(&fs::read(&linker).map_err(|e| e.to_string())?),
    );
    let mut inputs = json!({"schema":"hpm5e3y-build-v1","project":manifest["projectFingerprint"],"library":manifest["codeLibrary"],"compiler":selected,"sources":hashes});
    if let Some(ssc) = &ssc {
        let mut paths = fs::read_dir(ssc)
            .map_err(|e| format!("SSC read_dir {ssc:?}: {e}"))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect::<Vec<_>>();
        paths.sort();
        let mut bytes = include_bytes!("../generator/ethercat.rs").to_vec();
        bytes.extend(include_bytes!(
            "../generator/schemas/ethercat_protocol.json"
        ));
        for path in paths {
            let name = path
                .file_name()
                .ok_or("SSC 文件名称无效")?
                .to_string_lossy();
            bytes.extend(name.as_bytes());
            bytes.extend(fs::read(path).map_err(|e| e.to_string())?);
        }
        inputs["ethercatStack"] = json!(sha256(&bytes));
        inputs["ethercatDeviceName"] = crate::generator::ethercat::device_name(project)?.into();
    }
    let build_id = sha256(&serde_json::to_vec(&inputs).map_err(|e| e.to_string())?);
    if let Some(ssc) = &ssc {
        crate::generator::ethercat::generate(root, ssc, &build_id, project)?;
        for name in [
            "ecatslv", "ecatappl", "coeappl", "objdef", "sdoserv", "mailbox", "ecatcoe",
        ] {
            sources.push((
                root.join(format!(
                    "firmware/s4_application/communication/ethercat/vendor/ssc/{name}.c"
                )),
                format!("ssc_{name}"),
                "Os".into(),
                false,
                "app",
                false,
            ));
        }
        sources.push((
            root.join(
                "firmware/s4_application/communication/ethercat/config/ethercat_dictionary.c",
            ),
            "ethercat_dictionary".into(),
            "Os".into(),
            false,
            "app",
            false,
        ));
    }
    sources.push((
        crate::layer_packages::write_identity(root, &build_id)?,
        "build_identity".into(),
        "Os".into(),
        true,
        "hw",
        false,
    ));
    let lto = spec["lto"].as_bool().ok_or(crate::terminal::tr(
        "Specify whether to enable LTO.",
        "请设置 LTO 开关",
    ))?;
    let mut base = vec![
        "-march=rv32imafdc_zicsr_zifencei".to_owned(),
        "-mabi=ilp32d".into(),
        "-mcmodel=medlow".into(),
        "-g3".into(),
        "-ffunction-sections".into(),
        "-fdata-sections".into(),
        "-fno-common".into(),
        "-fno-math-errno".into(),
        "-DCONFIG_DISABLE_GLOBAL_IRQ_ON_STARTUP=1".into(),
        "-DCONFIG_NOT_ENABLE_DCACHE=1".into(),
        "-DFLASH_XIP=1".into(),
        "-D__HPM5E3Y__=1".into(),
        "-DHPM_BUILD_TYPE=flash_xip".into(),
    ];
    for path in includes {
        base.push(format!("-I{}", external(&path)));
    }
    let obj_dir = build.join("obj-rv32");
    let file_cache = crate::incremental::FileHashCache::new(runner.root);
    let compiler_key = format!("{}:{}", external(&compiler), text(&selected["version"]));
    let total_units = sources.len();
    progress(&super::progress::sources("rv32", 0, total_units));
    let build_unit = |(source, name, opt, strict, layer, fast): &(
        PathBuf,
        String,
        String,
        bool,
        &'static str,
        bool,
    )|
     -> Result<(PathBuf, bool, &'static str, bool), String> {
        if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&opt.as_str()) {
            return Err(crate::terminal::tr_format!(
                "Unsupported optimization level {opt}",
                "不支持优化级别 {opt}"
            ));
        }
        let obj = obj_dir.join(format!("{name}.o"));
        let mut args = base.clone();
        if !*fast || text(&spec["optimization"]) == "O0" {
            args.push("-DCOLD_ITCM_UNIT".into());
        }
        let unit_lto = lto
            && *strict
            && (*fast
                || !constrained_flash
                || !matches!(text(&spec["optimization"]), "O0" | "Og" | "O3"));
        if unit_lto {
            args.push("-flto=auto".into());
        }
        args.push(format!("-{opt}"));
        if source.extension().is_some_and(|e| e == "c") {
            args.push("-std=gnu11".into());
            if *strict {
                args.extend(["-Wall", "-Wextra", "-Werror"].map(str::to_owned));
            }
        }
        args.extend(["-c".into(), external(source), "-o".into(), external(&obj)]);
        let uses_depfile = source.extension().is_some_and(|e| e == "c" || e == "S");
        let (dep_path, sig_path) = crate::incremental::dep_and_sig_paths(&obj_dir, name);
        let was_cached = if !full
            && crate::incremental::is_up_to_date(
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
            true
        } else {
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
            false
        };
        Ok((obj, *fast, *layer, was_cached))
    };
    let mut objects = Vec::new();
    let mut fast_objects = Vec::new();
    let mut algo_objects = Vec::new();
    let mut app_objects = Vec::new();
    let mut reused = 0usize;
    let results = super::workers::compile(&sources, build_unit, |built| {
        progress(&super::progress::sources("rv32", built, total_units))
    })?;
    for result in results {
        let (obj, is_fast, layer, was_cached) = result;
        if was_cached {
            reused += 1;
        }
        if is_fast {
            fast_objects.push(obj.clone());
        } else if layered && layer == "algo" {
            algo_objects.push(obj.clone());
        } else if layered && layer == "app" {
            app_objects.push(obj.clone());
        }
        objects.push(obj);
    }
    if reused > 0 {
        let rebuilt = total_units.saturating_sub(reused);
        progress(&super::progress::incremental(
            "rv32",
            total_units,
            rebuilt,
            reused,
        ));
    }
    progress(&super::progress::linking("rv32"));
    if lto {
        let mut partial_link = |group_name: &str, group: &mut Vec<PathBuf>| -> Result<(), String> {
            if group.is_empty() {
                return Ok(());
            }
            let combined = build.join(format!("obj-rv32/{group_name}.o"));
            let combined_sig = build.join(format!("obj-rv32/{group_name}.link.sig"));
            let mut args = base.clone();
            args.extend([
                "-flto=auto".into(),
                "-r".into(),
                "-nostdlib".into(),
                "-flinker-output=nolto-rel".into(),
                "-Wl,--wrap=memcpy,--wrap=memset,--wrap=memmove".into(),
                format!("-{}", text(&spec["optimization"])),
            ]);
            args.extend(group.iter().map(|p| external(p)));
            args.extend(["-o".into(), external(&combined)]);
            if !full
                && crate::incremental::is_link_up_to_date(
                    &file_cache,
                    &combined,
                    &combined,
                    &combined_sig,
                    &compiler_key,
                    &args,
                    &linker,
                    group,
                )
            {
                runner.record(&compiler, &args);
            } else {
                crate::incremental::invalidate(&combined_sig)?;
                runner.run(&compiler, args.clone())?;
                if let Some(ref objcopy) = objcopy {
                    runner.run(
                        objcopy,
                        vec![
                            "-w".into(),
                            "-L".into(),
                            "*.lto_priv.*".into(),
                            external(&combined),
                        ],
                    )?;
                }
                crate::incremental::save_link_signature(
                    &file_cache,
                    &combined_sig,
                    &compiler_key,
                    &args,
                    &linker,
                    group,
                );
            }
            objects.retain(|p| !group.contains(p));
            objects.push(combined.clone());
            *group = vec![combined];
            Ok(())
        };
        partial_link("realtime", &mut fast_objects)?;
        if layered {
            partial_link("layer_algo", &mut algo_objects)?;
            partial_link("layer_app", &mut app_objects)?;
        }
    }
    let linker = if fast_objects.is_empty()
        && !layered
        && !managed_bootloader
        && flash_base == 0x80000000
    {
        linker
    } else {
        let mut optimized = fs::read_to_string(&linker).map_err(|e| e.to_string())?;
        let fast_names = fast_objects
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let algo_names = algo_objects
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let app_names = app_objects
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let mut all_excluded = Vec::new();
        for name in fast_names
            .iter()
            .chain(algo_names.iter())
            .chain(app_names.iter())
        {
            all_excluded.push(format!("*{name}"));
        }
        if !all_excluded.is_empty() {
            let excluded = format!(
                "EXCLUDE_FILE (nx*.o* *libm*.a:* *libgcc*.a:* {})",
                all_excluded.join(" ")
            );
            optimized =
                optimized.replace("EXCLUDE_FILE (nx*.o* *libm*.a:* *libgcc*.a:*)", &excluded);
        }
        if !fast_names.is_empty() {
            optimized = apply_fast_selectors(&optimized, &fast_names);
        }
        let replace_flash_line = |text: &str, replacement: &str| -> Result<String, String> {
            let mut found = false;
            let mut lines = Vec::new();
            for line in text.lines() {
                if !found && line.trim_start().starts_with("FLASH (rx)") {
                    lines.push(replacement.to_owned());
                    found = true;
                } else {
                    lines.push(line.to_owned());
                }
            }
            if !found {
                return Err("HPM 链接脚本缺少 FLASH (rx) 内存声明".into());
            }
            Ok(lines.join("\n") + "\n")
        };
        if layered {
            let hw_addr = layout["layers"]["hw"]["address"]
                .as_u64()
                .ok_or("缺少硬件层起始地址")?;
            let hw_bytes = layout["layers"]["hw"]["maxBytes"]
                .as_u64()
                .ok_or("缺少硬件层容量")?;
            let algo_addr = layout["layers"]["algo"]["address"]
                .as_u64()
                .ok_or("缺少算法层起始地址")?;
            let algo_bytes = layout["layers"]["algo"]["maxBytes"]
                .as_u64()
                .ok_or("缺少算法层容量")?;
            let app_addr = layout["layers"]["app"]["address"]
                .as_u64()
                .ok_or("缺少应用层起始地址")?;
            let app_bytes = layout["layers"]["app"]["maxBytes"]
                .as_u64()
                .ok_or("缺少应用层容量")?;
            optimized = replace_flash_line(
                &optimized,
                &format!(
                    "    FLASH (rx) : ORIGIN = 0x{hw_addr:08X}, LENGTH = 0x{hw_bytes:X}\n    FLASH_ALGO (rx) : ORIGIN = 0x{algo_addr:08X}, LENGTH = 0x{algo_bytes:X}\n    FLASH_APP (rx) : ORIGIN = 0x{app_addr:08X}, LENGTH = 0x{app_bytes:X}"
                ),
            )?;
            let algo_sel = algo_names
                .iter()
                .map(|name| {
                    format!("        *{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)")
                })
                .collect::<Vec<_>>()
                .join("\n");
            let app_sel = app_names
                .iter()
                .map(|name| {
                    format!("        *{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)")
                })
                .collect::<Vec<_>>()
                .join("\n");
            let layer_sections = format!(
                "    .text_algo ORIGIN(FLASH_ALGO) : ALIGN(8) {{\n        . = ALIGN(8);\n{algo_sel}\n        LONG(0x4F474C41)\n        . = ALIGN(8);\n    }} > FLASH_ALGO\n\n    .text_app ORIGIN(FLASH_APP) : ALIGN(8) {{\n        . = ALIGN(8);\n{app_sel}\n        LONG(0x5F505041)\n        . = ALIGN(8);\n    }} > FLASH_APP\n\n    .bss (NOLOAD) :"
            );
            optimized = optimized.replacen("    .bss (NOLOAD) :", &layer_sections, 1);
        } else if flash_base != 0x80000000 {
            optimized = replace_flash_line(
                &optimized,
                &format!(
                    "    FLASH (rx) : ORIGIN = 0x{flash_base:08X}, LENGTH = 0x{flash_bytes:X}"
                ),
            )?;
        }
        if managed_bootloader {
            let old_addrs = "__nor_cfg_option_load_addr__ = ORIGIN(FLASH) + 0x400;\n__boot_header_load_addr__ = ORIGIN(FLASH) + 0x1000;\n__app_load_addr__ = ORIGIN(FLASH) + 0x3000;";
            let new_addrs = "__boot_header_load_addr__ = ORIGIN(FLASH);\n__nor_cfg_option_load_addr__ = ORIGIN(FLASH) + 0xA0;\n__app_load_addr__ = ORIGIN(FLASH) + 0x100;";
            let normalized = optimized.replace("\r\n", "\n");
            let updated = normalized.replacen(old_addrs, new_addrs, 1);
            if updated == normalized {
                return Err("HPM 链接脚本缺少标准启动头地址声明".into());
            }
            let old_sections = "    .nor_cfg_option __nor_cfg_option_load_addr__ : {\n        KEEP(*(.nor_cfg_option))\n    } > FLASH\n\n    .boot_header __boot_header_load_addr__ : {\n        __boot_header_start__ = .;\n        KEEP(*(.boot_header))\n        KEEP(*(.fw_info_table))\n        KEEP(*(.dc_info))\n        __boot_header_end__ = .;\n    } > FLASH";
            let new_sections = "    .boot_header __boot_header_load_addr__ : {\n        __boot_header_start__ = .;\n        KEEP(*(.boot_header))\n        KEEP(*(.fw_info_table))\n        KEEP(*(.dc_info))\n        __boot_header_end__ = .;\n    } > FLASH\n\n    .nor_cfg_option __nor_cfg_option_load_addr__ : {\n        KEEP(*(.nor_cfg_option))\n    } > FLASH";
            optimized = updated.replacen(old_sections, new_sections, 1);
            if optimized == updated {
                return Err("HPM 链接脚本缺少标准启动头段声明".into());
            }
        }
        let path = build.join("rv32_realtime.ld");
        crate::generator::write(&path, optimized)?;
        path
    };
    let elf = build.join("rv32.elf");
    let bin = build.join("rv32.bin");
    let link_sig = build.join("obj-rv32/rv32.link.sig");
    let map = build.join("rv32.map");
    let mut args = base.clone();
    if lto {
        args.push("-flto=auto".into());
    }
    args.extend(["-nostartfiles".into(),"--specs=nano.specs".into(),"--specs=nosys.specs".into(),format!("-T{}",external(&linker)),format!("-Wl,-Map={},--gc-sections,--undefined=main,--defsym=_stack_size=16384,--defsym=_heap_size=4096,--defsym=_noncacheable_size=0,--defsym=_flash_size={flash_bytes}",external(&map))]);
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
    let mut linked_fresh = false;
    if !full
        && crate::incremental::is_link_up_to_date(
            &file_cache,
            &elf,
            &bin,
            &link_sig,
            &compiler_key,
            &args,
            &linker,
            &objects,
        )
    {
        runner.record(&compiler, &args);
    } else {
        crate::incremental::invalidate(&link_sig)?;
        runner.run(&compiler, args.clone())?;
        linked_fresh = true;
    }
    let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
    let obj = object::File::parse(elf_bytes.as_slice()).map_err(|e| e.to_string())?;
    let expected_entry = flash_base
        + if managed_bootloader {
            crate::generator::hpm_board::MANAGED_APP_ENTRY_OFFSET
        } else {
            crate::generator::hpm_board::APP_ENTRY_OFFSET
        };
    if obj.architecture() != object::Architecture::Riscv32 || obj.entry() != expected_entry {
        return Err("HPM ELF 架构或 ROM 启动入口不符".into());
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
            symbols[format!("rv32.{name}")] =
                json!({"address":symbol.address(),"size":symbol.size()});
        }
    }
    for (name, addr, size) in [
        ("identity", 0xF0201FC0u64, 64),
        ("host_mailbox", 0xF0200000, 256),
        ("sdo_mailbox", 0xF0200200, 512),
    ] {
        if symbols[format!("rv32.{name}")]["address"] != addr
            || symbols[format!("rv32.{name}")]["size"] != size
        {
            return Err(format!("HPM {name} 邮箱地址或 ABI 长度不符"));
        }
    }
    if let Some(addr) = symbols["rv32.sound_pcm_stream"]["address"].as_u64() {
        let size = symbols["rv32.sound_pcm_stream"]["size"]
            .as_u64()
            .unwrap_or(0);
        if !(0xF020_0000..0xF020_7F00).contains(&addr) || addr.saturating_add(size) > 0xF020_7F00 {
            return Err(format!(
                "HPM sound_pcm_stream 必须位于非缓存 AHB_SRAM (当前 0x{addr:08X})"
            ));
        }
        crate::firmware_image::verify_uninitialized(&obj, &["sound_pcm_stream"])?;
    }
    let (expected_header, expected_nor_cfg) = if managed_bootloader {
        (flash_base, flash_base + 0xA0)
    } else {
        (flash_base + 0x1000, flash_base + 0x400)
    };
    if obj
        .section_by_name(".boot_header")
        .is_none_or(|s| s.address() != expected_header)
        || obj
            .section_by_name(".nor_cfg_option")
            .is_none_or(|s| s.address() != expected_nor_cfg)
    {
        return Err("HPM ROM 启动头缺失".into());
    }
    let main_addr = symbols["rv32.main"]["address"].as_u64().unwrap_or(0);
    if main_addr == 0 {
        return Err("HPM 固件缺少 main 入口符号".into());
    }
    let binary = flash_image(&elf_bytes, flash_base as u32, flash_bytes)?;
    if layered {
        let app_addr = layout["layers"]["app"]["address"]
            .as_u64()
            .ok_or("缺少应用层起始地址")?;
        let app_cap = layout["layers"]["app"]["maxBytes"]
            .as_u64()
            .ok_or("缺少应用层容量")?;
        if main_addr < app_addr || main_addr >= app_addr + app_cap {
            return Err("HPM main 入口未链接至应用层分区".into());
        }
        for id in ["algo", "app"] {
            let section_name = format!(".text_{id}");
            let section = obj
                .section_by_name(&section_name)
                .ok_or_else(|| format!("缺少 {id} 固件层代码区域"))?;
            let expected = layout["layers"][id]["address"]
                .as_u64()
                .ok_or("缺少固件层地址")?;
            let capacity = layout["layers"][id]["maxBytes"]
                .as_u64()
                .ok_or("缺少固件层容量")?;
            let bytes = section.data().map_err(|e| e.to_string())?;
            if id == "app" && !app_objects.is_empty() && bytes.len() <= 8 {
                return Err("app 固件层代码为空".into());
            }
            let offset = expected
                .checked_sub(flash_base)
                .ok_or("固件层地址早于镜像起始地址")? as usize;
            if section.address() != expected
                || bytes.len() as u64 > capacity
                || binary.get(offset..offset + bytes.len()) != Some(bytes)
            {
                return Err(format!("{id} 固件层的烧录内容与所选扇区地址不一致"));
            }
        }
    }
    fs::write(&bin, &binary).map_err(|e| e.to_string())?;
    if linked_fresh {
        crate::incremental::save_link_signature(
            &file_cache,
            &link_sig,
            &compiler_key,
            &args,
            &linker,
            &objects,
        );
    }
    let segments = super::elf32_load_segments(&elf_bytes)?;
    let flash_ranges = super::elf32_flash_ranges(&segments, &obj, flash_base, flash_bytes);
    let mut hex_segments = Vec::new();
    for seg in &segments {
        if seg.file_size == 0 {
            continue;
        }
        let file_start = seg.file_offset as usize;
        let file_size = seg.file_size as usize;
        let file_end = file_start
            .checked_add(file_size)
            .ok_or("ELF 加载数据越界")?;
        let slice = elf_bytes
            .get(file_start..file_end)
            .ok_or("ELF 加载数据越界")?;
        hex_segments.push((seg.load_address as u32, slice.to_vec()));
    }
    let mut artifacts = Vec::new();
    if let Some(boot_cfg) = &boot_config {
        progress(crate::terminal::tr(
            "[bootloader] Generate and build bootloader",
            "[bootloader] 生成并编译自研引导程序",
        ));
        let firmware_root = crate::generator::foc::locate(workspace, assets);
        let boot_dir = build.join("bootloader");
        fs::create_dir_all(&boot_dir).map_err(|e| e.to_string())?;
        let boot_meta = crate::bootloader::generate(project, &firmware_root, &boot_dir)?;
        let info = &boot_meta["platformStartup"]["coordinator"];
        let b_addr = info["address"].as_u64().ok_or("缺少 Bootloader 分区地址")? as u32;
        let b_max = info["bytes"].as_u64().ok_or("缺少 Bootloader 分区大小")?;
        let mut b_flags = vec![
            "-march=rv32imafdc_zicsr_zifencei".to_owned(),
            "-mabi=ilp32d".into(),
            "-mcmodel=medlow".into(),
            "-Os".into(),
            "-g".into(),
            "-ffunction-sections".into(),
            "-fdata-sections".into(),
            "-fno-common".into(),
            "-DCONFIG_DISABLE_GLOBAL_IRQ_ON_STARTUP=1".into(),
            "-DCONFIG_NOT_ENABLE_DCACHE=1".into(),
            "-DFLASH_XIP=1".into(),
            "-D__HPM5E3Y__=1".into(),
            "-DHPM_BUILD_TYPE=flash_xip".into(),
        ];
        if lto {
            b_flags.push("-flto=auto".into());
        }
        let mut b_includes = vec![boot_dir.clone(), boot_dir.join("platform")];
        for rel in [
            "drivers/inc",
            "arch",
            "arch/riscv/intc",
            "arch/riscv/l1c",
            "soc/HPM5E00/HPM5E3Y",
            "soc/HPM5E00/HPM5E31",
            "soc/HPM5E00/ip",
        ] {
            b_includes.push(sdk.join(rel));
        }
        let b_sources = [
            "bootloader.c",
            "boot_hash.c",
            "boot_handoff.c",
            "boot_trial.c",
            "boot_configuration.c",
            "boot_shared.c",
            "loader_entry.c",
            "platform/boot_flash.c",
            "platform/boot_flash_io.c",
            "platform/boot_start.c",
            "platform/boot_start_io.c",
        ];
        let b_sdk_sources = [
            format!("{soc}/system.c"),
            format!("{soc}/toolchains/gcc/start.S"),
            format!("{soc}/toolchains/gcc/initfini.c"),
            format!("{soc}/toolchains/reset.c"),
            format!("{soc}/toolchains/trap.c"),
            format!("{soc}/boot/hpm_bootheader.c"),
            "drivers/src/hpm_pmp_drv.c".to_owned(),
            "arch/riscv/l1c/hpm_l1c_drv.c".to_owned(),
        ];
        let mut b_units: Vec<(PathBuf, String, bool)> = Vec::new();
        for src_rel in b_sources {
            b_units.push((
                boot_dir.join(src_rel),
                format!("loader_{}", src_rel.replace(['/', '.'], "_")),
                true,
            ));
        }
        for (idx, rel) in b_sdk_sources.iter().enumerate() {
            b_units.push((file(&sdk, rel)?, format!("loader_sdk_{idx}"), false));
        }
        let b_cache_dir = boot_dir.join("obj-cache");
        fs::create_dir_all(&b_cache_dir).map_err(|e| e.to_string())?;
        let b_objs = super::workers::compile(
            &b_units,
            |(src_path, unit_name, strict)| {
                let obj_path = boot_dir.join(format!("{unit_name}.o"));
                let mut c_args = b_flags.clone();
                if src_path.extension().is_some_and(|e| e == "c") {
                    c_args.push("-std=gnu11".into());
                    if *strict {
                        c_args.extend(["-Wall".into(), "-Wextra".into(), "-Werror".into()]);
                    }
                }
                for inc in &b_includes {
                    c_args.push(format!("-I{}", external(inc)));
                }
                c_args.extend([
                    "-c".into(),
                    external(src_path),
                    "-o".into(),
                    external(&obj_path),
                ]);
                let uses_depfile = src_path.extension().is_some_and(|e| e == "c" || e == "S");
                let (dep_path, sig_path) =
                    crate::incremental::dep_and_sig_paths(&b_cache_dir, unit_name);
                if !full
                    && crate::incremental::is_up_to_date(
                        &file_cache,
                        &obj_path,
                        uses_depfile.then_some(dep_path.as_path()),
                        &sig_path,
                        &compiler_key,
                        &c_args,
                        src_path,
                        &[],
                    )
                {
                    runner.record(&compiler, &c_args);
                    return Ok(obj_path);
                }
                crate::incremental::invalidate(&sig_path)?;
                let mut run_args = c_args.clone();
                if uses_depfile {
                    run_args.extend(["-MD".into(), "-MF".into(), external(&dep_path)]);
                }
                runner.run(&compiler, run_args)?;
                crate::incremental::save_signature(
                    &file_cache,
                    uses_depfile.then_some(dep_path.as_path()),
                    &sig_path,
                    &compiler_key,
                    &c_args,
                    src_path,
                    &[],
                );
                Ok(obj_path)
            },
            |_| {},
        )?;
        let b_elf = boot_dir.join("boot_loader.elf");
        let b_bin = boot_dir.join("boot_loader.bin");
        let b_map = boot_dir.join("boot_loader.map");
        let b_ld = boot_dir.join(text(&info["gccLinker"]));
        let b_link_sig = b_cache_dir.join("boot_loader.link.sig");
        let mut l_args = b_flags;
        l_args.extend([
            "-nostartfiles".into(),
            "--specs=nano.specs".into(),
            "--specs=nosys.specs".into(),
            format!("-T{}", external(&b_ld)),
            format!(
                "-Wl,-Map={},--gc-sections,--undefined=main",
                external(&b_map)
            ),
        ]);
        l_args.extend(b_objs.iter().map(|p| external(p)));
        l_args.extend(
            ["-Wl,--start-group", "-lc", "-lgcc", "-Wl,--end-group", "-o"].map(str::to_owned),
        );
        l_args.push(external(&b_elf));
        let (b_elf_bytes, b_bytes) = if !full
            && crate::incremental::is_link_up_to_date(
                &file_cache,
                &b_elf,
                &b_bin,
                &b_link_sig,
                &compiler_key,
                &l_args,
                &b_ld,
                &b_objs,
            ) {
            runner.record(&compiler, &l_args);
            (
                fs::read(&b_elf).map_err(|e| e.to_string())?,
                fs::read(&b_bin).map_err(|e| e.to_string())?,
            )
        } else {
            crate::incremental::invalidate(&b_link_sig)?;
            runner.run(&compiler, l_args.clone())?;
            let b_elf_bytes = fs::read(&b_elf).map_err(|e| e.to_string())?;
            let b_obj = object::File::parse(b_elf_bytes.as_slice()).map_err(|e| e.to_string())?;
            if b_obj.architecture() != object::Architecture::Riscv32
                || b_obj.entry()
                    != u64::from(b_addr) + crate::generator::hpm_board::APP_ENTRY_OFFSET
                || b_obj
                    .section_by_name(".boot_header")
                    .is_none_or(|s| s.address() != u64::from(b_addr) + 0x1000)
                || b_obj
                    .section_by_name(".nor_cfg_option")
                    .is_none_or(|s| s.address() != u64::from(b_addr) + 0x400)
            {
                return Err("HPM Bootloader ELF 启动头或入口不符".into());
            }
            let b_bytes = flash_image(&b_elf_bytes, b_addr, b_max)?;
            if b_bytes.len() < 8 || b_bytes.len() as u64 > b_max {
                return Err(format!(
                    "Bootloader 大小 {} 超出分区容量 {b_max}",
                    b_bytes.len()
                ));
            }
            crate::generator::write(&b_bin, &b_bytes)?;
            crate::incremental::save_link_signature(
                &file_cache,
                &b_link_sig,
                &compiler_key,
                &l_args,
                &b_ld,
                &b_objs,
            );
            (b_elf_bytes, b_bytes)
        };
        for seg in super::elf32_load_segments(&b_elf_bytes)? {
            if seg.file_size == 0 {
                continue;
            }
            let file_start = seg.file_offset as usize;
            let file_end = file_start
                .checked_add(seg.file_size as usize)
                .ok_or("Bootloader ELF 加载数据越界")?;
            let slice = b_elf_bytes
                .get(file_start..file_end)
                .ok_or("Bootloader ELF 加载数据越界")?;
            hex_segments.push((seg.load_address as u32, slice.to_vec()));
        }
        artifacts.push(json!({
            "kind": "bootloader-bin",
            "core": "rv32",
            "role": "loader",
            "path": b_bin,
            "size": b_bytes.len(),
            "sha256": sha256(&b_bytes),
            "loadAddress": b_addr
        }));
        let pkg = crate::bootloader::package(boot_cfg, 1, &[("rv32", binary.as_slice())])?;
        let slave_bin = build.join(rt_shared::project::SLAVE_BIN_FILE);
        crate::generator::write(&slave_bin, &pkg.bytes)?;
        artifacts.push(json!({
            "kind": "slave-image",
            "format": "ota-package",
            "path": slave_bin,
            "size": pkg.bytes.len(),
            "sha256": sha256(&pkg.bytes)
        }));
    } else {
        let slave_bin = build.join(rt_shared::project::SLAVE_BIN_FILE);
        crate::generator::write(&slave_bin, &binary)?;
        artifacts.push(json!({
            "kind": "slave-image",
            "format": "raw-binary",
            "core": "rv32",
            "path": slave_bin,
            "size": binary.len(),
            "sha256": sha256(&binary),
            "loadAddress": flash_base as u32
        }));
    }
    hex_segments.sort_by_key(|(addr, _)| *addr);
    let hex = encode_hex(&hex_segments)?;
    let hex_path = build.join(rt_shared::project::SLAVE_HEX_FILE);
    crate::generator::write(&hex_path, &hex)?;
    for (kind, path) in [
        ("bin", &bin),
        ("elf", &elf),
        ("hex", &hex_path),
        ("map", &map),
    ] {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        artifacts.push(json!({"kind":kind,"core":"rv32","path":path,"size":data.len(),"sha256":sha256(&data),"loadAddress":flash_base as u32}));
    }
    if ethercat {
        let name = crate::generator::ethercat::device_name(project)?;
        for (kind, path) in crate::generator::ethercat::artifact_paths(root, &name) {
            let data = fs::read(&path).map_err(|e| e.to_string())?;
            artifacts
                .push(json!({"kind":kind,"path":path,"size":data.len(),"sha256":sha256(&data)}));
        }
    }
    let used_total: usize = hex_segments.iter().map(|(_, data)| data.len()).sum();
    let images = json!([{"core":"rv32","address":flash_base as u32,"bytes":binary.len(),"bin":bin,"elf":elf,"entry":obj.entry(),"resetVector":obj.entry(),"flashRanges":flash_ranges}]);
    write(
        &build.join("reports/target-result.json"),
        &json!({"images":images,"symbols":symbols,"buildId":build_id}),
    )?;
    let config = &report["parameters"]["config"];
    let encoder_active = config["angle_source"] == 1;
    let velocity = config["velocity_feedback_enabled"] == true;
    let required_sensors = if encoder_active {
        if config["position_output_axis"] == true
            || config["position"]["full_closed_loop"] == true
            || (velocity && config["velocity_output_axis"] == true)
        {
            3
        } else {
            1
        }
    } else {
        0
    };
    let canfd = crate::generator::foc_policy::canfd_enabled(project);
    let mut updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"images":images,"flashaddresses":{"rv32":flash_base as u32},"flashLayout":layout,"toolchain":selected["label"],"toolchainId":selected["id"],"memoryPolicy":spec["memoryPolicy"],"effectiveCoreConfigs":spec["coreConfigs"],"identity":{"buildId":build_id,"mailboxAddress":0xF0201FC0u32,"imageAddress":flash_base as u32,"resetHandler":obj.entry()},"operationJlink":{"version":1,"address":0xF0200000u32,"size":256,"interface":"JTAG"},"operationParameters":{"revision":1,"groups":if velocity {63} else {51}},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":config["supported_modes"],"modeMaskSchema":"cst-csv-pd-pp-pv-pt-hm-csp-asc","requiredSensorMask":required_sensors,"outputZeroEnabled":config["output_zero_enabled"],"torqueZeroEnabled":config["torque"]["zero_enabled"],"encoderNonlinearityEnabled":false,"velocityFeedbackEnabled":velocity,"dynamicPidEnabled":false,"electricalOffsetRecovery":false},"operationTransports":{"jlink":true,"ethercat":ethercat,"canfd":canfd,"exclusiveControl":true,"revision":1},"firmwarePolicy":report["parameters"]["policy"],"target":{"adapter":"hpm5e3y-ytd","protocol":"min-foc-jlink-v1"},"trace":{},"unsupported":["usb-protocol"],"hardwareVerified":true,"compiledAt":chrono::Utc::now().to_rfc3339()});
    if ethercat {
        let protocol = crate::generator::ethercat::protocol();
        updates["operationEthercat"] = json!({"revision":protocol["revision"],"rxBytes":protocol["rxBytes"],"txBytes":protocol["txBytes"],"synchronization":"SM2","singleSlave":true});
    }
    for (k, v) in updates.as_object().unwrap() {
        manifest[k] = v.clone();
    }
    runner.flush_commands()?;
    write(&build.join("reports/manifest.json"), manifest)?;
    write(
        &build.join("reports/target-dependencies.json"),
        &json!({"sdk":sdk,"testedSdkTag":"v1.13.0","identityInputs":inputs,"adapter":"hpm5e3y-ytd"}),
    )?;
    progress(&super::progress::linked("rv32", total_units, used_total));
    Ok(
        json!({"id":manifest["id"],"root":root,"status":"built","artifacts":artifacts,"manifest":manifest}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_placement_uses_module_ownership_in_both_layouts() {
        let source = Path::new("custom/control.c");
        for layered in [false, true] {
            assert!(fast_source("algo-control", source, layered));
            assert!(!fast_source("algo-calibration", source, layered));
            assert_eq!(fast_source("algo-filter", source, layered), !layered);
            assert_eq!(fast_source("algo-compensator", source, layered), !layered);
            for name in [
                "vibration_damping.c",
                "vibration_damping_config.c",
                "torque_thermal_gradient.c",
                "torque_thermal_gradient_config.c",
            ] {
                assert!(fast_source("algo-compensator", Path::new(name), layered));
                assert!(!fast_source("algo-calibration", Path::new(name), layered));
            }
        }
    }

    #[test]
    fn fast_selectors_split_text_and_rodata_across_ilm_and_dlm() {
        let template = concat!(
            "    .fast : AT(__fast_load_addr__) ALIGN(8) {\n",
            "        *(.fast)\n",
            "    } > ILM\n",
            "    .fast_ram.init : AT(__fast_ram_init_load_addr__) ALIGN(8) {\n",
            "        KEEP(*(.fast_ram.init))\n",
            "        KEEP(*(.fast_ram.init.*))\n",
            "    } > DLM\n",
        );
        let generated = apply_fast_selectors(template, &["realtime.o".to_owned()]);
        let fast_pos = generated.find(".fast :").unwrap();
        let dlm_pos = generated.find(".fast_ram.init :").unwrap();
        let text_pos = generated.find("*realtime.o (.text .text.*)").unwrap();
        let rodata_pos = generated
            .find("*realtime.o (.rodata .rodata.* .srodata .srodata.*)")
            .unwrap();
        assert!(fast_pos < text_pos && text_pos < dlm_pos);
        assert!(dlm_pos < rodata_pos);
    }
}
