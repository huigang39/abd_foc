use crate::terminal::{tr,tr_format};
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

pub(crate) fn external(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(path) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{path}")
    } else {
        value.strip_prefix(r"\\?\").unwrap_or(&value).to_owned()
    }
}

pub(crate) fn arm_lto_level(optimization: &str) -> Result<&str, String> {
    match optimization {
        "Og" => Ok("O1"),
        "Os" | "Oz" => Ok("O2"),
        "O0" | "O1" | "O2" | "O3" => Ok(optimization),
        _ => Err(format!("不支持的 LTO 优化等级: {optimization}")),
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
        return Err("新固件源码与头文件必须使用生成目录内相对路径".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(root) {
        return Err("新固件构建路径越出生成目录".into());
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

pub fn platform_sdk(workspace: &Path, project: &Value) -> Result<String, String> {
    let platform =
        crate::platforms::for_project(project).ok_or("请先安装当前 MCU 的平台适配包")?;
    match platform.backend {
        crate::platforms::Backend::Stm32h7 => {
            cube_sdk(workspace).map(|p| p.display().to_string())
        }
        crate::platforms::Backend::Hpm5e => hpm_sdk(workspace).map(|p| p.display().to_string()),
        crate::platforms::Backend::Generic => {
            crate::compiler_generic::sdk(workspace, platform).map(|p| {
                p.map_or_else(
                    || "适配包已包含所需源文件".into(),
                    |p| p.display().to_string(),
                )
            })
        }
    }
}

pub fn hpm_sdk(workspace: &Path) -> Result<PathBuf, String> {
    crate::compiler_hpm::sdk(workspace)
}

fn check_cube_sdk_dir(candidate: &Path) -> Result<PathBuf, String> {
    let check_one = |dir: &Path| -> Result<PathBuf, String> {
        let dir = dir.canonicalize().map_err(|e| e.to_string())?;
        for file in [
            "Drivers/STM32H7xx_HAL_Driver/Inc/stm32h7xx_hal.h",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/gcc/startup_stm32h745xx.s",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/arm/startup_stm32h745xx.s",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/system_stm32h7xx.c",
            "Drivers/CMSIS/Include/core_cm7.h",
        ] {
            if !dir.join(file).is_file() {
                return Err(format!("STM32CubeH7 SDK 缺少 {file}"));
            }
        }
        Ok(dir)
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

pub fn validate_platform_sdk_dir(
    project: &Value,
    candidate: &Path,
) -> Result<(String, String, PathBuf), String> {
    let platform =
        crate::platforms::for_project(project).ok_or("请先在驱动板页面选择支持的 MCU")?;
    let validated = match platform.backend {
        crate::platforms::Backend::Stm32h7 => check_cube_sdk_dir(candidate)?,
        crate::platforms::Backend::Hpm5e => crate::compiler_hpm::validate_sdk_dir(candidate)?,
        crate::platforms::Backend::Generic => {
            crate::compiler_generic::validate_sdk_dir(platform, candidate)?
        }
    };
    Ok((platform.id.clone(), platform.name.clone(), validated))
}

pub fn cube_sdk(workspace: &Path) -> Result<PathBuf, String> {
    if let Some(configured) = crate::paths::configured_sdk("stm32h7") {
        return check_cube_sdk_dir(&configured);
    }
    let explicit = std::env::var_os("STM32CUBE_H7")
        .map(PathBuf::from)
        .or_else(|| {
            [
                workspace.join("runtime/sdks/stm32h7"),
                workspace.join(".tools/stm32h7-sdk"),
            ]
            .into_iter()
            .find(|path| path.is_dir())
        })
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
        .ok_or("未找到 STM32CubeH7 SDK, 请点击「导入平台 SDK」选择目录")?;
    check_cube_sdk_dir(&candidate)
}

pub(crate) fn ssc_sdk(workspace: &Path) -> Result<PathBuf, String> {
    std::env::var_os("ABD_SSC_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            [
                workspace.join("runtime/sdks/ethercat-ssc"),
                workspace.join(".workbench-local/dependencies/ssc-5.13"),
                workspace.join("../../FSA/neofsa/CM4/EthComm/EtherCAT/SSC/Src"),
            ]
            .into_iter()
            .find(|path| path.join("ecat_def.h").is_file())
        })
        .or_else(|| neofsa_root().map(|root| root.join("CM4/EthComm/EtherCAT/SSC/Src")))
        .filter(|path| path.join("ecat_def.h").is_file())
        .ok_or_else(|| "请设置 ABD_SSC_ROOT 为 EtherCAT SSC 源码目录".to_owned())?
        .canonicalize()
        .map_err(|e| format!("SSC 路径无效: {e}"))
}

pub(crate) struct Runner<'a> {
    pub(crate) root: &'a Path,
    pub(crate) commands: Mutex<Vec<Value>>,
    pub(crate) environment: Vec<(String, String)>,
    pub(crate) progress: &'a (dyn Fn(&str) + Sync),
}

impl Runner<'_> {
    pub(crate) fn record(&self, exe: &Path, args: &[String]) {
        let mut commands = self.commands.lock().unwrap();
        commands.push(json!({"executable":external(exe),"arguments":args}));
    }

    pub(crate) fn flush_commands(&self) -> Result<(), String> {
        let commands = self.commands.lock().unwrap();
        write(
            &self.root.join("build/reports/compile_commands.json"),
            &json!(*commands),
        )
    }

    pub(crate) fn run(&self, exe: &Path, args: Vec<String>) -> Result<String, String> {
        self.record(exe, &args);
        let result = process::run_with_env(
            exe,
            &args,
            self.root,
            Duration::from_secs(180),
            &self.environment,
        );
        if result.is_err() {
            let _ = self.flush_commands();
        }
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
    layer: &'static str,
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
        return Err("当前配置尚未通过新最小FOC板级装配校验".into());
    }
    if report["codeLibrary"] != manifest["codeLibrary"]
        || manifest["projectFingerprint"] != crate::model::configuration_fingerprint(project)
    {
        return Err("当前工程或新代码库已改变, 请重新生成后编译".into());
    }
    if project["build"]["encryptFirmware"] == true {
        return Err("新固件尚未接入加密Bootloader".into());
    }
    let spec = read(&root.join("build/reports/build-manifest.json"))?;
    let packages = crate::layer_packages::load(project)?;
    if !packages.is_empty()
        && crate::platforms::for_project(project)
            .is_none_or(|p| p.backend != crate::platforms::Backend::Stm32h7)
    {
        return Err("当前分层编译包仅适用于 STM32H745, 请为此平台选择源代码编译".into());
    }
    let flash_layout = crate::generator::flash::resolve(project)?;
    let boot_config = crate::bootloader::resolve(project)?;
    let dep_spec = crate::deployment::inspect(project);
    let cm4_external = dep_spec.is_core_external("cm4");
    let ethercat = crate::generator::foc_policy::ethercat_enabled(project);
    let shared_memory = crate::generator::foc_policy::shared_memory_enabled(project);
    let deployment = crate::generator::core_deployment::CoreDeployment::for_project(project)?;
    let application_core = deployment.as_ref().map_or("cm7", |plan| {
        crate::generator::core_deployment::CoreDeployment::name(plan.application)
    });
    let mailbox_address = if shared_memory {
        0x38007100u32
    } else {
        0x38000100u32
    };
    let communication_core = crate::generator::foc_policy::ethercat_core(project);
    if spec["projectFingerprint"] != manifest["projectFingerprint"]
        || spec["codeLibrary"] != manifest["codeLibrary"]
        || spec["adapter"]["ready"] != true
    {
        return Err("新固件构建清单与当前工程不一致".into());
    }
    if crate::generator::hpm_board::is_target(project) {
        return crate::compiler_hpm::compile(
            workspace, &root, manifest, project, &spec, &report, progress,
        );
    }
    if let Some(platform) = crate::platforms::for_project(project)
        && platform.backend == crate::platforms::Backend::Generic
    {
        return crate::compiler_generic::compile(
            workspace, &root, manifest, project, &spec, platform, progress,
        );
    }
    let selected = toolchains::resolve(workspace, project)?;
    let driver = text(&selected["driver"]);
    let arm = driver == "armclang";
    let has_generated_drivers = !array(&spec["driverModules"]).is_empty();
    if has_generated_drivers && arm {
        return Err("已注册驱动模块目前只验证 GNU Arm GCC 的完整固件链接".into());
    }
    let version = text(&selected["version"]);
    let parts: Vec<_> = version
        .split('.')
        .filter_map(|v| v.parse::<u32>().ok())
        .collect();
    if driver != "gcc"
        && !(arm && parts.first() == Some(&6) && parts.get(1).copied().unwrap_or(0) >= 22)
    {
        return Err("新H745固件需GNU Arm GCC或Arm Compiler 6.22及以上6.x".into());
    }
    let lto = spec["lto"].as_bool().ok_or("必须明确设置 LTO 开关")?;
    if spec["lto"] != project["build"]["lto"] {
        return Err("LTO 配置与构建清单不一致".into());
    }
    if lto && selected["ltoSupported"] != true {
        return Err("所选工具链未提供 LTO 支持".into());
    }
    let layered = flash_layout.get("layers").is_some();
    let compiler = PathBuf::from(text(&selected["executable"]));

    let cube = cube_sdk(workspace)?;

    let cmsis = cube.join("Drivers/CMSIS");
    let device = cmsis.join("Device/ST/STM32H7xx");
    let hal = cube.join("Drivers/STM32H7xx_HAL_Driver");
    let output = root.join("build");
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    if lto && arm {
        for layer in ["hw", "algo", "app", "realtime"] {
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
            .map_err(|_| "生成文件不在当前构建目录内")?;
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
        Some(ssc_sdk(workspace)?)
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
        let mut bytes = include_bytes!("../generator/ethercat.rs").to_vec();
        bytes.extend(include_bytes!("../generator/schemas/ethercat_protocol.json"));
        for path in paths {
            bytes.extend(path.file_name().unwrap().to_string_lossy().as_bytes());
            bytes.extend(fs::read(path).map_err(|e| e.to_string())?);
        }
        identity_inputs["ethercatStack"] = json!(sha256(&bytes));
    }
    identity_inputs["layerPackages"] = json!(
        packages
            .iter()
            .map(|(layer, package)| (layer.clone(), package.document.clone()))
            .collect::<std::collections::BTreeMap<_, _>>()
    );
    let build_id = sha256(serde_json::to_vec(&identity_inputs).unwrap().as_slice());
    let identity_source = crate::layer_packages::write_identity(&root, &build_id)?;
    if let Some(ssc) = &ssc {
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
        includes.insert(root.join("firmware/application/communication/vendor/ssc"));
        includes.insert(root.join("firmware/application/communication/config"));
    }
    let layer_contract = crate::layer_packages::contract(
        &root,
        project,
        &selected,
        &cube,
        &[
            cmsis.join("Include"),
            device.join("Include"),
            hal.join("Inc"),
        ],
    )?;
    for (layer, package) in &packages {
        let mut cores: BTreeSet<String> = array(&spec["modules"])
            .iter()
            .filter(|unit| crate::layer_packages::module_layer(text(&unit["moduleId"])) == layer)
            .map(|unit| text(&unit["core"]).to_owned())
            .collect();
        if layer == "hw" {
            cores.extend(if shared_memory || cm4_external {
                vec!["cm7".into()]
            } else {
                vec!["cm7".into(), "cm4".into()]
            });
        }
        package.check(&layer_contract, &cores)?;
    }
    let archiver = PathBuf::from(text(
        &selected[if lto { "ltoArchiver" } else { "archiver" }],
    ));
    if !archiver.is_file() {
        return Err("所选编译器缺少分层归档工具".into());
    }
    let mut layer_archives = std::collections::BTreeMap::<String, Vec<Value>>::new();
    let runtime = contained(&root, "firmware/hardware/board/platform/stm32h7")?;
    let mut tools = std::collections::HashMap::new();
    for stem in if arm {
        vec!["armasm", "armlink", "fromelf"]
    } else {
        vec!["arm-none-eabi-objcopy"]
    } {
        let executable = toolchains::sibling(&compiler, stem)
            .ok_or_else(|| format!("编译工具安装缺少{stem}"))?;
        if arm
            && !runner
                .run(&executable, vec!["--vsn".into()])?
                .contains(version)
        {
            return Err(format!("Arm工具版本不一致: {stem}"));
        }
        tools.insert(stem, executable);
    }
    let startup = if arm {
        let original =
            fs::read_to_string(device.join("Source/Templates/arm/startup_stm32h745xx.s"))
                .map_err(|e| e.to_string())?;
        let stack = regex::Regex::new(r"(?m)^(Stack_Size\s+EQU\s+)0x[0-9a-fA-F]+\s*$").unwrap();
        if stack.find_iter(&original).count() != 1 {
            return Err("ST Arm启动模板缺少唯一Stack_Size定义".into());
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
    let cores: &[&str] = if shared_memory || cm4_external {
        &["cm7"]
    } else {
        &["cm7", "cm4"]
    };
    for (index, &core) in cores.iter().enumerate() {
        progress(&tr_format!("[Target {}/{}] {core}", "[目标 {}/{}] {core}", index + 1, cores.len()));
        let extension = if arm { "sct" } else { "ld" };
        let linker_script = contained(
            &root,
            &format!("firmware/hardware/board/platform/stm32h7/{core}.{extension}"),
        )?;
        let mut units = Vec::new();
        for unit in array(&spec["modules"]).iter().filter(|u| {
            u["core"] == core && (arm || !text(&u["source"]).ends_with("/arm_runtime.c"))
        }) {
            let layer = crate::layer_packages::module_layer(text(&unit["moduleId"]));
            let module = format!("{layer}_{}", text(&unit["moduleId"]).replace('-', "_"));
            units.push(Unit {
                source: contained(&root, text(&unit["source"]))?,
                name: format!(
                    "module_src_{module}_{}",
                    &sha256(text(&unit["source"]).as_bytes())[..12]
                ),
                optimization: text(&unit["optimization"]).into(),
                strict: true,
                layer,
            });
        }
        if ethercat && core == communication_core {
            for name in [
                "ecatslv", "ecatappl", "coeappl", "objdef", "sdoserv", "mailbox", "ecatcoe",
            ] {
                units.push(Unit {
                    source: root.join(format!(
                        "firmware/application/communication/vendor/ssc/{name}.c"
                    )),
                    name: format!("module_src_app_ssc_{name}"),
                    optimization: "O2".into(),
                    strict: false,
                    layer: "app",
                });
            }
            units.push(Unit {
                source: root
                    .join("firmware/application/communication/config/ethercat_dictionary.c"),
                name: "module_src_app_ethercat_dictionary".into(),
                optimization: "O2".into(),
                strict: false,
                layer: "",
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
                    layer: "hw",
                });
            }
        }
        if arm && core == "cm4" && deployment.is_none() {
            units.push(Unit {
                source: runtime.join("arm_runtime.c"),
                name: "arm_runtime".into(),
                optimization: text(&spec["optimization"]).into(),
                strict: true,
                layer: "hw",
            });
        }
        if units.is_empty() {
            return Err(format!("新固件缺少{core}入口源码"));
        }
        if core == "cm7"
            && deployment.is_none() {
                units.push(Unit {
                    source: device.join("Source/Templates/system_stm32h7xx.c"),
                    name: "cmsis_system".into(),
                    optimization: "O2".into(),
                    strict: false,
                    layer: "hw",
                });
            }
        if core == "cm7" || deployment.is_some() {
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
                    layer: "hw",
                });
            }
        }
        if !arm {
            units.push(Unit {
                source: startup.clone(),
                name: "cmsis_startup".into(),
                optimization: "O2".into(),
                strict: false,
                layer: "hw",
            });
        }

        if core == "cm7" || deployment.is_some() || ethercat {
            units.push(Unit {
                source: identity_source.clone(),
                name: "module_src_app_build_identity".into(),
                optimization: "O2".into(),
                strict: true,
                layer: "",
            });
        }
        let mut sources = BTreeSet::new();
        units.retain(|unit| sources.insert(unit.source.clone()));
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
            format!(
                "-DVECT_TAB_OFFSET=0x{:08X}U",
                flash_layout[core]["address"]
                    .as_u64()
                    .ok_or("缺少内核启动地址")?
                    - if core == "cm7" {
                        0x08000000
                    } else {
                        0x08100000
                    }
            ),
            "-g".into(),
            "-ffunction-sections".into(),
            "-fdata-sections".into(),
            "-fno-fast-math".into(),
            "-fno-math-errno".into(),
            "-fno-common".into(),
        ];
        if arm {
            flags.extend([
                "--target=arm-arm-none-eabi".into(),
                "-fno-short-enums".into(),
            ]);
        }
        let mut groups = std::collections::BTreeMap::<String, Vec<PathBuf>>::new();
        for (layer, package) in &packages {
            let objects = package.extract(&root, layer, core)?;
            if !objects.is_empty() {
                progress(&tr_format!("[{core}] Reuse prebuilt {layer} library ({} object files)", "[{core}] 复用 {layer} 预编译库 ({} 个目标文件)",
                    objects.len()
                ));
                groups.insert(layer.clone(), objects);
            }
        }
        units.retain(|unit| !packages.contains_key(unit.layer));
        let cache_dir = output.join("obj-cache");
        fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
        let file_cache = crate::incremental::FileHashCache::new();
        let compiler_key = format!("{}:{driver}:{version}", external(&compiler));
        let build_unit = |unit: &Unit| -> Result<(PathBuf, bool), String> {
            if !["O0", "Og", "O1", "O2", "O3", "Os", "Oz"].contains(&unit.optimization.as_str()) {
                return Err("新固件模块优化等级未明确选择".into());
            }
            let object = output.join(format!("{core}_{}.o", unit.name));
            let mut args = flags.clone();
            let mut extra_deps = Vec::new();
            args.push(format!("-{}", unit.optimization));
            if unit.source.extension().is_some_and(|v| v == "c") {
                args.push("-std=c11".into());
                if lto {
                    args.push(if arm { "-flto" } else { "-flto=auto" }.into());
                    if arm
                        && core == "cm7"
                        && (layered || crate::generator::flash::realtime_object(&unit.name))
                    {
                        let layer = if crate::generator::flash::realtime_object(&unit.name) {
                            "realtime"
                        } else if unit.name.contains("_algo_") {
                            "algo"
                        } else if unit.name.contains("_app_") {
                            "app"
                        } else {
                            "hw"
                        };
                        let include_header = output.join(format!("lto_{layer}.h"));
                        args.extend([
                            "-fno-inline-functions".into(),
                            "-include".into(),
                            external(&include_header),
                        ]);
                        extra_deps.push(include_header);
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
            let uses_depfile = unit
                .source
                .extension()
                .is_some_and(|v| v == "c" || v == "S");
            let (dep_path, sig_path) =
                crate::incremental::dep_and_sig_paths(&cache_dir, &format!("{core}_{}", unit.name));
            if crate::incremental::is_up_to_date(
                &file_cache,
                &object,
                uses_depfile.then_some(dep_path.as_path()),
                &sig_path,
                &compiler_key,
                &args,
                &unit.source,
                &extra_deps,
            ) {
                runner.record(&compiler, &args);
                return Ok((object, true));
            }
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
                &unit.source,
                &extra_deps,
            );
            Ok((object, false))
        };
        let total_units = units.len();
        progress(&super::progress::sources(core, 0, total_units));
        let mut objects = Vec::new();
        let mut built = 0usize;
        let mut reused = 0usize;
        let jobs = crate::incremental::parallel_jobs();
        for batch in units.chunks(jobs) {
            let results = std::thread::scope(|scope| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|u| scope.spawn(|| build_unit(u)))
                    .collect();
                handles
                    .into_iter()
                    .map(|h| {
                        h.join()
                            .map_err(|_| crate::terminal::tr("Compiler worker exited unexpectedly.","编译线程异常").to_owned())
                            .and_then(|r| r)
                    })
                    .collect::<Vec<_>>()
            });
            built += batch.len();
            progress(&super::progress::sources(core, built, total_units));
            for (unit, result) in batch.iter().zip(results) {
                let (object, was_cached) = result?;
                if was_cached {
                    reused += 1;
                }
                if unit.layer.is_empty() {
                    objects.push(object);
                } else {
                    groups.entry(unit.layer.into()).or_default().push(object);
                }
            }
        }
        if reused > 0 {
            let rebuilt = total_units.saturating_sub(reused);
            progress(&super::progress::incremental(core, total_units, rebuilt, reused));
        }
        if arm && !packages.contains_key("hw") {
            let object = output.join(format!("{core}_startup.o"));
            let asm_args = vec![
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
            ];
            let asm_key = format!("{}:{version}", external(&tools["armasm"]));
            let (_, sig_path) =
                crate::incremental::dep_and_sig_paths(&cache_dir, &format!("{core}_startup"));
            if crate::incremental::is_up_to_date(
                &file_cache,
                &object,
                None,
                &sig_path,
                &asm_key,
                &asm_args,
                &startup,
                &[],
            ) {
                runner.record(&tools["armasm"], &asm_args);
            } else {
                runner.run(&tools["armasm"], asm_args.clone())?;
                crate::incremental::save_signature(
                    &file_cache,
                    None,
                    &sig_path,
                    &asm_key,
                    &asm_args,
                    &startup,
                    &[],
                );
            }
            groups.entry("hw".into()).or_default().push(object);
        }
        for (layer, layer_objects) in groups {
            let archive = if let Some(package) = packages.get(&layer) {
                package.copy_archive(&root, &layer, core)?
            } else {
                crate::layer_packages::create_archive(
                    &runner,
                    &archiver,
                    arm,
                    &root,
                    &layer,
                    core,
                    &layer_objects,
                )?
            };
            layer_archives.entry(layer).or_default().push(archive);
            objects.extend(layer_objects);
        }
        if lto && !arm && core == "cm7" {
            let mut groups = std::collections::BTreeMap::<&str, Vec<PathBuf>>::new();
            for object in &objects {
                let name = object.file_name().unwrap().to_string_lossy();
                let layer = if crate::generator::flash::realtime_object(&name) {
                    "realtime"
                } else if name.contains("_algo_") {
                    "algo"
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
                    "-flto=auto".into(),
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
        let linker_script = if core == "cm7" {
            let source = fs::read_to_string(&linker_script).map_err(|e| e.to_string())?;
            let optimized =
                crate::generator::flash::realtime_linker(&source, arm, lto, layered, &objects)?;
            let path = output.join(format!("{core}_realtime.{extension}"));
            fs::write(&path, optimized).map_err(|e| e.to_string())?;
            path
        } else {
            linker_script
        };
        let elf = output.join(format!("{core}.elf"));
        let binary = output.join(format!("{core}.bin"));
        let link_sig = cache_dir.join(format!("{core}.link.sig"));
        progress(&super::progress::linking(core));
        if arm {
            let mut args = vec![
                "--entry=Reset_Handler".into(),
                format!("--scatter={}", external(&linker_script)),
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
            if crate::incremental::is_link_up_to_date(
                &file_cache,
                &elf,
                &binary,
                &link_sig,
                &compiler_key,
                &args,
                &linker_script,
                &objects,
            ) {
                runner.record(&tools["armlink"], &args);
            } else {
                runner.run(&tools["armlink"], args.clone())?;
                runner.run(
                    &tools["fromelf"],
                    vec![
                        "--bincombined".into(),
                        format!("--output={}", external(&binary)),
                        external(&elf),
                    ],
                )?;
                crate::incremental::save_link_signature(
                    &file_cache,
                    &link_sig,
                    &compiler_key,
                    &args,
                    &linker_script,
                    &objects,
                );
            }
        } else {
            let mut args = flags.clone();
            if lto {
                args.extend(["-flto=auto".into(), format!("-{}", text(&spec["optimization"]))]);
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
                external(&linker_script),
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
            if crate::incremental::is_link_up_to_date(
                &file_cache,
                &elf,
                &binary,
                &link_sig,
                &compiler_key,
                &args,
                &linker_script,
                &objects,
            ) {
                runner.record(&compiler, &args);
            } else {
                runner.run(&compiler, args.clone())?;
                runner.run(
                    &tools["arm-none-eabi-objcopy"],
                    vec![
                        "-O".into(),
                        "binary".into(),
                        external(&elf),
                        external(&binary),
                    ],
                )?;
                crate::incremental::save_link_signature(
                    &file_cache,
                    &link_sig,
                    &compiler_key,
                    &args,
                    &linker_script,
                    &objects,
                );
            }
        }
        let data = fs::read(&binary).map_err(|e| e.to_string())?;
        let address = flash_layout[core]["address"]
            .as_u64()
            .ok_or("缺少固件 Flash 地址")? as u32;
        let max_bytes = flash_layout[core]["maxBytes"]
            .as_u64()
            .ok_or("缺少固件 Flash 容量")? as usize;
        let (ram, ram_end) = if core == "cm7" {
            (0x20000000u32, 0x2001ffc0u32)
        } else if let Some(plan) = &deployment {
            (plan.cm4_ram, plan.cm4_ram + 131008)
        } else {
            (0x30000000, 0x30020000)
        };
        if data.len() < 8 || data.len() > max_bytes {
            return Err(format!(
                "{core} 镜像 {} 字节超出所选 Flash 扇区容量 {max_bytes} 字节",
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
            return Err(format!("{core}向量表栈或复位入口无效"));
        }
        let elf_bytes = fs::read(&elf).map_err(|e| e.to_string())?;
        let object = object::File::parse(&*elf_bytes).map_err(|e| e.to_string())?;
        if object.architecture() != object::Architecture::Arm
            || !object.is_little_endian()
            || object.is_64()
        {
            return Err("新固件ELF目标架构不正确".into());
        }
        if object.entry() & !1 != u64::from(reset & !1) {
            return Err(format!("{core} ELF entry与向量Reset_Handler不一致"));
        }
        if core == "cm7" && flash_layout.get("layers").is_some() {
            for (id, arm_name) in [("algo", "ER_ALGO"), ("app", "ER_APP")] {
                let section_name = if arm {
                    arm_name.to_owned()
                } else {
                    format!(".text_{id}")
                };
                let section = object
                    .section_by_name(&section_name)
                    .ok_or_else(|| format!("缺少 {id} 固件层代码区域"))?;
                let expected = flash_layout["layers"][id]["address"]
                    .as_u64()
                    .ok_or("缺少固件层地址")?;
                let capacity = flash_layout["layers"][id]["maxBytes"]
                    .as_u64()
                    .ok_or("缺少固件层容量")?;
                let bytes = section.data().map_err(|error| error.to_string())?;
                let offset = expected
                    .checked_sub(u64::from(address))
                    .ok_or("固件层地址早于镜像地址")? as usize;
                if section.address() != expected
                    || bytes.len() as u64 > capacity
                    || data.get(offset..offset + bytes.len()) != Some(bytes)
                {
                    return Err(format!("{id} 固件层的烧录内容与所选扇区地址不一致"));
                }
            }
        }
        if deployment.is_some() {
            let mut names = vec!["identity", "core_shared"];
            if core == application_core {
                names.extend(["host_mailbox", "parameter_mailbox"]);
            }
            crate::firmware_image::verify_uninitialized(&object, &names)?;
        } else if core == "cm7" {
            crate::firmware_image::verify_uninitialized(
                &object,
                &["identity", "host_mailbox", "parameter_mailbox"],
            )?;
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
        progress(&super::progress::linked(core, total_units, data.len()));
    }
    for (core, name, address, size) in [
        ("cm7", "identity", 0x2001ffc0u64, 64u64),
        (
            application_core,
            "host_mailbox",
            u64::from(mailbox_address),
            256u64,
        ),
        (
            application_core,
            "parameter_mailbox",
            if shared_memory {
                0x38007800
            } else {
                0x38000800
            },
            512u64,
        ),
    ] {
        let symbol = &symbols[format!("{core}.{name}")];
        if symbol["address"] != address || symbol["size"] != size {
            return Err(format!(
                "新固件{name}地址或ABI长度不匹配: 期望地址0x{address:08X}, 长度{size}字节, 实际地址{}, 长度{}字节",
                symbol["address"], symbol["size"]
            ));
        }
    }
    if let Some(plan) = &deployment {
        for core in ["cm7", "cm4"] {
            let shared = &symbols[format!("{core}.core_shared")];
            if shared["address"] != plan.shared_address || shared["size"] != 11404u32 {
                return Err(format!("{core} 共享控制区地址或 ABI 长度不匹配"));
            }
        }
        if symbols["cm4.identity"]["address"] != plan.cm4_ram + 131008
            || symbols["cm4.identity"]["size"] != 64
        {
            return Err("CM4 固件身份区地址或 ABI 长度不匹配".into());
        }
    }
    if symbols["cm7.memory_init"]["size"].as_u64().unwrap_or(0) == 0 {
        return Err("缺少 CM7 自动缓存与共享内存初始化入口".into());
    }
    manifest["memoryPolicy"] = spec["memoryPolicy"].clone();
    manifest["effectiveCoreConfigs"] = spec["coreConfigs"].clone();
    let result = json!({"images":images,"symbols":symbols,"buildId":build_id,"compiler":description.lines().next().unwrap_or(version)});
    if has_generated_drivers {
        let cm7 = array(&result["images"])
            .iter()
            .find(|image| image["core"] == "cm7")
            .ok_or("缺少 CM7 构建镜像")?;
        let elf = fs::read(text(&cm7["elf"])).map_err(|error| error.to_string())?;
        let bin = fs::read(text(&cm7["bin"])).map_err(|error| error.to_string())?;
        crate::driver_integration::verify_linked(manifest, &result["symbols"], &elf, &bin)?;
    }
    runner.flush_commands()?;
    write(&root.join("build/reports/target-result.json"), &result)?;
    let mut artifacts = Vec::new();
    for (layer, archives) in &layer_archives {
        artifacts.push(crate::layer_packages::write_package(
            &root,
            layer,
            &layer_contract,
            &manifest["codeLibrary"],
            archives,
            packages.get(layer),
        )?);
        for archive in archives {
            artifacts.push(json!({"kind":"layer-archive","layer":layer,"core":archive["core"],"path":root.join("build/layers").join(layer).join(text(&archive["file"])),"size":archive["bytes"],"sha256":archive["sha256"]}));
        }
    }
    let mut hex_images = Vec::new();
    if let Some(boot_cfg) = &boot_config {
        progress(tr("[bootloader] Generate and build bootloader", "[bootloader] 生成并编译自研引导程序"));
        let firmware_root = crate::generator::foc::locate(workspace, assets);
        let boot_dir = output.join("bootloader");
        fs::create_dir_all(&boot_dir).map_err(|e| e.to_string())?;
        let boot_meta = crate::bootloader::generate(project, &firmware_root, &boot_dir)?;
        let boot_includes = [
            boot_dir.clone(),
            boot_dir.join("platform"),
            cmsis.join("Include"),
            device.join("Include"),
            hal.join("Inc"),
        ];
        let targets = [
            ("loader", &boot_meta["platformStartup"]["coordinator"], true),
            ("parking", &boot_meta["platformStartup"]["parking"], false),
        ];
        for (target_name, info, is_loader) in targets {
            let b_core = text(&info["core"]);
            let b_addr = info["address"].as_u64().ok_or("缺少 Bootloader 分区地址")? as u32;
            let b_max = info["bytes"].as_u64().ok_or("缺少 Bootloader 分区大小")? as usize;
            let cpu = if b_core == "cm7" { "cortex-m7" } else { "cortex-m4" };
            let fpu = if b_core == "cm7" { "fpv5-d16" } else { "fpv4-sp-d16" };
            let mut b_flags = vec![
                format!("-mcpu={cpu}"),
                "-mthumb".into(),
                format!("-mfpu={fpu}"),
                "-mfloat-abi=hard".into(),
                "-DSTM32H745xx".into(),
                format!("-DCORE_{}", b_core.to_uppercase()),
                "-DUSE_HAL_DRIVER".into(),
                "-DHSE_VALUE=25000000U".into(),
                "-Os".into(),
                "-g".into(),
                "-ffunction-sections".into(),
                "-fdata-sections".into(),
                "-fno-common".into(),
            ];
            if arm {
                b_flags.extend([
                    "--target=arm-arm-none-eabi".into(),
                    "-fno-short-enums".into(),
                ]);
            }
            let mut b_sources = vec![
                "bootloader.c",
                "boot_hash.c",
                "boot_configuration.c",
                "boot_shared.c",
                "platform/boot_flash.c",
                "platform/boot_flash_io.c",
                "platform/boot_start.c",
                "platform/boot_start_io.c",
                "platform/boot_park.c",
                "platform/boot_reset.c",
            ];
            if is_loader {
                b_sources.extend(["boot_trial.c", "loader_entry.c"]);
            } else {
                b_sources.push("parking_entry.c");
            }
            if arm {
                b_sources.push("platform/arm_runtime.c");
            }
            let mut b_objs = Vec::new();
            for src_rel in b_sources {
                let src_path = boot_dir.join(src_rel);
                let obj_path = boot_dir.join(format!(
                    "{target_name}_{}.o",
                    src_rel.replace(['/', '.'], "_")
                ));
                let mut c_args = b_flags.clone();
                c_args.extend(["-std=c11".into(), "-Wall".into(), "-Wextra".into(), "-Werror".into()]);
                for inc in &boot_includes {
                    c_args.extend(["-I".into(), external(inc)]);
                }
                c_args.extend([
                    "-c".into(),
                    external(&src_path),
                    "-o".into(),
                    external(&obj_path),
                ]);
                runner.run(&compiler, c_args)?;
                b_objs.push(obj_path);
            }
            let b_elf = boot_dir.join(format!("boot_{target_name}.elf"));
            let b_bin = boot_dir.join(format!("boot_{target_name}.bin"));
            if arm {
                let sct = boot_dir.join(text(&info["ac6Linker"]));
                let mut l_args = vec![
                    "--entry=Reset_Handler".into(),
                    format!("--scatter={}", external(&sct)),
                    "--remove".into(),
                    format!("--output={}", external(&b_elf)),
                ];
                l_args.extend(b_objs.iter().map(|p| external(p)));
                runner.run(&tools["armlink"], l_args)?;
                runner.run(
                    &tools["fromelf"],
                    vec![
                        "--bincombined".into(),
                        format!("--output={}", external(&b_bin)),
                        external(&b_elf),
                    ],
                )?;
            } else {
                let ld = boot_dir.join(text(&info["gccLinker"]));
                let mut l_args = b_flags.clone();
                l_args.extend(b_objs.iter().map(|p| external(p)));
                l_args.extend([
                    "-T".into(),
                    external(&ld),
                    "-Wl,--gc-sections".into(),
                    "--specs=nano.specs".into(),
                    "--specs=nosys.specs".into(),
                    "-Wl,--start-group".into(),
                    "-lc".into(),
                    "-Wl,--end-group".into(),
                    "-o".into(),
                    external(&b_elf),
                ]);
                runner.run(&compiler, l_args)?;
                runner.run(
                    &tools["arm-none-eabi-objcopy"],
                    vec![
                        "-O".into(),
                        "binary".into(),
                        external(&b_elf),
                        external(&b_bin),
                    ],
                )?;
            }
            let b_bytes = fs::read(&b_bin).map_err(|e| e.to_string())?;
            if b_bytes.len() < 8 || b_bytes.len() > b_max {
                return Err(format!(
                    "Bootloader ({target_name}) 大小 {} 超出分区容量 {b_max}",
                    b_bytes.len()
                ));
            }
            artifacts.push(json!({
                "kind": "bootloader-bin",
                "core": b_core,
                "role": target_name,
                "path": b_bin,
                "size": b_bytes.len(),
                "sha256": sha256(&b_bytes),
                "loadAddress": b_addr
            }));
            hex_images.push((b_addr, b_bytes));
        }
        let _ = boot_cfg;
    }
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
    if let Some(boot_cfg) = &boot_config {
        let mut payloads = Vec::new();
        for image in array(&result["images"]) {
            let core_name = text(&image["core"]).to_owned();
            let bin_bytes = fs::read(Path::new(text(&image["bin"]))).map_err(|e| e.to_string())?;
            payloads.push((core_name, bin_bytes));
        }
        let refs: Vec<(&str, &[u8])> = payloads
            .iter()
            .map(|(c, b)| (c.as_str(), b.as_slice()))
            .collect();
        if let Ok(pkg) = crate::bootloader::package(boot_cfg, 1, &refs) {
            let ota_path = root.join("build/abd_firmware.ota.bin");
            fs::write(&ota_path, &pkg.bytes).map_err(|e| e.to_string())?;
            artifacts.push(json!({
                "kind": "ota-package",
                "path": ota_path,
                "size": pkg.bytes.len(),
                "sha256": sha256(&pkg.bytes)
            }));
        }
    }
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
    let mut updates = json!({"status":"built","profile":project["name"],"artifactKind":"firmware","firmwareReady":true,"artifacts":artifacts,"toolchain":result["compiler"],"toolchainId":selected["id"],"flashaddresses":{"cm7":0x08000000u32,"cm4":0x08100000u32},"images":result["images"],"identity":{"buildId":build_id,"mailboxAddress":0x2001ffc0u32,"imageAddress":0x08000000u32,"resetHandler":result["images"][0]["resetVector"]},"operationJlink":{"version":4,"address":mailbox_address,"size":256},"operationParameters":{"revision":2,"groups":if speed{63}else{51}},"operationPolicy":{"controlDeadlineUs":config["command_timeout_us"],"currentLimitA":config["current"]["current_limit_a"],"allowedModes":config["supported_modes"],"modeMaskSchema":"cst-csv-pd-pp-pv-pt-hm-csp-if-vf-asc","requiredSensorMask":if config["position_output_axis"]==true || (speed&&config["speed_output_axis"]==true){3}else{1},"outputZeroEnabled":config["output_zero_enabled"],"torqueZeroEnabled":config["torque"]["zero_enabled"],"encoderNonlinearityEnabled":config["encoder_calibration_enabled"],"speedFeedbackEnabled":speed,"dynamicPidEnabled":false,"electricalOffsetRecovery":true},"trace":{},"target":{"adapter":"stm32h745-neo","protocol":"min-foc-jlink-v4"},"compiledAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),"unsupported":[],"hardwareVerified":false});
    updates["externalFirmware"] = if dep_spec.boot == crate::deployment::BootMode::External || cm4_external {
        json!({
            "boot": dep_spec.boot.as_str(),
            "externalCores": dep_spec.cores.iter().filter(|c| c.ownership == crate::deployment::CoreOwnership::External).map(|c| &c.id).collect::<Vec<_>>(),
            "preserved": flash_layout.get("preserved").cloned().unwrap_or(Value::Null),
            "applicationAddress": flash_layout["cm7"]["address"]
        })
    } else {
        Value::Null
    };
    updates["flashaddresses"] = json!({});
    for image in array(&result["images"]) {
        updates["flashaddresses"][text(&image["core"])] = image["address"].clone();
    }
    let cm7_image = array(&result["images"])
        .iter()
        .find(|image| image["core"] == "cm7")
        .ok_or("缺少 CM7 镜像")?;
    updates["identity"]["imageAddress"] = cm7_image["address"].clone();
    updates["identity"]["resetHandler"] = cm7_image["resetVector"].clone();
    updates["operationTransports"] = json!({"jlink":true,"ethercat":ethercat || shared_memory,"sharedMemory":shared_memory,"exclusiveControl":true,"revision":1});
    updates["flashLayout"] = flash_layout;
    updates["firmwarePolicy"] = values["policy"].clone();
    if let Some(plan) = &deployment {
        let mut report = plan.report();
        report["artifactKind"] = json!("firmware");
        report["firmwareReady"] = json!(true);
        report["pending"] = json!(["hardware validation"]);
        report["buildId"] = json!(build_id);
        write(&root.join("build/reports/core-deployment.json"), &report)?;
        updates["coreDeployment"] = report;
    }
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
