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
        return Err("HPM 源文件路径越界。".into());
    }
    let p = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("{relative}: {e}"))?;
    if !p.starts_with(root) {
        return Err("HPM 源文件路径越界。".into());
    }
    Ok(p)
}
fn hash_headers(
    root: &Path,
    directory: &Path,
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
            hash_headers(root, &path, hashes)?;
        } else if path.extension().is_some_and(|e| e == "h") {
            hashes.insert(
                format!("sdk/{rel}"),
                sha256(&fs::read(path).map_err(|e| e.to_string())?),
            );
        }
    }
    Ok(())
}
pub(crate) fn sdk(workspace: &Path) -> Result<PathBuf, String> {
    let sdk = std::env::var_os("HPM_SDK_BASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.join(".tools/hpm-sdk"))
        .canonicalize()
        .map_err(|_| "请安装 HPM SDK v1.13.0 并设置 HPM_SDK_BASE。")?;
    for relative in [
        "soc/HPM5E00/HPM5E3Y/hpm_soc.h",
        "soc/HPM5E00/HPM5E31/toolchains/gcc/start.S",
        "drivers/inc/hpm_adc16_drv.h",
    ] {
        file(&sdk, relative)?;
    }
    Ok(sdk)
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
        return Err("HPM 自定义驱动链接尚未验证。".into());
    }
    let selected = toolchains::resolve(workspace, project)?;
    if selected["driver"] != "gcc" || !text(&selected["target"]).starts_with("riscv32") {
        return Err("HPM5E3Y 需要 riscv32-unknown-elf GCC。".into());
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
    for driver in ["adc16", "pwmv2", "pllctlv2", "uart", "ewdg", "pmp"] {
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
            return Err("HPM 固件包含非 RV32 模块。".into());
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
    for (i, rel) in sdk_sources.iter().enumerate() {
        let src = file(&sdk, rel)?;
        hashes.insert(
            format!("sdk/{rel}"),
            sha256(&fs::read(&src).map_err(|e| e.to_string())?),
        );
        sources.push((src, format!("sdk_{i}"), "O2".into(), false));
    }
    let layout = crate::generator::hpm_board::flash(project)?;
    let flash_bytes = layout["rv32"]["maxBytes"]
        .as_u64()
        .ok_or("缺少固件 Flash 分区容量。")?;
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
    ));
    let lto = spec["lto"].as_bool().ok_or("请设置 LTO 开关。")?;
    let mut base = vec![
        "-march=rv32imafdc_zicsr_zifencei".to_owned(),
        "-mabi=ilp32d".into(),
        "-mcmodel=medlow".into(),
        "-g3".into(),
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
        base.push("-flto".into());
    }
    for path in includes {
        base.push(format!("-I{}", external(&path)));
    }
    let mut objects = Vec::new();
    let mut fast_objects = Vec::new();
    for (source, name, opt, strict) in sources {
        if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&opt.as_str()) {
            return Err(format!("不支持优化级别 {opt}"));
        }
        let obj = build.join("obj-rv32").join(format!("{name}.o"));
        let mut args = base.clone();
        args.push(format!("-{opt}"));
        if source.extension().is_some_and(|e| e == "c") {
            args.push("-std=gnu11".into());
            if strict {
                args.extend(["-Wall", "-Wextra", "-Werror"].map(str::to_owned));
            }
        }
        args.extend(["-c".into(), external(&source), "-o".into(), external(&obj)]);
        runner.run(&compiler, args)?;
        let relative = source.to_string_lossy().replace('\\', "/");
        if relative.contains("/algorithms/current_loop/") || relative.contains("/algorithms/observer/") {
            fast_objects.push(obj.clone());
        }
        objects.push(obj);
    }
    if lto && !fast_objects.is_empty() {
        let combined = build.join("obj-rv32/realtime.o");
        let mut args = base.clone();
        args.extend(["-r".into(), "-nostdlib".into(), "-flinker-output=nolto-rel".into(),
            format!("-{}", text(&spec["optimization"]))]);
        args.extend(fast_objects.iter().map(|p| external(p)));
        args.extend(["-o".into(), external(&combined)]);
        runner.run(&compiler, args)?;
        objects.retain(|p| !fast_objects.contains(p));
        objects.push(combined.clone());
        fast_objects = vec![combined];
    }
    let linker = if fast_objects.is_empty() { linker } else {
        let source = fs::read_to_string(&linker).map_err(|e| e.to_string())?;
        let names = fast_objects.iter().map(|p| p.file_name().unwrap().to_string_lossy()).collect::<Vec<_>>();
        let excluded = format!("EXCLUDE_FILE (nx*.o* {})", names.iter().map(|s| format!("*{s}")).collect::<Vec<_>>().join(" "));
        let selectors = names.iter().map(|name| format!("*{name} (.text .text.* .rodata .rodata.* .srodata .srodata.*)")).collect::<Vec<_>>().join("\n        ");
        let optimized = source.replace("EXCLUDE_FILE (nx*.o*)", &excluded)
            .replace("        *(.fast)", &format!("        {selectors}\n        *(.fast)"));
        let path = build.join("rv32_realtime.ld");
        fs::write(&path, optimized).map_err(|e| e.to_string())?;
        path
    };
    let elf = build.join("rv32.elf");
    let bin = build.join("rv32.bin");
    let map = build.join("rv32.map");
    let mut args = base.clone();
    args.extend(["-nostartfiles".into(),"--specs=nano.specs".into(),"--specs=nosys.specs".into(),format!("-T{}",external(&linker)),format!("-Wl,-Map={},--gc-sections,--defsym=_stack_size=16384,--defsym=_heap_size=4096,--defsym=_noncacheable_size=0,--defsym=_flash_size={flash_bytes}",external(&map))]);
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
    runner.run(&compiler, args)?;
    let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
    let obj = object::File::parse(elf_bytes.as_slice()).map_err(|e| e.to_string())?;
    if obj.architecture() != object::Architecture::Riscv32 || obj.entry() != 0x80003000 {
        return Err("HPM ELF 架构或 ROM 启动入口不符。".into());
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
            return Err(format!("HPM {name} 邮箱地址或 ABI 长度不符。"));
        }
    }
    if obj
        .section_by_name(".boot_header")
        .is_none_or(|s| s.address() != 0x80001000)
        || obj
            .section_by_name(".nor_cfg_option")
            .is_none_or(|s| s.address() != 0x80000400)
    {
        return Err("HPM ROM 启动头缺失。".into());
    }
    let binary = flash_image(&elf_bytes, 0x80000000, flash_bytes)?;
    fs::write(&bin, &binary).map_err(|e| e.to_string())?;
    let hex = encode_hex(&[(0x80000000, binary.clone())])?;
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
        artifacts.push(json!({"kind":kind,"core":"rv32","path":path,"size":data.len(),"sha256":sha256(&data),"loadAddress":0x80000000u32}));
    }
    let images = json!([{"core":"rv32","address":0x80000000u32,"bytes":binary.len(),"bin":bin,"elf":elf,"entry":obj.entry(),"resetVector":obj.entry(),"flashRanges":[{"address":0x80000000u32,"bytes":binary.len()}]}]);
    write(
        &build.join("reports/target-result.json"),
        &json!({"images":images,"symbols":symbols,"buildId":build_id}),
    )?;
    let config = &report["parameters"]["config"];
    let updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"images":images,"flashaddresses":{"rv32":0x80000000u32},"flashLayout":layout,"toolchain":selected["label"],"toolchainId":selected["id"],"memoryPolicy":spec["memoryPolicy"],"effectiveCoreConfigs":spec["coreConfigs"],"identity":{"buildId":build_id,"mailboxAddress":0xF0201FC0u32,"imageAddress":0x80000000u32,"resetHandler":obj.entry()},"operationJlink":{"version":4,"address":0xF0200000u32,"size":256,"interface":"JTAG"},"operationParameters":{"revision":2,"groups":51},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":config["supported_modes"],"modeMaskSchema":"cst-csv-pd-pp-pv-pt-hm-csp-if-vf-asc","requiredSensorMask":0,"outputZeroEnabled":false,"torqueZeroEnabled":config["torque"]["zero_enabled"],"encoderNonlinearityEnabled":false,"speedFeedbackEnabled":false,"dynamicPidEnabled":false,"electricalOffsetRecovery":false},"operationTransports":{"jlink":true,"ethercat":false,"exclusiveControl":true,"revision":1},"firmwarePolicy":report["parameters"]["policy"],"target":{"adapter":"hpm5e3y-ytd","protocol":"min-foc-jlink-v4"},"trace":{},"unsupported":["encoder-protocol-unconfirmed","ethercat-esc","canfd-protocol","usb-protocol","parameter-flash-write"],"hardwareVerified":false,"compiledAt":chrono::Utc::now().to_rfc3339()});
    for (k, v) in updates.as_object().unwrap() {
        manifest[k] = v.clone();
    }
    write(&build.join("reports/manifest.json"), manifest)?;
    write(
        &build.join("reports/target-dependencies.json"),
        &json!({"sdk":sdk,"testedSdkTag":"v1.13.0","identityInputs":inputs,"adapter":"hpm5e3y-ytd"}),
    )?;
    progress(&format!(
        "HPM5E3Y：已链接 RV32 固件 {} 字节，启动头与邮箱地址校验通过。",
        binary.len()
    ));
    Ok(
        json!({"id":manifest["id"],"root":root,"status":"built","artifacts":artifacts,"manifest":manifest}),
    )
}


