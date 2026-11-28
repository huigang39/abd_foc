use crate::{
    compiler::{encode_hex, sha256},
    generator::{array, text},
    process, toolchains,
};
use object::{Object, ObjectSection, ObjectSymbol};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

fn external(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(path) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{path}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(&value).to_owned()
    }
}

fn arm_lto_level(optimization: &str) -> Result<&str, String> {
    match optimization {
        "Og" => Ok("O1"),
        "Os" | "Oz" => Ok("O2"),
        "O0" | "O1" | "O2" | "O3" => Ok(optimization),
        _ => Err(format!("不支持的 LTO 优化等级：{optimization}")),
    }
}
fn read(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| e.to_string())
}

fn write(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).map_err(|e| e.to_string())
}

fn contained(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty()
        || Path::new(relative)
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
    {
        return Err("新固件源码与头文件必须使用生成目录内相对路径。".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(root) {
        return Err("新固件构建路径越出生成目录。".into());
    }
    Ok(path)
}

fn neofsa_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let candidate = PathBuf::from(home).join("Downloads/neofsa");
    candidate
        .join("Drivers/STM32H7xx_HAL_Driver")
        .is_dir()
        .then_some(candidate)
}

pub fn hpm_sdk(workspace: &Path) -> Result<PathBuf, String> {
    crate::compiler_hpm::sdk(workspace)
}

pub fn cube_sdk() -> Result<PathBuf, String> {
    let explicit = std::env::var_os("STM32CUBE_H7")
        .map(PathBuf::from)
        .or_else(neofsa_root);
    let candidate = explicit
        .or_else(|| {
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
            let mut choices: Vec<_> =
                fs::read_dir(PathBuf::from(home).join("STM32Cube/Repository"))
                    .ok()?
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("STM32Cube_FW_H7_V"))
                    })
                    .collect();
            choices.sort();
            choices.pop()
        })
        .ok_or("请设置 STM32CUBE_H7 为已安装的 STM32CubeH7 SDK 目录。")?;
    for file in [
        "Drivers/STM32H7xx_HAL_Driver/Inc/stm32h7xx_hal.h",
        "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/gcc/startup_stm32h745xx.s",
        "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/system_stm32h7xx.c",
    ] {
        if !candidate.join(file).is_file() {
            return Err(format!("STM32CubeH7 SDK 缺少 {file}。"));
        }
    }
    candidate.canonicalize().map_err(|e| e.to_string())
}

pub(crate) struct Runner<'a> {
    pub(crate) root: &'a Path,
    pub(crate) commands: Mutex<Vec<Value>>,
    pub(crate) environment: Vec<(String, String)>,
    pub(crate) progress: &'a (dyn Fn(&str) + Sync),
}

impl Runner<'_> {
    pub(crate) fn run(&self, exe: &Path, args: Vec<String>) -> Result<String, String> {
        {
            let mut commands = self.commands.lock().unwrap();
            commands.push(json!({"executable":external(exe),"arguments":args}));
            write(
                &self.root.join("build/reports/compile_commands.json"),
                &json!(*commands),
            )?;
        }
        let result = process::run_with_env(
            exe,
            &args,
            self.root,
            Duration::from_secs(180),
            &self.environment,
        );
        let _lock = self.commands.lock().unwrap();
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("build/reports/compiler.log"))
            .map_err(|e| e.to_string())?;
        let output = match &result {
            Ok(value) | Err(value) => value,
        };
        writeln!(log, "{} {}\n{}", external(exe), args.join(" "), output)
            .map_err(|e| e.to_string())?;
        if !output.trim().is_empty() {
            (self.progress)(output.trim());
        }
        result
    }
}
#[derive(Clone)]
struct Unit {
    source: PathBuf,
    name: String,
    optimization: String,
    strict: bool,
}

pub fn compile(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let generator = crate::generator::Generator::with_assets(workspace, assets);
    let report = generator.inspect(project);
    if report["supported"] != true || manifest["template"] != "foc-v1" {
        return Err("当前配置尚未通过新最小FOC板级装配校验。".into());
    }
    if report["codeLibrary"] != manifest["codeLibrary"]
        || manifest["projectFingerprint"] != crate::model::configuration_fingerprint(project)
    {
        return Err("当前工程或新代码库已改变，请重新生成后编译。".into());
    }
    if project["build"]["encryptFirmware"] == true {
        return Err("新固件尚未接入加密Bootloader。".into());
    }
    let spec = read(&root.join("build/reports/build-manifest.json"))?;
    let flash_layout = crate::generator::flash::resolve(project)?;
    let ethercat = crate::generator::foc_policy::ethercat_enabled(project);
    if spec["projectFingerprint"] != manifest["projectFingerprint"]
        || spec["codeLibrary"] != manifest["codeLibrary"]
        || spec["adapter"]["ready"] != true
    {
        return Err("新固件构建清单与当前工程不一致。".into());
    }
    if crate::generator::hpm_board::is_target(project) {
        return crate::compiler_hpm::compile(
            workspace, &root, manifest, project, &spec, &report, progress,
        );
    }
    let selected = toolchains::resolve(workspace, project)?;
    let driver = text(&selected["driver"]);
    let arm = driver == "armclang";
    let has_generated_drivers = !array(&spec["driverModules"]).is_empty();
    if has_generated_drivers && arm {
        return Err("已注册驱动模块目前只验证 GNU Arm GCC 的完整固件链接。".into());
    }
    let version = text(&selected["version"]);
    let parts: Vec<_> = version
        .split('.')
        .filter_map(|v| v.parse::<u32>().ok())
        .collect();
    if driver != "gcc"
        && !(arm && parts.first() == Some(&6) && parts.get(1).copied().unwrap_or(0) >= 22)
    {
        return Err("新H745固件需GNU Arm GCC或Arm Compiler 6.22及以上6.x。".into());
    }
    let lto = spec["lto"].as_bool().ok_or("必须明确设置 LTO 开关。")?;
    if spec["lto"] != project["build"]["lto"] {
        return Err("LTO 配置与构建清单不一致。".into());
    }
    if lto && selected["ltoSupported"] != true {
        return Err("所选工具链未提供 LTO 支持。".into());
    }
    let layered = flash_layout.get("layers").is_some();
    let compiler = PathBuf::from(text(&selected["executable"]));

    let cube = cube_sdk()?;

    let cmsis = cube.join("Drivers/CMSIS");
    let device = cmsis.join("Device/ST/STM32H7xx");
    let hal = cube.join("Drivers/STM32H7xx_HAL_Driver");
    let output = root.join("build");
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    if lto && layered && arm {
        for layer in ["hardware", "foc", "app"] {
            fs::write(output.join(format!("lto_{layer}.h")),format!("#pragma clang section text=\".abd_{layer}_text\" rodata=\".abd_{layer}_rodata\"\n")).map_err(|e|e.to_string())?;
        }
    }
    let temp = output.join("tool-temp");
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let runner = Runner {
        root: &root,
        commands: Mutex::new(Vec::new()),
        environment: if arm {
            vec![
                ("TMP".into(), external(&temp)),
                ("TEMP".into(), external(&temp)),
                ("TMPDIR".into(), external(&temp)),
            ]
        } else {
            vec![]
        },
        progress,
    };
    let description = runner.run(&compiler, vec!["--version".into()])?;
    let mut generated = std::collections::BTreeMap::new();
    for file in array(&manifest["generatedFiles"]) {
        let path = PathBuf::from(text(&file["path"]))
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let relative = path
            .strip_prefix(&root)
            .map_err(|_| "生成文件不在当前构建目录内。")?;
        generated.insert(
            relative.to_string_lossy().replace('\\', "/"),
            sha256(&fs::read(&path).map_err(|e| e.to_string())?),
        );
    }
    let mut identity_inputs = json!({"configuration":manifest["projectFingerprint"],"library":manifest["codeLibrary"],"generatedSources":generated,"compiler":selected,"sdk":external(&cube),"schema":"foc-build-v2"});
    if has_generated_drivers {
        identity_inputs["driverModules"] = spec["driverModules"].clone();
        identity_inputs["driverInputSha256"] = manifest["driverInputSha256"].clone();
    }
    if arm {
        identity_inputs["startupStackBytes"] = json!(8192);
    }
    let ssc = if ethercat {
        Some(
            match std::env::var_os("ABD_SSC_ROOT")
                .map(PathBuf::from)
                .or_else(|| neofsa_root().map(|root| root.join("CM4/EthComm/EtherCAT/SSC/Src")))
            {
                Some(path) => path
                    .canonicalize()
                    .map_err(|e| format!("SSC canonicalize: {e}"))?,
                None => return Err("请设置 ABD_SSC_ROOT 为 EtherCAT SSC 源码目录。".into()),
            },
        )
    } else {
        None
    };
    if let Some(ssc) = &ssc {
        let mut paths = fs::read_dir(ssc)
            .map_err(|e| format!("SSC read_dir {ssc:?}: {e}"))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect::<Vec<_>>();
        paths.sort();
        let mut bytes = include_bytes!("generator/ethercat.rs").to_vec();
        bytes.extend(include_bytes!("generator/ethercat-protocol.json"));
        for path in paths {
            bytes.extend(path.file_name().unwrap().to_string_lossy().as_bytes());
            bytes.extend(fs::read(path).map_err(|e| e.to_string())?);
        }
        identity_inputs["ethercatStack"] = json!(sha256(&bytes));
    }
    let build_id = sha256(serde_json::to_vec(&identity_inputs).unwrap().as_slice());
    let build_bytes = (0..32)
        .map(|i| format!("0x{}", &build_id[i * 2..i * 2 + 2]))
        .collect::<Vec<_>>()
        .join(",");
    fs::write(root.join("firmware/include/build_identity.h"),format!("#ifndef BUILD_IDENTITY_H\n#define BUILD_IDENTITY_H\n#define BUILD_ID_BYTES {{{build_bytes}}}\n#endif\n")).map_err(|e|e.to_string())?;
    if let Some(ssc) = &ssc {
        fs::create_dir_all(root.join("firmware/target")).map_err(|e| e.to_string())?;
        crate::generator::ethercat::generate(&root, ssc, &build_id)?;
    }
    let mut includes = BTreeSet::from([
        root.join("include"),
        cmsis.join("Include"),
        device.join("Include"),
        hal.join("Inc"),
    ]);
    for path in array(&spec["includeDirs"]) {
        includes.insert(contained(&root, text(path))?);
    }
    if ethercat {
        includes.insert(root.join("firmware/vendor/ssc"));
        includes.insert(root.join("firmware/target"));
    }
    let target = contained(&root, "firmware/application/runtime")?;
    let mut tools = std::collections::HashMap::new();
    for stem in if arm {
        vec!["armasm", "armlink", "fromelf"]
    } else {
        vec!["arm-none-eabi-objcopy"]
    } {
        let executable = toolchains::sibling(&compiler, stem)
            .ok_or_else(|| format!("编译工具安装缺少{stem}。"))?;
        if arm
            && !runner
                .run(&executable, vec!["--vsn".into()])?
                .contains(version)
        {
            return Err(format!("Arm工具版本不一致：{stem}"));
        }
        tools.insert(stem, executable);
    }
    let startup = if arm {
        let original =
            fs::read_to_string(device.join("Source/Templates/arm/startup_stm32h745xx.s"))
                .map_err(|e| e.to_string())?;
        let stack = regex::Regex::new(r"(?m)^(Stack_Size\s+EQU\s+)0x[0-9a-fA-F]+\s*$").unwrap();
        if stack.find_iter(&original).count() != 1 {
            return Err("ST Arm启动模板缺少唯一Stack_Size定义。".into());
        }
        let patched = output.join("foc_startup_stm32h745xx.s");
        fs::write(
            &patched,
            stack.replace(&original, "${1}0x00002000").as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        patched
    } else {
        device.join("Source/Templates/gcc/startup_stm32h745xx.s")
    };
    let mut images = Vec::new();
    let mut symbols = json!({});
    for core in ["cm7", "cm4"] {
        let mut units = Vec::new();
        for (index, unit) in array(&spec["modules"])
            .iter()
            .filter(|u| {
                u["core"] == core && (arm || !text(&u["source"]).ends_with("/arm_runtime.c"))
            })
            .enumerate()
        {
            units.push(Unit {
                source: contained(&root, text(&unit["source"]))?,
                name: format!(
                    "module_{index}_{}",
                    text(&unit["moduleId"]).replace('-', "_")
                ),
                optimization: text(&unit["optimization"]).into(),
                strict: true,
            });
        }
        if ethercat && core == "cm4" {
            for name in [
                "ecatslv", "ecatappl", "coeappl", "objdef", "sdoserv", "mailbox", "ecatcoe",
            ] {
                units.push(Unit {
                    source: root.join(format!("firmware/vendor/ssc/{name}.c")),
                    name: format!("ssc_{name}"),
                    optimization: "O2".into(),
                    strict: false,
                });
            }
            units.push(Unit {
                source: root.join("firmware/target/ethercat_dictionary.c"),
                name: "ethercat_dictionary".into(),
                optimization: "O2".into(),
                strict: false,
            });
            for name in [
                "hal",
                "hal_cortex",
                "hal_rcc",
                "hal_rcc_ex",
                "hal_pwr",
                "hal_pwr_ex",
                "hal_gpio",
                "hal_dma",
                "hal_dma_ex",
                "hal_mdma",
                "hal_qspi",
            ] {
                units.push(Unit {
                    source: hal.join(format!("Src/stm32h7xx_{name}.c")),
                    name: name.into(),
                    optimization: "O2".into(),
                    strict: false,
                });
            }
        }
        if arm && core == "cm4" {
            units.push(Unit {
                source: target.join("arm_runtime.c"),
                name: "arm_runtime".into(),
                optimization: text(&spec["optimization"]).into(),
                strict: true,
            });
        }
        if units.is_empty() {
            return Err(format!("新固件缺少{core}入口源码。"));
        }
        if core == "cm7" {
            units.push(Unit {
                source: device.join("Source/Templates/system_stm32h7xx.c"),
                name: "cmsis_system".into(),
                optimization: "O2".into(),
                strict: false,
            });
            for name in [
                "hal",
                "hal_cortex",
                "hal_rcc",
                "hal_rcc_ex",
                "hal_pwr",
                "hal_pwr_ex",
                "hal_gpio",
                "hal_dma",
                "hal_dma_ex",
                "hal_adc",
                "hal_adc_ex",
                "hal_hrtim",
                "hal_tim",
                "hal_tim_ex",
                "hal_flash",
                "hal_flash_ex",
                "hal_iwdg",
            ] {
                units.push(Unit {
                    source: hal.join(format!("Src/stm32h7xx_{name}.c")),
                    name: name.into(),
                    optimization: "O2".into(),
                    strict: false,
                });
            }
        }
        if !arm {
            units.push(Unit {
                source: startup.clone(),
                name: "cmsis_startup".into(),
                optimization: "O2".into(),
                strict: false,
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
        let mut flags = vec![
            format!("-mcpu={cpu}"),
            "-mthumb".into(),
            format!("-mfpu={fpu}"),
            "-mfloat-abi=hard".into(),
            "-DSTM32H745xx".into(),
            format!("-DCORE_{}", core.to_uppercase()),
            "-DUSE_HAL_DRIVER".into(),
            "-DHSE_VALUE=25000000U".into(),
            "-DUSER_VECT_TAB_ADDRESS".into(),
            "-g".into(),
            "-ffunction-sections".into(),
            "-fdata-sections".into(),
            "-fno-fast-math".into(),
            "-fno-common".into(),
        ];
        if arm {
            flags.extend([
                "--target=arm-arm-none-eabi".into(),
                "-fno-short-enums".into(),
            ]);
        }
        let build_unit = |unit: &Unit| -> Result<PathBuf, String> {
            if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&unit.optimization.as_str()) {
                return Err("新固件模块优化等级未明确选择。".into());
            }
            let object = output.join(format!("{core}_{}.o", unit.name));
            let mut args = flags.clone();
            args.push(format!("-{}", unit.optimization));
            if unit.source.extension().is_some_and(|v| v == "c") {
                args.push("-std=c11".into());
                if lto {
                    args.push("-flto".into());
                    if arm && layered && core == "cm7" {
                        let layer = if unit.name.contains("_foc_") {
                            "foc"
                        } else if unit.name.contains("_app_") {
                            "app"
                        } else {
                            "hardware"
                        };
                        args.extend([
                            "-fno-inline-functions".into(),
                            "-include".into(),
                            external(&output.join(format!("lto_{layer}.h"))),
                        ]);
                    }
                }
            }
            if unit.strict {
                args.extend(["-Wall".into(), "-Wextra".into(), "-Werror".into()]);
            }
            for include in &includes {
                args.extend(["-I".into(), external(include)]);
            }
            args.extend([
                "-c".into(),
                external(&unit.source),
                "-o".into(),
                external(&object),
            ]);
            runner.run(&compiler, args)?;
            Ok(object)
        };
        progress(&format!(
            "新最小FOC {core}：编译{}个独立源码单元。",
            units.len()
        ));
        let total_units = units.len();
        progress(&format!(
            "[{core} 0/{total_units}] 准备编译 {total_units} 个源码单元"
        ));
        let mut objects = Vec::new();
        let mut built = 0usize;
        for batch in units.chunks(4) {
            let results = std::thread::scope(|scope| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|u| scope.spawn(|| build_unit(u)))
                    .collect();
                handles
                    .into_iter()
                    .map(|h| {
                        h.join()
                            .map_err(|_| "编译线程异常。".to_owned())
                            .and_then(|r| r)
                    })
                    .collect::<Vec<_>>()
            });
            built += batch.len();
            progress(&format!(
                "[{core} {built}/{total_units}] 已编译 {built}/{total_units} 个源码单元"
            ));
            for result in results {
                objects.push(result?);
            }
        }
        if arm {
            let object = output.join(format!("{core}_startup.o"));
            runner.run(
                &tools["armasm"],
                vec![
                    "--cpu".into(),
                    if core == "cm7" {
                        "Cortex-M7"
                    } else {
                        "Cortex-M4"
                    }
                    .into(),
                    "--fpu".into(),
                    if core == "cm7" { "FPv5_D16" } else { "FPv4-SP" }.into(),
                    "--apcs=/hardfp".into(),
                    "-g".into(),
                    external(&startup),
                    "-o".into(),
                    external(&object),
                ],
            )?;
            objects.push(object);
        }
        if lto && layered && !arm && core == "cm7" {
            let mut groups = std::collections::BTreeMap::<&str, Vec<PathBuf>>::new();
            for object in &objects {
                let name = object.file_name().unwrap().to_string_lossy();
                let layer = if name.contains("_foc_") {
                    "foc"
                } else if name.contains("_app_") {
                    "app"
                } else {
                    "hw"
                };
                groups.entry(layer).or_default().push(object.clone());
            }
            let mut linked = Vec::new();
            for (layer, inputs) in groups {
                let destination = output.join(format!("cm7_module_lto_{layer}_units.o"));
                let mut args = flags.clone();
                args.extend([
                    "-flto".into(),
                    "-flinker-output=nolto-rel".into(),
                    "-r".into(),
                    "-nostdlib".into(),
                    format!("-{}", text(&spec["optimization"])),
                ]);
                args.extend(inputs.iter().map(|p| external(p)));
                args.extend(["-o".into(), external(&destination)]);
                runner.run(&compiler, args)?;
                linked.push(destination);
            }
            objects = linked;
        }
        let elf = output.join(format!("{core}.elf"));
        let binary = output.join(format!("{core}.bin"));
        progress(&format!("[{core} 链接] 链接 {core} 镜像"));
        if arm {
            let mut args = vec![
                "--entry=Reset_Handler".into(),
                format!(
                    "--scatter={}",
                    external(&target.join(format!("{core}.sct")))
                ),
                "--map".into(),
                "--symbols".into(),
                "--info=sizes".into(),
                format!("--list={}", external(&output.join(format!("{core}.map")))),
                format!("--output={}", external(&elf)),
            ];
            if lto {
                args.extend([
                    "--lto".into(),
                    format!(
                        "--lto_level={}",
                        arm_lto_level(text(&spec["optimization"]))?
                    ),
                ]);
            }
            args.extend(objects.iter().map(|p| external(p)));
            runner.run(&tools["armlink"], args)?;
            runner.run(
                &tools["fromelf"],
                vec![
                    "--bincombined".into(),
                    format!("--output={}", external(&binary)),
                    external(&elf),
                ],
            )?;
        } else {
            let mut args = flags.clone();
            if lto {
                args.extend(["-flto".into(), format!("-{}", text(&spec["optimization"]))]);
            }
            args.extend(objects.iter().map(|p| external(p)));
            if core == "cm7" && has_generated_drivers {
                args.extend([
                    "-Wl,--undefined=abd_driver_registry".into(),
                    "-Wl,--undefined=abd_driver_registry_count".into(),
                    "-Wl,--undefined=abd_driver_dispatch".into(),
                ]);
            }
            args.extend([
                "-T".into(),
                external(&root.join(format!("firmware/hardware/platform/stm32h745/{core}.ld"))),
                "-Wl,--gc-sections".into(),
                format!("-Wl,-Map={}", external(&output.join(format!("{core}.map")))),
                "--specs=nano.specs".into(),
                "--specs=nosys.specs".into(),
                "-Wl,--start-group".into(),
                "-lc".into(),
                "-lm".into(),
                "-Wl,--end-group".into(),
                "-o".into(),
                external(&elf),
            ]);
            runner.run(&compiler, args)?;
            runner.run(
                &tools["arm-none-eabi-objcopy"],
                vec![
                    "-O".into(),
                    "binary".into(),
                    external(&elf),
                    external(&binary),
                ],
            )?;
        }
        let data = fs::read(&binary).map_err(|e| e.to_string())?;
        let address = flash_layout[core]["address"]
            .as_u64()
            .ok_or("缺少固件 Flash 地址。")? as u32;
        let max_bytes = flash_layout[core]["maxBytes"]
            .as_u64()
            .ok_or("缺少固件 Flash 容量。")? as usize;
        let (ram, ram_end) = if core == "cm7" {
            (0x20000000u32, 0x2001ffc0u32)
        } else {
            (0x30000000, 0x30020000)
        };
        if data.len() < 8 || data.len() > max_bytes {
            return Err(format!(
                "{core} 镜像 {} 字节超出所选 Flash 扇区容量 {max_bytes} 字节。",
                data.len()
            ));
        }
        let stack = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let reset = u32::from_le_bytes(data[4..8].try_into().unwrap());
        if stack <= ram
            || stack > ram_end
            || stack % 8 != 0
            || reset & 1 != 1
            || reset & !1 < address
            || u64::from(reset & !1) >= u64::from(address) + data.len() as u64
        {
            return Err(format!("{core}向量表栈或复位入口无效。"));
        }
        let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
        let object = object::File::parse(&*elf_bytes).map_err(|e| e.to_string())?;
        if object.architecture() != object::Architecture::Arm
            || !object.is_little_endian()
            || object.is_64()
        {
            return Err("新固件ELF目标架构不正确。".into());
        }
        if object.entry() & !1 != u64::from(reset & !1) {
            return Err(format!("{core} ELF entry与向量Reset_Handler不一致。"));
        }
        if core == "cm7" && flash_layout.get("layers").is_some() {
            for (id, arm_name) in [("foc", "ER_FOC"), ("app", "ER_APP")] {
                let section_name = if arm {
                    arm_name.to_owned()
                } else {
                    format!(".text_{id}")
                };
                let section = object
                    .section_by_name(&section_name)
                    .ok_or_else(|| format!("缺少 {id} 固件层代码区域。"))?;
                let expected = flash_layout["layers"][id]["address"]
                    .as_u64()
                    .ok_or("缺少固件层地址。")?;
                let capacity = flash_layout["layers"][id]["maxBytes"]
                    .as_u64()
                    .ok_or("缺少固件层容量。")?;
                let bytes = section.data().map_err(|error| error.to_string())?;
                let offset = expected
                    .checked_sub(u64::from(address))
                    .ok_or("固件层地址早于镜像地址。")? as usize;
                if section.address() != expected
                    || bytes.len() as u64 > capacity
                    || data.get(offset..offset + bytes.len()) != Some(bytes)
                {
                    return Err(format!("{id} 固件层的烧录内容与所选扇区地址不一致。"));
                }
            }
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
                    .ok_or("ELF program header truncated")?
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
        for section in object.sections() {
            if !matches!(section.flags(),object::SectionFlags::Elf{sh_flags} if sh_flags & 2 != 0) {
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
                if load >= u64::from(address)
                    && load + size <= u64::from(address) + max_bytes as u64
                {
                    flash_ranges.push(json!({"address":load,"bytes":size}));
                }
                break;
            }
        }
        images.push(json!({"core":core,"address":address,"bin":binary,"elf":elf,"bytes":data.len(),"flashRanges":flash_ranges,"stackPointer":stack,"resetVector":reset,"entry":object.entry()}));
        progress(&format!(
            "新最小FOC {core}：已链接并验证{}字节。",
            data.len()
        ));
    }
    for (name, address, size) in [
        ("identity", 0x2001ffc0u64, 64u64),
        ("host_mailbox", 0x38000100u64, 256u64),
    ] {
        let symbol = &symbols[format!("cm7.{name}")];
        if symbol["address"] != address || symbol["size"] != size {
            return Err(format!(
                "新固件{name}地址或ABI长度不匹配：期望地址0x{address:08X}、长度{size}字节，实际地址{}、长度{}字节。",
                symbol["address"], symbol["size"]
            ));
        }
    }
    if symbols["cm7.memory_init"]["size"].as_u64().unwrap_or(0) == 0 {
        return Err("缺少 CM7 自动缓存与共享内存初始化入口。".into());
    }
    manifest["memoryPolicy"] = spec["memoryPolicy"].clone();
    manifest["effectiveCoreConfigs"] = spec["coreConfigs"].clone();
    let result = json!({"images":images,"symbols":symbols,"buildId":build_id,"compiler":description.lines().next().unwrap_or(version)});
    if has_generated_drivers {
        let cm7 = array(&result["images"])
            .iter()
            .find(|image| image["core"] == "cm7")
            .ok_or("缺少 CM7 构建镜像。")?;
        let elf = fs::read(text(&cm7["elf"])).map_err(|error| error.to_string())?;
        let bin = fs::read(text(&cm7["bin"])).map_err(|error| error.to_string())?;
        crate::driver_integration::verify_linked(manifest, &result["symbols"], &elf, &bin)?;
    }
    write(&root.join("build/reports/target-result.json"), &result)?;
    let mut artifacts = Vec::new();
    let mut hex_images = Vec::new();
    for image in array(&result["images"]) {
        for kind in ["bin", "elf"] {
            let path = Path::new(text(&image[kind]));
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            artifacts.push(json!({"kind":kind,"core":image["core"],"path":path,"size":bytes.len(),"sha256":sha256(&bytes),"loadAddress":image["address"]}));
            if kind == "bin" {
                hex_images.push((image["address"].as_u64().unwrap() as u32, bytes));
            }
        }
    }
    let hex = encode_hex(&hex_images)?;
    let hex_path = root.join("build/foc.hex");
    fs::write(&hex_path, &hex).map_err(|e| e.to_string())?;
    artifacts.push(json!({"kind":"hex","path":hex_path,"size":hex.len(),"sha256":sha256(&hex)}));
    if has_generated_drivers {
        let path = root.join("build/reports/driver-integration.json");
        let report = json!({"format":"abd-driver-link-report/1","projectFingerprint":manifest["projectFingerprint"],"driverInputSha256":manifest["driverInputSha256"],"buildId":build_id,"modules":manifest["driverModules"],"boardTransportIntegrated":false,"hardwareVerified":false});
        let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
        fs::write(&path, &bytes).map_err(|error| error.to_string())?;
        artifacts.push(json!({"kind":"driver-integration","path":path,"size":bytes.len(),"sha256":sha256(&bytes)}));
    }
    let values = &report["parameters"];
    let speed = values["speedEnabled"] == true;
    let config = &values["config"];
    let mut updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"toolchain":result["compiler"],"toolchainId":selected["id"],"flashaddresses":{"cm7":0x08000000u32,"cm4":0x08100000u32},"images":result["images"],"identity":{"buildId":build_id,"mailboxAddress":0x2001ffc0u32,"imageAddress":0x08000000u32,"resetHandler":result["images"][0]["resetVector"]},"operationJlink":{"version":4,"address":0x38000100u32,"size":256},"operationParameters":{"revision":2,"groups":if speed{63}else{51}},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":if speed{35}else{33},"requiredSensorMask":if speed&&config["speed_output_axis"]==true{3}else{1},"outputZeroEnabled":false,"torqueZeroEnabled":false,"encoderNonlinearityEnabled":false,"speedFeedbackEnabled":speed,"dynamicPidEnabled":false,"electricalOffsetRecovery":true},"trace":{},"target":{"adapter":"stm32h745-neo","protocol":"min-foc-jlink-v4"},"compiledAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),"unsupported":[],"hardwareVerified":false});
    updates["operationTransports"] =
        json!({"jlink":true,"ethercat":ethercat,"exclusiveControl":true,"revision":1});
    updates["flashLayout"] = flash_layout;
    updates["firmwarePolicy"] = values["policy"].clone();
    if ethercat {
        let protocol = crate::generator::ethercat::protocol();
        updates["operationEthercat"] = json!({"revision":protocol["revision"],"rxBytes":protocol["rxBytes"],"txBytes":protocol["txBytes"],"synchronization":"SM2","singleSlave":true});
    }
    for (key, value) in updates.as_object().unwrap() {
        manifest[key] = value.clone();
    }
    write(&root.join("build/reports/manifest.json"), manifest)?;
    write(
        &root.join("build/reports/target-dependencies.json"),
        &json!({"cube":cube,"buildId":build_id,"identityInputs":identity_inputs,"adapter":"stm32h745-neo"}),
    )?;
    Ok(
        json!({"id":manifest["id"],"root":root,"status":"built","artifacts":artifacts,"manifest":manifest}),
    )
}

#[cfg(test)]
mod lto_tests {
    #[test]
    fn arm_linker_levels_cover_all_selectable_optimizations() {
        for (input, expected) in [
            ("O0", "O0"),
            ("Og", "O1"),
            ("O1", "O1"),
            ("O2", "O2"),
            ("O3", "O3"),
            ("Os", "O2"),
            ("Oz", "O2"),
        ] {
            assert_eq!(super::arm_lto_level(input).unwrap(), expected);
        }
        assert!(super::arm_lto_level("Ofast").is_err());
    }
}
