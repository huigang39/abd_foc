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
    fs::write(path, serde_json::to_vec_pretty(v).unwrap()).map_err(|e| e.to_string())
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
            let bundled = workspace.join("runtime/sdks/hpm");
            if bundled.is_dir() {
                bundled
            } else {
                workspace.join(".tools/hpm-sdk")
            }
        });
    if !candidate.is_dir() {
        return Err(crate::terminal::tr("HPM SDK not found. Select the SDK directory in the build settings.","未找到 HPM SDK, 请点击「导入平台 SDK」选择目录").into());
    }
    validate_sdk_dir(&candidate)
}
pub(crate) fn compile(
    workspace: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    spec: &Value,
    report: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    if !array(&spec["driverModules"]).is_empty() {
        return Err("HPM 自定义驱动链接尚未验证".into());
    }
    let selected = toolchains::resolve(workspace, project)?;
    if selected["driver"] != "gcc" || !text(&selected["target"]).starts_with("riscv32") {
        return Err(crate::terminal::tr("HPM5E3Y requires riscv32-unknown-elf GCC.","HPM5E3Y 需要 riscv32-unknown-elf GCC").into());
    }
    let sdk = sdk(workspace)?;
    let compiler = PathBuf::from(text(&selected["executable"]));
    let build = root.join("build");
    fs::create_dir_all(build.join("obj-rv32")).map_err(|e| e.to_string())?;
    let host_libs = compiler
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("host-libs");
    let environment = if cfg!(target_os = "macos") && host_libs.is_dir() {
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
    for driver in ["adc16", "pwmv2", "pllctlv2", "uart", "ewdg", "pmp", "mcan"] {
        sdk_sources.push(format!("drivers/src/hpm_{driver}_drv.c"));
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
    let mut sources = Vec::new();
    let mut hashes = BTreeMap::new();
    for directory in includes.iter().filter(|p| p.starts_with(&sdk)) {
        hash_headers(&sdk, directory, &mut hashes)?;
    }
    for (i, unit) in array(&spec["modules"]).iter().enumerate() {
        if unit["core"] != "rv32" {
            return Err("HPM 固件包含非 RV32 模块".into());
        }
        let src = file(root, text(&unit["source"]))?;
        hashes.insert(
            text(&unit["source"]).to_owned(),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        let layer = crate::layer_packages::module_layer(text(&unit["moduleId"]));
        sources.push((
            src,
            format!("module_{i}_{layer}"),
            text(&unit["optimization"]).to_owned(),
            true,
            layer,
        ));
    }
    for (i, rel) in sdk_sources.iter().enumerate() {
        let src = file(&sdk, rel)?;
        hashes.insert(
            format!("sdk/{rel}"),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        sources.push((src, format!("sdk_{i}"), "O2".into(), false, "hw"));
    }
    let layout = crate::generator::hpm_board::flash(project)?;
    let flash_base = layout["rv32"]["address"]
        .as_u64()
        .ok_or(crate::terminal::tr("Missing firmware flash start address.","缺少固件 Flash 分区起始地址"))?;
    let flash_bytes = layout["rv32"]["maxBytes"]
        .as_u64()
        .ok_or(crate::terminal::tr("Missing firmware flash capacity.","缺少固件 Flash 分区容量"))?;
    let layered = layout.get("layers").is_some_and(Value::is_object);
    let linker = file(root, "firmware/hardware/board/platform/hpm5e/rv32.ld")?;
    hashes.insert(
        "linker".into(),
        sha256(&fs::read(&linker).map_err(|e| e.to_string())?),
    );
    let inputs = json!({"schema":"hpm5e3y-build-v1","project":manifest["projectFingerprint"],"library":manifest["codeLibrary"],"compiler":selected,"sources":hashes});
    let build_id = sha256(&serde_json::to_vec(&inputs).unwrap());
    sources.push((
        crate::layer_packages::write_identity(root, &build_id)?,
        "build_identity".into(),
        "O2".into(),
        true,
        "hw",
    ));
    let lto = spec["lto"].as_bool().ok_or(crate::terminal::tr("Specify whether to enable LTO.","请设置 LTO 开关"))?;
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
    let file_cache = crate::incremental::FileHashCache::new();
    let compiler_key = format!("{}:{}", external(&compiler), text(&selected["version"]));
    let total_units = sources.len();
    progress(&super::progress::sources("rv32", 0, total_units));
    let build_unit = |(source, name, opt, strict, layer): &(PathBuf, String, String, bool, &'static str)| -> Result<(PathBuf, bool, &'static str, bool), String> {
        if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&opt.as_str()) {
            return Err(crate::terminal::tr_format!("Unsupported optimization level {opt}","不支持优化级别 {opt}"));
        }
        let obj = obj_dir.join(format!("{name}.o"));
        let mut args = base.clone();
        if lto && *strict {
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
        let uses_depfile = source
            .extension()
            .is_some_and(|e| e == "c" || e == "S");
        let (dep_path, sig_path) = crate::incremental::dep_and_sig_paths(&obj_dir, name);
        let was_cached = if crate::incremental::is_up_to_date(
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
        let relative = source.to_string_lossy().replace('\\', "/");
        let is_fast_algo = if layered {
            relative.contains("/algorithms/current_loop/")
                || relative.contains("/algorithms/modulation/")
                || relative.contains("/algorithms/observer/")
        } else {
            relative.contains("/algorithms/")
        };
        let is_fast = is_fast_algo
            || relative.contains("/application/control_loop/")
            || relative.contains("/application/fault/")
            || relative.contains("/application/state_machine/")
            || relative.contains("/hardware/actuator/")
            || relative.contains("/hardware/board/drivers/")
            || relative.contains("/hardware/board/protocol/")
            || relative.ends_with("/application/scheduler/algorithm_exchange.c")
            || relative.ends_with("/application/scheduler/control_exchange.c")
            || relative.ends_with("/application/scheduler/hardware_exchange.c")
            || relative.ends_with("/hardware/board/peripherals/ytd_hpm5e.c")
            || relative.ends_with("/hardware/board/peripherals/hardware_runtime.c")
            || relative.ends_with("/hardware/board/peripherals/current_client.c")
            || relative.ends_with("/hardware/board/platform/core_exchange.c")
            || relative.ends_with("/hardware/board/platform/uart.c")
            || relative.ends_with("/hardware/board/platform/hpm5e/gpio.c")
            || relative.ends_with("/hardware/board/platform/hpm5e/memory.c")
            || relative.ends_with("/hardware/board/platform/hpm5e/uart.c");
        Ok((obj, is_fast, *layer, was_cached))
    };
    let mut objects = Vec::new();
    let mut fast_objects = Vec::new();
    let mut algo_objects = Vec::new();
    let mut app_objects = Vec::new();
    let mut built = 0usize;
    let mut reused = 0usize;
    let jobs = crate::incremental::parallel_jobs();
    for batch in sources.chunks(jobs) {
        let results = std::thread::scope(|scope| {
            let handles: Vec<_> = batch.iter().map(|item| scope.spawn(|| build_unit(item))).collect();
            handles
                .into_iter()
                .map(|h| h.join().map_err(|_| crate::terminal::tr("Compiler worker exited unexpectedly.","编译线程异常").to_owned()).and_then(|r| r))
                .collect::<Vec<_>>()
        });
        built += batch.len();
        progress(&super::progress::sources("rv32", built, total_units));
        for result in results {
            let (obj, is_fast, layer, was_cached) = result?;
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
    }
    if reused > 0 {
        let rebuilt = total_units.saturating_sub(reused);
        progress(&super::progress::incremental("rv32", total_units, rebuilt, reused));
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
            if crate::incremental::is_link_up_to_date(
                &file_cache,
                &combined,
                &combined,
                &combined_sig,
                &compiler_key,
                &args,
                &linker,
                group,
            ) {
                runner.record(&compiler, &args);
            } else {
                runner.run(&compiler, args.clone())?;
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
    let linker = if fast_objects.is_empty() && !layered && flash_base == 0x80000000 {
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
            optimized = optimized.replace(
                "EXCLUDE_FILE (nx*.o* *libm*.a:* *libgcc*.a:*)",
                &excluded,
            );
        }
        if !fast_names.is_empty() {
            let selectors = fast_names
                .iter()
                .map(|name| format!("*{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)"))
                .collect::<Vec<_>>()
                .join("\n        ");
            optimized = optimized.replace(
                "        *(.fast)",
                &format!("        {selectors}\n        *(.fast)"),
            );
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
                .map(|name| format!("        *{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)"))
                .collect::<Vec<_>>()
                .join("\n");
            let app_sel = app_names
                .iter()
                .map(|name| format!("        *{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)"))
                .collect::<Vec<_>>()
                .join("\n");
            let layer_sections = format!(
                "    .text_algo ORIGIN(FLASH_ALGO) : ALIGN(8) {{\n        . = ALIGN(8);\n{algo_sel}\n        LONG(0x4F474C41)\n        . = ALIGN(8);\n    }} > FLASH_ALGO\n\n    .text_app ORIGIN(FLASH_APP) : ALIGN(8) {{\n        . = ALIGN(8);\n{app_sel}\n        LONG(0x5F505041)\n        . = ALIGN(8);\n    }} > FLASH_APP\n\n    .bss (NOLOAD) :"
            );
            optimized = optimized.replacen("    .bss (NOLOAD) :", &layer_sections, 1);
        } else if flash_base != 0x80000000 {
            optimized = replace_flash_line(
                &optimized,
                &format!("    FLASH (rx) : ORIGIN = 0x{flash_base:08X}, LENGTH = 0x{flash_bytes:X}"),
            )?;
        }
        let path = build.join("rv32_realtime.ld");
        fs::write(&path, optimized).map_err(|e| e.to_string())?;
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
    if crate::incremental::is_link_up_to_date(
        &file_cache,
        &elf,
        &elf,
        &link_sig,
        &compiler_key,
        &args,
        &linker,
        &objects,
    ) {
        runner.record(&compiler, &args);
    } else {
        runner.run(&compiler, args.clone())?;
        crate::incremental::save_link_signature(
            &file_cache,
            &link_sig,
            &compiler_key,
            &args,
            &linker,
            &objects,
        );
    }
    let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
    let obj = object::File::parse(elf_bytes.as_slice()).map_err(|e| e.to_string())?;
    if obj.architecture() != object::Architecture::Riscv32 || obj.entry() != flash_base + 0x3000 {
        return Err("HPM ELF 架构或 ROM 启动入口不符".into());
    }
    let mut symbols = json!({});
    crate::firmware_image::verify_uninitialized(
        &obj,
        &["identity", "host_mailbox", "parameter_mailbox"],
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
        ("parameter_mailbox", 0xF0200200, 512),
    ] {
        if symbols[format!("rv32.{name}")]["address"] != addr
            || symbols[format!("rv32.{name}")]["size"] != size
        {
            return Err(format!("HPM {name} 邮箱地址或 ABI 长度不符"));
        }
    }
    if obj
        .section_by_name(".boot_header")
        .is_none_or(|s| s.address() != flash_base + 0x1000)
        || obj
            .section_by_name(".nor_cfg_option")
            .is_none_or(|s| s.address() != flash_base + 0x400)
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
    let u16_at = |offset: usize| -> Result<usize, String> {
        Ok(u16::from_le_bytes(
            elf_bytes
                .get(offset..offset + 2)
                .ok_or("ELF header truncated")?
                .try_into()
                .unwrap(),
        ) as usize)
    };
    let u32_at = |offset: usize| -> Result<u64, String> {
        Ok(u32::from_le_bytes(
            elf_bytes
                .get(offset..offset + 4)
                .ok_or("ELF header truncated")?
                .try_into()
                .unwrap(),
        ) as u64)
    };
    let phoff = u32_at(28)? as usize;
    let phsize = u16_at(42)?;
    let phcount = u16_at(44)?;
    if phsize < 32 {
        return Err("ELF program header size invalid".into());
    }
    let mut flash_ranges = Vec::new();
    for section in obj.sections() {
        if !matches!(section.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & 2 != 0) {
            continue;
        }
        let Some((offset, size)) = section.file_range() else {
            continue;
        };
        if size == 0 {
            continue;
        }
        for index in 0..phcount {
            let start = phoff + index * phsize;
            if u32_at(start)? != 1 {
                continue;
            }
            let file_start = u32_at(start + 4)?;
            let file_size = u32_at(start + 16)?;
            if offset < file_start || offset + size > file_start + file_size {
                continue;
            }
            let load = u32_at(start + 12)? + offset - file_start;
            if load >= flash_base && load + size <= flash_base + flash_bytes {
                flash_ranges.push(json!({"address": load, "bytes": size}));
            }
            break;
        }
    }
    let mut hex_segments = Vec::new();
    for index in 0..phcount {
        let start = phoff + index * phsize;
        if u32_at(start)? != 1 {
            continue;
        }
        let file_start = u32_at(start + 4)? as usize;
        let load = u32_at(start + 12)? as u32;
        let file_size = u32_at(start + 16)? as usize;
        if file_size == 0 {
            continue;
        }
        let slice = elf_bytes
            .get(file_start..file_start + file_size)
            .ok_or("ELF 加载数据越界")?;
        hex_segments.push((load, slice.to_vec()));
    }
    hex_segments.sort_by_key(|(addr, _)| *addr);
    let hex = encode_hex(&hex_segments)?;
    let hex_path = build.join("foc.hex");
    fs::write(&hex_path, &hex).map_err(|e| e.to_string())?;
    let mut artifacts = Vec::new();
    for (kind, path) in [
        ("bin", &bin),
        ("elf", &elf),
        ("hex", &hex_path),
        ("map", &map),
    ] {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        artifacts.push(json!({"kind":kind,"core":"rv32","path":path,"size":data.len(),"sha256":sha256(&data),"loadAddress":flash_base as u32}));
    }
    let used_total: usize = hex_segments.iter().map(|(_, data)| data.len()).sum();
    let images = json!([{"core":"rv32","address":flash_base as u32,"bytes":binary.len(),"bin":bin,"elf":elf,"entry":obj.entry(),"resetVector":obj.entry(),"flashRanges":flash_ranges}]);
    write(
        &build.join("reports/target-result.json"),
        &json!({"images":images,"symbols":symbols,"buildId":build_id}),
    )?;
    let config = &report["parameters"]["config"];
    let encoder_active = config["angle_source"] == 1;
    let speed = config["speed_feedback_enabled"] == true;
    let required_sensors = if encoder_active {
        if config["position_output_axis"] == true || (speed && config["speed_output_axis"] == true)
        {
            3
        } else {
            1
        }
    } else {
        0
    };
    let canfd = crate::generator::foc_policy::canfd_enabled(project);
    let updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"images":images,"flashaddresses":{"rv32":flash_base as u32},"flashLayout":layout,"toolchain":selected["label"],"toolchainId":selected["id"],"memoryPolicy":spec["memoryPolicy"],"effectiveCoreConfigs":spec["coreConfigs"],"identity":{"buildId":build_id,"mailboxAddress":0xF0201FC0u32,"imageAddress":flash_base as u32,"resetHandler":obj.entry()},"operationJlink":{"version":4,"address":0xF0200000u32,"size":256,"interface":"JTAG"},"operationParameters":{"revision":2,"groups":if speed {63} else {51}},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":config["supported_modes"],"modeMaskSchema":"cst-csv-pd-pp-pv-pt-hm-csp-if-vf-asc","requiredSensorMask":required_sensors,"outputZeroEnabled":config["output_zero_enabled"],"torqueZeroEnabled":config["torque"]["zero_enabled"],"encoderNonlinearityEnabled":false,"speedFeedbackEnabled":speed,"dynamicPidEnabled":false,"electricalOffsetRecovery":false},"operationTransports":{"jlink":true,"ethercat":false,"canfd":canfd,"exclusiveControl":true,"revision":1},"firmwarePolicy":report["parameters"]["policy"],"target":{"adapter":"hpm5e3y-ytd","protocol":"min-foc-jlink-v4"},"trace":{},"unsupported":["ethercat-esc","usb-protocol"],"hardwareVerified":true,"compiledAt":chrono::Utc::now().to_rfc3339()});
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
