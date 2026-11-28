use crate::{process, toolchains};
use object::{Object, ObjectSymbol};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

fn text(path: &Path) -> String {
    let value = path.to_string_lossy();

    #[cfg(windows)]
    {
        if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(local) = value.strip_prefix(r"\\?\") {
            return local.to_owned();
        }
    }
    value.into_owned()
}
fn read_json(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).map_err(|e| e.to_string())
}
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn encode_hex(images: &[(u32, Vec<u8>)]) -> Result<Vec<u8>, String> {
    fn record(kind: u8, address: u16, data: &[u8]) -> String {
        let mut bytes = vec![data.len() as u8, (address >> 8) as u8, address as u8, kind];
        bytes.extend(data);
        bytes.push(0u8.wrapping_sub(bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b))));
        format!(
            ":{}\r\n",
            bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()
        )
    }
    let mut sorted: Vec<_> = images.iter().collect();
    sorted.sort_by_key(|(address, _)| address);
    if sorted.is_empty() {
        return Err("HEX 至少需要一个镜像。".into());
    }
    let mut end = 0u64;
    let mut upper = None;
    let mut output = String::new();
    for (address, data) in sorted {
        if data.is_empty()
            || u64::from(*address) < end
            || u64::from(*address) + data.len() as u64 > 0x1_0000_0000
        {
            return Err("HEX 镜像地址无效或发生重叠。".into());
        }
        end = u64::from(*address) + data.len() as u64;
        let mut offset = 0;
        while offset < data.len() {
            let current = u64::from(*address) + offset as u64;
            let high = (current >> 16) as u16;
            let low = current as u16;
            if upper != Some(high) {
                output.push_str(&record(4, 0, &high.to_be_bytes()));
                upper = Some(high);
            }
            let count = 16.min(data.len() - offset).min(0x10000 - usize::from(low));
            output.push_str(&record(0, low, &data[offset..offset + count]));
            offset += count;
        }
    }
    output.push_str(&record(1, 0, &[]));
    Ok(output.into_bytes())
}

struct Runner<'a> {
    root: &'a Path,
    commands: Mutex<Vec<Value>>,
    environment: Vec<(String, String)>,
    progress: &'a (dyn Fn(&str) + Sync),
}
impl Runner<'_> {
    fn run(&self, exe: &Path, args: Vec<String>) -> Result<String, String> {
        {
            let mut commands = self.commands.lock().unwrap();
            let mut line = vec![text(exe)];
            line.extend(args.clone());
            commands.push(json!(line));
            write_json(&self.root.join("compile_commands.json"), &json!(*commands))?;
        }
        let result = process::run_with_env(
            exe,
            &args,
            self.root,
            Duration::from_secs(180),
            &self.environment,
        );
        let _guard = self.commands.lock().unwrap();
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("compiler.log"))
            .map_err(|e| e.to_string())?;
        writeln!(
            log,
            "{} {}\n{}",
            exe.display(),
            args.join(" "),
            match &result {
                Ok(v) | Err(v) => v,
            }
        )
        .map_err(|e| e.to_string())?;
        let output = match &result {
            Ok(output) | Err(output) => output.trim_end(),
        };
        if !output.is_empty() {
            (self.progress)(output);
        }
        result
    }
}
#[derive(Clone)]
struct Unit {
    source: PathBuf,
    stem: String,
    optimization: String,
}

pub fn compile(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    if crate::generator::foc::is_target(project) {
        return crate::compiler_foc::compile(workspace, assets, root, manifest, project, progress);
    }
    let library = crate::generator::Generator::with_assets(workspace, assets)
        .library_identity_for(project)?;
    if manifest["codeLibrary"]["sha256"] != library["sha256"] {
        return Err("C 代码库已改变，请重新生成源码后编译。".into());
    }
    if manifest["projectFingerprint"] != crate::model::configuration_fingerprint(project) {
        return Err("已保存的配置与生成源码不一致，请重新生成。".into());
    }
    if project["build"]["encryptFirmware"] == true {
        return Err("签名加密发布与设备 Bootloader 尚未接入。".into());
    }
    let selected = toolchains::resolve(workspace, project)?;
    if manifest["target"]["protocol"] != "abd-ethercat-v2" {
        return crate::module_compiler::compile(root, manifest, project, &selected, progress);
    }
    let driver = selected["driver"].as_str().unwrap_or("");
    let arm = driver == "armclang";
    let version = selected["version"].as_str().unwrap_or("");
    let parts: Vec<u32> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    if driver != "gcc"
        && !(arm && parts.first() == Some(&6) && parts.get(1).copied().unwrap_or(0) >= 22)
    {
        return Err("NEO 固件需要 GNU Arm GCC 或 Arm Compiler 6.22 及以上的 6.x。".into());
    }
    let spec = read_json(&root.join("build-manifest.json"))?;
    let deps = read_json(&root.join("target-dependencies.json"))?;
    if arm && spec["lto"] != false {
        return Err("原生 Arm 目标尚未验证 LTO 层级布局，请关闭 LTO。".into());
    }
    let cube = PathBuf::from(deps["cube"].as_str().ok_or("缺少 STM32Cube SDK 路径。")?);
    let compiler = PathBuf::from(selected["executable"].as_str().ok_or("编译器路径无效。")?);
    let target = root.join("target");
    let output = root.join("build");
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let temp = output.join("arm-temp");
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let runner = Runner {
        root,
        commands: Mutex::new(vec![]),
        environment: if arm {
            vec![
                ("TMP".into(), text(&temp)),
                ("TEMP".into(), text(&temp)),
                ("TMPDIR".into(), text(&temp)),
            ]
        } else {
            vec![]
        },
        progress,
    };
    let description = runner.run(&compiler, vec!["--version".into()])?;
    if arm && !description.contains(version) {
        return Err("Arm Compiler 安装版本发生变化。".into());
    }
    let mut tools = std::collections::HashMap::new();
    for stem in if arm {
        vec!["armasm", "armlink", "fromelf"]
    } else {
        vec!["arm-none-eabi-objcopy", "arm-none-eabi-size"]
    } {
        let executable = toolchains::sibling(&compiler, stem)
            .ok_or_else(|| format!("所选编译器安装缺少 {stem}。"))?;
        if arm
            && !runner
                .run(&executable, vec!["--vsn".into()])?
                .contains(version)
        {
            return Err(format!("Arm 配套工具版本不一致：{stem}"));
        }
        tools.insert(stem, executable);
    }
    let cmsis = cube.join("Drivers/CMSIS");
    let device = cmsis.join("Device/ST/STM32H7xx");
    let hal = cube.join("Drivers/STM32H7xx_HAL_Driver");
    let startup = if arm {
        let original =
            fs::read_to_string(device.join("Source/Templates/arm/startup_stm32h745xx.s"))
                .map_err(|e| e.to_string())?;
        let re = regex::Regex::new(r"(?m)^(Stack_Size\s+EQU\s+)0x[0-9a-fA-F]+\s*$").unwrap();
        if re.find_iter(&original).count() != 1 {
            return Err("无法设置 ST 启动代码的栈大小。".into());
        }
        let path = output.join("startup_stm32h745xx_arm.s");
        fs::write(&path, re.replace(&original, "${1}0x00002000").as_bytes())
            .map_err(|e| e.to_string())?;
        path
    } else {
        device.join("Source/Templates/gcc/startup_stm32h745xx.s")
    };
    let modules = spec["modules"].as_array().ok_or("生成模块列表无效。")?;
    let mut includes = vec![
        target.clone(),
        root.join("include"),
        root.join("vendor/ssc"),
        cmsis.join("Include"),
        device.join("Include"),
        hal.join("Inc"),
    ];
    for unit in modules {
        let source = root.join(unit["source"].as_str().ok_or("模块路径无效。")?);
        includes.push(source.parent().unwrap().into());
    }
    let mut images = vec![];
    let mut symbols = json!({});
    for core in ["cm7", "cm4"] {
        if arm && spec["coreConfigs"][core]["floatAbi"] != "hard" {
            return Err("NEO 双核固件要求 hard-float ABI。".into());
        }
        let mut units = Vec::new();
        for unit in modules.iter().filter(|u| u["core"] == core) {
            units.push(Unit {
                source: root.join(unit["source"].as_str().ok_or("模块源码无效。")?),
                stem: unit["moduleId"]
                    .as_str()
                    .ok_or("模块标识无效。")?
                    .replace('-', '_'.to_string().as_str()),
                optimization: unit["optimization"].as_str().unwrap_or("").into(),
            });
        }
        let optimization = spec["optimization"].as_str().unwrap_or("");
        if arm {
            units.push(Unit {
                source: target.join("arm_runtime.c"),
                stem: "hw_arm_runtime".into(),
                optimization: optimization.into(),
            });
        }
        for name in if core == "cm7" {
            vec!["main.c", "debug_trace.c", "identity.c", "storage.c"]
        } else {
            vec![
                "cm4.c",
                "ethercat_port.c",
                "ethercat_app.c",
                "ethercat_dictionary.c",
            ]
        } {
            units.push(Unit {
                source: target.join(name),
                stem: format!("app_{}", name.trim_end_matches(".c")),
                optimization: optimization.into(),
            });
        }
        let mut hal_names = vec![
            "hal",
            "hal_cortex",
            "hal_dma",
            "hal_gpio",
            "hal_rcc",
            "hal_rcc_ex",
            "hal_pwr",
            "hal_pwr_ex",
            "hal_flash",
            "hal_flash_ex",
        ];
        if core == "cm7" {
            for (file, stem) in [
                ("board.c", "hw_board_port"),
                ("encoder/rs485.c", "hw_encoder_rs485"),
                ("torque_sensor/rs485.c", "hw_torque_sensor_rs485"),
            ] {
                units.push(Unit {
                    source: target.join(file),
                    stem: stem.into(),
                    optimization: optimization.into(),
                });
            }
            units.push(Unit {
                source: device.join("Source/Templates/system_stm32h7xx.c"),
                stem: "hw_system".into(),
                optimization: "O2".into(),
            });
            hal_names.extend([
                "hal_dma_ex",
                "hal_adc",
                "hal_adc_ex",
                "hal_hrtim",
                "hal_uart",
                "hal_uart_ex",
                "hal_iwdg",
            ]);
        } else {
            let mut sources: Vec<_> = fs::read_dir(root.join("vendor/ssc"))
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|s| s == "c"))
                .collect();
            sources.sort();
            for source in sources {
                units.push(Unit {
                    stem: format!("ssc_{}", source.file_stem().unwrap().to_string_lossy()),
                    source,
                    optimization: "O2".into(),
                });
            }
            hal_names.extend(["hal_qspi", "hal_mdma"]);
        }
        for name in hal_names {
            units.push(Unit {
                source: hal.join(format!("Src/stm32h7xx_{name}.c")),
                stem: format!("hw_{name}"),
                optimization: "O2".into(),
            });
        }
        if !arm {
            units.push(Unit {
                source: startup.clone(),
                stem: "hw_startup".into(),
                optimization: "O2".into(),
            });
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
        let mut flags: Vec<String> = vec![
            format!("-mcpu={cpu}"),
            "-mthumb".into(),
            format!("-mfpu={fpu}"),
            "-mfloat-abi=hard".into(),
            "-DSTM32H745xx".into(),
            format!("-DCORE_{}", core.to_uppercase()),
            "-DNEO_KW_TARGET".into(),
            "-DUSE_HAL_DRIVER".into(),
            "-DHSE_VALUE=25000000U".into(),
            "-DUSER_VECT_TAB_ADDRESS".into(),
            "-DUSE_PWR_DIRECT_SMPS_SUPPLY".into(),
            if arm { "-g".into() } else { "-g3".into() },
            "-ffunction-sections".into(),
            "-fdata-sections".into(),
            "-fno-fast-math".into(),
            "-fno-common".into(),
        ];
        if arm {
            flags.extend([
                "--target=arm-arm-none-eabi".into(),
                "-std=c11".into(),
                "-fno-short-enums".into(),
            ]);
        } else if spec["lto"] == true {
            flags.push("-flto".into());
        }
        progress(&format!(
            "{core}: 使用 {driver} 编译 {} 个源码文件。",
            units.len()
        ));
        let build_unit = |unit: &Unit| -> Result<PathBuf, String> {
            if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&unit.optimization.as_str()) {
                return Err("优化等级无效。".into());
            }
            let obj = output.join(format!("{}_{core}.o", unit.stem));
            let mut args = flags.clone();
            args.push(format!("-{}", unit.optimization));
            if unit.source.starts_with(&target)
                || unit
                    .source
                    .components()
                    .any(|c| c.as_os_str() == "firmware")
            {
                args.extend(["-Wall".into(), "-Wextra".into(), "-Werror".into()]);
            }
            for inc in &includes {
                args.extend(["-I".into(), text(inc)]);
            }
            args.extend(["-c".into(), text(&unit.source), "-o".into(), text(&obj)]);
            let source = unit
                .source
                .strip_prefix(root)
                .or_else(|_| unit.source.strip_prefix(&cube))
                .unwrap_or(&unit.source);
            progress(&format!(
                "{core}: 编译 {} · {}",
                source.display(),
                unit.optimization
            ));
            runner.run(&compiler, args)?;
            Ok(obj)
        };
        let mut objects = Vec::new();
        for batch in units.chunks(4) {
            let results = std::thread::scope(|scope| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|unit| scope.spawn(|| build_unit(unit)))
                    .collect();
                handles
                    .into_iter()
                    .map(|h| {
                        h.join()
                            .map_err(|_| "编译线程异常。".to_string())
                            .and_then(|v| v)
                    })
                    .collect::<Vec<_>>()
            });
            for result in results {
                objects.push(result?);
            }
        }
        if arm {
            let obj = output.join(format!("hw_startup_{core}.o"));
            progress(&format!(
                "{core}: 汇编 {}",
                startup.file_name().unwrap_or_default().to_string_lossy()
            ));
            runner.run(
                &tools["armasm"],
                vec![
                    "--cpu".into(),
                    if core == "cm7" {
                        "Cortex-M7".into()
                    } else {
                        "Cortex-M4".into()
                    },
                    "--fpu".into(),
                    if core == "cm7" {
                        "FPv5_D16".into()
                    } else {
                        "FPv4-SP".into()
                    },
                    "--apcs=/hardfp".into(),
                    "-g".into(),
                    text(&startup),
                    "-o".into(),
                    text(&obj),
                ],
            )?;
            objects.push(obj);
        }
        let address = if core == "cm7" {
            0x08000000u32
        } else {
            0x08100000
        };
        let (ram, ram_size) = if core == "cm7" {
            (0x24000000u32, 512 * 1024u32)
        } else {
            (0x30000000, 256 * 1024)
        };
        let elf = output.join(format!("{core}.elf"));
        let binary = output.join(format!("{core}.bin"));
        progress(&format!(
            "{core}: 链接 {core}.elf · {} 个目标文件",
            objects.len()
        ));
        if arm {
            let mut args = vec![
                "--entry=Reset_Handler".into(),
                format!("--scatter={}", text(&target.join(format!("{core}.sct")))),
                "--map".into(),
                "--symbols".into(),
                "--info=sizes".into(),
                format!("--list={}", text(&output.join(format!("{core}.map")))),
                format!("--output={}", text(&elf)),
            ];
            if core == "cm7" {
                args.push("--keep=*(.build_identity)".into());
            }
            args.extend(objects.iter().map(|p| text(p)));
            runner.run(&tools["armlink"], args)?;
            runner.run(
                &tools["fromelf"],
                vec![
                    "--bincombined".into(),
                    format!("--output={}", text(&binary)),
                    text(&elf),
                ],
            )?;
        } else {
            let mut args = flags.clone();
            args.extend(objects.iter().map(|p| text(p)));
            args.extend([
                "-T".into(),
                text(&target.join(if core == "cm7" { "cm7.ld" } else { "link.ld" })),
                format!("-Wl,--defsym=FLASH_BASE={address:#x}"),
                "-Wl,--defsym=FLASH_LENGTH=524288".into(),
                format!("-Wl,--defsym=RAM_BASE={ram:#x}"),
                format!("-Wl,--defsym=RAM_LENGTH={ram_size}"),
                "-Wl,--gc-sections".into(),
                format!("-Wl,-Map={}", text(&output.join(format!("{core}.map")))),
                "--specs=nano.specs".into(),
                "--specs=nosys.specs".into(),
                "-Wl,--start-group".into(),
                "-lc".into(),
                "-lm".into(),
                "-Wl,--end-group".into(),
                "-o".into(),
                text(&elf),
            ]);
            runner.run(&compiler, args)?;
            runner.run(
                &tools["arm-none-eabi-objcopy"],
                vec!["-O".into(), "binary".into(), text(&elf), text(&binary)],
            )?;
        }
        let data = fs::read(&binary).map_err(|e| e.to_string())?;
        if data.len() < 8 || data.len() > if core == "cm7" { 0x60000 } else { 0x80000 } {
            return Err(format!("{core} 镜像超出 Flash 分区。"));
        }
        let stack = u32::from_le_bytes(data[..4].try_into().unwrap());
        let reset = u32::from_le_bytes(data[4..8].try_into().unwrap());
        if !(stack > ram
            && stack <= ram + ram_size
            && stack % 8 == 0
            && reset & 1 == 1
            && reset & !1 >= address
            && u64::from(reset & !1) < u64::from(address) + data.len() as u64)
        {
            return Err(format!("{core} 向量表无效。"));
        }
        let elf_data = fs::read(&elf).map_err(|e| e.to_string())?;
        let object = object::File::parse(&*elf_data).map_err(|e| e.to_string())?;
        if object.architecture() != object::Architecture::Arm
            || !object.is_little_endian()
            || object.is_64()
        {
            return Err("固件 ELF 目标无效。".into());
        }
        for symbol in object.symbols() {
            if !symbol.is_undefined()
                && let Ok(name) = symbol.name()
                && !name.is_empty()
                && !name.starts_with('$')
            {
                symbols[format!("{core}.{name}")] =
                    json!({"address":symbol.address(),"size":symbol.size()});
            }
        }
        images.push(json!({"core":core,"address":address,"bin":binary,"elf":elf,"bytes":data.len(),"stackPointer":stack,"resetVector":reset}));
        progress(&format!("{core}: 已链接 {} 字节。", data.len()));
    }
    let result = json!({"images":images,"symbols":symbols,"compiler":description.lines().next().unwrap_or(version)});
    write_json(&root.join("target-result.json"), &result)?;
    progress("生成双核 HEX，计算产物大小与 SHA-256。");
    finalize(root, manifest, &selected, &deps, &result)
}

fn artifact(path: &Path, kind: &str, extra: Value) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut v = json!({"kind":kind,"path":path,"size":bytes.len(),"sha256":sha256(&bytes)});
    if let Some(fields) = extra.as_object() {
        for (k, value) in fields {
            v[k] = value.clone();
        }
    }
    Ok(v)
}
fn finalize(
    root: &Path,
    manifest: &mut Value,
    selected: &Value,
    deps: &Value,
    result: &Value,
) -> Result<Value, String> {
    let mut artifacts = vec![];
    let mut images = vec![];
    for image in result["images"].as_array().ok_or("缺少双核产物。")? {
        let binary = Path::new(image["bin"].as_str().ok_or("缺少二进制产物。")?);
        let elf = Path::new(image["elf"].as_str().ok_or("缺少 ELF 产物。")?);
        artifacts.push(artifact(
            binary,
            "bin",
            json!({"core":image["core"],"loadAddress":image["address"]}),
        )?);
        artifacts.push(artifact(elf, "elf", json!({"core":image["core"]}))?);
        images.push((
            image["address"].as_u64().unwrap() as u32,
            fs::read(binary).map_err(|e| e.to_string())?,
        ));
    }
    fs::write(root.join("NEO_75H_KW.hex"), encode_hex(&images)?).map_err(|e| e.to_string())?;
    for (kind, name) in [
        ("hex", "NEO_75H_KW.hex"),
        ("xml", "NEO_75H_KW.xml"),
        ("sii", "NEO_75H_KW.sii"),
        ("json", "ethercat-protocol.json"),
        ("features", "firmware-features.json"),
    ] {
        artifacts.push(artifact(&root.join(name), kind, json!({}))?);
    }
    let address = |name: &str| {
        result["symbols"][format!("cm7.{name}")]["address"]
            .as_u64()
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("缺少调试符号 {name}"))
    };
    let telemetry = address("telemetry")?;
    let features: Value = serde_json::from_slice(
        &fs::read(root.join("firmware-features.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    manifest["firmwareFeatures"] = features.clone();
    manifest["operationPolicy"] = json!({"controlDeadlineUs":features["runtimePolicy"]["controlDeadlineUs"],"currentLimitA":features["runtimePolicy"]["currentLimitA"],"allowedModes":features["runtimePolicy"]["allowedModes"],"outputZeroEnabled":features["runtimePolicy"]["outputZeroEnabled"],"torqueZeroEnabled":features["runtimePolicy"]["torqueZeroEnabled"]});
    let diagnostic_symbol = |symbol: &str, enabled: bool, size: u64| -> Result<Value, String> {
        if !enabled {
            return Ok(Value::Null);
        }
        let at = address(symbol)?;
        if result["symbols"][format!("cm7.{symbol}")]["size"].as_u64() != Some(size) {
            return Err(format!("诊断符号 {symbol} ABI 长度不匹配。"));
        }
        Ok(json!({"address":at,"size":size}))
    };
    manifest["runtimeDiagnostics"] = json!({"version":2,
        "metrics":diagnostic_symbol("g_runtime_metrics",features["runtimePolicy"]["profilingEnabled"]==true,808)?,
        "controlIrq":diagnostic_symbol("g_control_irq_snapshot",features["runtimePolicy"]["profilingEnabled"]==true,88)?,
        "events":diagnostic_symbol("g_runtime_events",features["runtimePolicy"]["eventLogEnabled"]==true,3128)?});
    let feedback = 0x38000000u64 + 92;
    let channels: Vec<_> = [
        ("母线电压", 40),
        ("电机角度", 28),
        ("电机速度", 32),
        ("输出轴速度 RPM", 36),
        ("输出轴角度", 100),
        ("KW 力矩", 104),
    ]
    .iter()
    .map(|(name, offset)| json!({"name":name,"address":telemetry+offset,"type":"f32"}))
    .collect();
    let operation_channels: Vec<_> = [
        ("joint.positionRad", 24),
        ("joint.speedRadS", 28),
        ("joint.currentA", 32),
        ("joint.electromagneticTorqueNm", 36),
        ("joint.loadTorqueNm", 40),
    ]
    .iter()
    .map(|(id, offset)| json!({"id":id,"address":feedback+offset,"type":"f32"}))
    .collect();
    let updates = json!({"status":"built","profile":"NEO_75H_KW","artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"toolchain":result["compiler"],"toolchainId":selected["id"],
        "flashaddresses":{"cm7":0x08000000u32,"cm4":0x08100000u32},"identity":{"buildId":deps["buildId"],"mailboxAddress":0x2001ffc0u32,"imageAddress":address("g_fw_build_info")?,"resetHandler":result["images"][0]["resetVector"]},
        "operationJlink":{"version":2,"address":0x38000100u32,"size":172},"trace":{"controlAddress":address("g_debug_trace_ctrl")?,"dataAddress":address("g_debug_trace_data")?,"dataSize":65536,"sampleHz":20000,"scheduler":"application","timebase":"device-us","channels":channels,"operation":{"timestampAddress":feedback+12,"statusAddress":feedback,"channels":operation_channels}},"compiledAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),"unsupported":[],"hardwareVerified":false});
    for (k, v) in updates.as_object().unwrap() {
        manifest[k] = v.clone();
    }
    write_json(&root.join("manifest.json"), manifest)?;
    Ok(
        json!({"id":manifest["id"],"root":root,"status":"built","artifacts":artifacts,"manifest":manifest}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_preserves_bank_gap_and_boundary() {
        let bytes = encode_hex(&[(0xffff, vec![1, 2]), (0x08100000, vec![3])]).unwrap();
        let s = String::from_utf8(bytes).unwrap();
        assert!(s.contains(":01FFFF000100\r\n:020000040001F9\r\n:0100000002FD"));
        assert!(s.ends_with(":00000001FF\r\n"));
        assert!(encode_hex(&[(1, vec![1, 2]), (2, vec![3])]).is_err());
    }
}
