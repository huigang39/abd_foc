//! HPM5E3Y firmware build against the upstream HPM SDK (BSD-3-Clause).
use crate::{
    compiler::{encode_hex, sha256},
    compiler_foc::Runner,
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
    let linker = file(root, "firmware/hardware/platform/hpm5e3y/rv32.ld")?;
    hashes.insert(
        "linker".into(),
        sha256(&fs::read(&linker).map_err(|e| e.to_string())?),
    );
    let inputs = json!({"schema":"hpm5e3y-build-v1","project":manifest["projectFingerprint"],"library":manifest["codeLibrary"],"compiler":selected,"sources":hashes});
    let build_id = sha256(&serde_json::to_vec(&inputs).unwrap());
    let bytes = (0..32)
        .map(|i| format!("0x{}", &build_id[i * 2..i * 2 + 2]))
        .collect::<Vec<_>>()
        .join(",");
    fs::write(
        root.join("firmware/include/build_identity.h"),
        format!("#define BUILD_ID_BYTES {{{bytes}}}\n"),
    )
    .map_err(|e| e.to_string())?;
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
        // Enable D-cache in memory_init after the shared AHB bank is uncached.
        "-DCONFIG_NOT_ENABLE_DCACHE=1".into(),
        "-DFLASH_XIP=1".into(),
        "-D__HPM5E3Y__=1".into(),
        "-DHPM_BUILD_TYPE=flash_xip".into(),
    ];
    if lto {
        base.push("-flto".into());
    }
    for path in includes {
        base.push(format!("-I{}", path.display()));
    }
    let mut objects = Vec::new();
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
        args.extend([
            "-c".into(),
            source.display().to_string(),
            "-o".into(),
            obj.display().to_string(),
        ]);
        runner.run(&compiler, args)?;
        objects.push(obj);
    }
    let elf = build.join("rv32.elf");
    let bin = build.join("rv32.bin");
    let map = build.join("rv32.map");
    let mut args = base.clone();
    args.extend(["-nostartfiles".into(),"--specs=nano.specs".into(),"--specs=nosys.specs".into(),format!("-T{}",linker.display()),format!("-Wl,-Map={},--gc-sections,--defsym=_stack_size=16384,--defsym=_heap_size=4096,--defsym=_noncacheable_size=0,--defsym=_flash_size={flash_bytes}",map.display())]);
    args.extend(objects.iter().map(|o| o.display().to_string()));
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
    args.push(elf.display().to_string());
    runner.run(&compiler, args)?;
    let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
    let obj = object::File::parse(elf_bytes.as_slice()).map_err(|e| e.to_string())?;
    if obj.architecture() != object::Architecture::Riscv32 || obj.entry() != 0x80003000 {
        return Err("HPM ELF 架构或 ROM 启动入口不符。".into());
    }
    let mut symbols = json!({});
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
    let updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"images":images,"flashaddresses":{"rv32":0x80000000u32},"flashLayout":layout,"toolchain":selected["label"],"toolchainId":selected["id"],"memoryPolicy":spec["memoryPolicy"],"effectiveCoreConfigs":spec["coreConfigs"],"identity":{"buildId":build_id,"mailboxAddress":0xF0201FC0u32,"imageAddress":0x80000000u32,"resetHandler":obj.entry()},"operationJlink":{"version":4,"address":0xF0200000u32,"size":256,"interface":"JTAG"},"operationParameters":{"revision":2,"groups":51},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":33,"requiredSensorMask":0,"outputZeroEnabled":false,"torqueZeroEnabled":false,"encoderNonlinearityEnabled":false,"speedFeedbackEnabled":false,"dynamicPidEnabled":false,"electricalOffsetRecovery":false},"operationTransports":{"jlink":true,"ethercat":false,"exclusiveControl":true,"revision":1},"firmwarePolicy":report["parameters"]["policy"],"target":{"adapter":"hpm5e3y-ytd","protocol":"min-foc-jlink-v4"},"trace":{},"unsupported":["encoder-protocol-unconfirmed","ethercat-esc","canfd-protocol","usb-protocol","parameter-flash-write"],"hardwareVerified":false,"compiledAt":chrono::Utc::now().to_rfc3339()});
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

/// Copy initialized PT_LOAD bytes by physical/load address. Empty TLS and NOLOAD
/// mailboxes must never expand the flash image to their RAM virtual addresses.
fn flash_image(elf: &[u8], base: u32, max: u64) -> Result<Vec<u8>, String> {
    let word = |offset: usize| -> Result<u32, String> {
        let bytes = elf.get(offset..offset + 4).ok_or("ELF 程序头越界。")?;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    if elf.get(..6) != Some(&[0x7f, b'E', b'L', b'F', 1, 1]) {
        return Err("需要 ELF32 小端固件。".into());
    }
    let header = word(28)? as usize;
    let size = (word(40)? >> 16) as usize;
    let count = (word(44)? & 65535) as usize;
    if size < 32 || count == 0 {
        return Err("ELF 缺少有效加载段。".into());
    }
    let mut image = Vec::new();
    let mut ranges = Vec::new();
    for i in 0..count {
        let at = header + i * size;
        if word(at)? != 1 {
            continue;
        }
        let offset = word(at + 4)? as usize;
        let load = word(at + 12)?;
        let bytes = word(at + 16)? as usize;
        if bytes == 0 {
            continue;
        }
        let start = load.checked_sub(base).ok_or("ELF 初始化数据不在 Flash。")? as usize;
        let end = start.checked_add(bytes).ok_or("ELF 大小溢出。")?;
        if end as u64 > max {
            return Err("HPM 固件超过选定 Flash 分区。".into());
        }
        if ranges.iter().any(|&(a, b)| start < b && end > a) {
            return Err("ELF 加载段重叠。".into());
        }
        let data = elf
            .get(offset..offset + bytes)
            .ok_or("ELF 加载数据越界。")?;
        ranges.push((start, end));
        image.resize(image.len().max(end), 0xff);
        image[start..end].copy_from_slice(data);
    }
    if image.is_empty() {
        return Err("ELF 没有可烧录数据。".into());
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn elf(segments: &[(u32, u32, &[u8])]) -> Vec<u8> {
        let mut elf = vec![0u8; 52 + segments.len() * 32];
        elf[..6].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1]);
        elf[28..32].copy_from_slice(&52u32.to_le_bytes());
        elf[42..44].copy_from_slice(&32u16.to_le_bytes());
        elf[44..46].copy_from_slice(&(segments.len() as u16).to_le_bytes());
        for (i, (virtual_addr, load, data)) in segments.iter().enumerate() {
            let offset = elf.len() as u32;
            for (j, word) in [
                1,
                offset,
                *virtual_addr,
                *load,
                data.len() as u32,
                128,
                0,
                4,
            ]
            .iter()
            .enumerate()
            {
                let at = 52 + i * 32 + j * 4;
                elf[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
            elf.extend_from_slice(data);
        }
        elf
    }
    #[test]
    fn flash_uses_load_addresses_and_ignores_empty_tls_and_mailboxes() {
        let e = elf(&[
            (0x80000000, 0x80000000, &[1, 2]),
            (0x00200000, 0x80000010, &[3, 4]),
            (0xF0200000, 0, &[]),
        ]);
        let image = flash_image(&e, 0x80000000, 32).unwrap();
        assert_eq!(image.len(), 18);
        assert_eq!(&image[..2], &[1, 2]);
        assert_eq!(&image[2..16], &[0xff; 14]);
        assert_eq!(&image[16..], &[3, 4]);
        assert!(flash_image(&e, 0x80000000, 17).is_err());
        let overlapping = elf(&[
            (0x80000000, 0x80000000, &[1, 2]),
            (0x00200000, 0x80000001, &[3, 4]),
        ]);
        assert!(flash_image(&overlapping, 0x80000000, 32).is_err());
        assert!(flash_image(&e[..e.len() - 1], 0x80000000, 32).is_err());
        assert!(
            flash_image(
                &elf(&[(0xF0200000, 0xF0200000, &[1])]),
                0x80000000,
                1024 * 1024
            )
            .is_err()
        );
    }
}
