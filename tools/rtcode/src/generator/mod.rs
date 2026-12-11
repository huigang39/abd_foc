pub mod boards;
mod configuration_map;
pub mod contracts;
pub mod core_deployment;
mod documentation;
#[path = "drivers.rs"]
mod drivers_group;
pub mod ethercat;
pub mod flash;
pub mod foc;
pub mod library;
pub mod modules;
#[path = "neo.rs"]
mod neo_group;
#[path = "schedule.rs"]
mod schedule_group;
mod source;

pub use boards::{foc_board, hpm as hpm_board};
pub(crate) use boards::{generic as generic_board, stm32 as stm32_board};
pub use drivers_group::drivers;
pub(crate) use drivers_group::gate_driver;
pub use foc::{
    policy as foc_policy, torque as foc_torque, torque_control as foc_torque_control,
};
pub(crate) use foc::{flux as foc_flux, library as foc_library, sliding as foc_sliding};
pub use neo_group::{neo, neo_runtime};
pub use schedule_group::{schedule, timing};
pub use source::source_composition;
pub(crate) use source::{source_inventory, source_render};

use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn catalog() -> &'static Value {
    crate::runtime_configuration::catalog()
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
pub fn at<'a>(project: &'a Value, module: &str, key: &str) -> &'a Value {
    &project["instances"][module]["parameters"][key]
}
pub fn enabled(project: &Value, id: &str) -> bool {
    project["instances"][id]["enabled"] == true
}
pub fn issue(code: &str, message: &str, path: &str) -> Value {
    let module = if path.starts_with("design.moduleContracts.") {
        path.split('.').nth(2).unwrap_or("")
    } else if path == "target" {
        "hw-platform"
    } else {
        path.split('.').next().unwrap_or("")
    };
    let mut issue = json!({"code":code,"id":format!("generator-{code}-{path}"),"level":"error","title":"构建条件未满足","message":message,"path":path});
    if array(&catalog()["modules"])
        .iter()
        .any(|item| item["id"] == module)
    {
        issue["moduleId"] = module.into();
    }
    issue
}
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let content = content.as_ref();
    let rendered;
    let final_bytes: &[u8] =
        if path.extension().is_some_and(|extension| extension == "h" || extension == "hpp") {
            let source = std::str::from_utf8(content).map_err(|e| e.to_string())?;
            rendered = source_render::header_spacing(source);
            rendered.as_bytes()
        } else {
            content
        };
    if path.is_file()
        && std::fs::read(path)
            .ok()
            .is_some_and(|existing| existing.as_slice() == final_bytes)
    {
        return Ok(());
    }
    std::fs::write(path, final_bytes).map_err(|e| format!("{}: {e}", path.display()))
}
pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
}
fn layer(module: &Value) -> &str {
    match text(&module["layer"]) {
        "hw" | "hardware" => "hardware",
        "algo" | "foc" | "algorithm" => "algorithm",
        "app" | "application" => "application",
        _ => "unknown",
    }
}
pub struct Generator {
    workspace: PathBuf,
    library_root: PathBuf,
    firmware_root: PathBuf,
}
impl Generator {
    pub fn new(workspace: impl AsRef<Path>) -> Self {
        let workspace = workspace.as_ref().to_path_buf();
        let assets = std::env::var_os("ABD_NATIVE_ASSETS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace.join("workbench/native"));
        Self::with_assets(workspace, assets)
    }
    pub fn with_assets(workspace: impl AsRef<Path>, assets: impl AsRef<Path>) -> Self {
        Self {
            workspace: workspace.as_ref().to_path_buf(),
            library_root: library::Library::locate(workspace.as_ref(), assets.as_ref()),
            firmware_root: foc::locate(workspace.as_ref(), assets.as_ref()),
        }
    }
    pub fn with_library(
        workspace: impl AsRef<Path>,
        assets: impl AsRef<Path>,
        library_root: impl AsRef<Path>,
    ) -> Self {
        Self {
            workspace: workspace.as_ref().to_path_buf(),
            library_root: library_root.as_ref().to_path_buf(),
            firmware_root: foc::locate(workspace.as_ref(), assets.as_ref()),
        }
    }
    pub fn library_identity(&self) -> Result<Value, String> {
        foc::library_identity(&self.firmware_root)
    }
    pub fn legacy_library_identity(&self) -> Result<Value, String> {
        Ok(library::Library::open(&self.library_root)?.identity)
    }
    pub fn library_identity_for(&self, project: &Value) -> Result<Value, String> {
        if foc::is_target(project) {
            self.library_identity()
        } else {
            self.legacy_library_identity()
        }
    }
    pub fn module_source(&self, id: &str) -> Result<Value, String> {
        foc::module_source(&self.firmware_root, id)
    }
    pub fn legacy_module_source(&self, id: &str) -> Result<Value, String> {
        let library = library::Library::open(&self.library_root)?;
        let module = array(&library.manifest["modules"])
            .iter()
            .find(|module| module["id"] == id)
            .ok_or("模块不存在")?;
        let path = module["primarySource"]
            .as_str()
            .ok_or("此模块尚无固件实现")?;
        Ok(
            json!({"filename":format!("{}.c",text(&module["name"])),"kind":"implementation-template","content":library.module_source(module)?,"layer":module["layer"],"libraryVersion":library.manifest["version"],"moduleVersion":module["version"],"path":path,"sources":module["sources"],"implemented":module["implemented"]}),
        )
    }
    pub fn inspect(&self, project: &Value) -> Value {
        if foc::is_target(project) {
            return foc::inspect(&self.firmware_root, project);
        }
        let migrated = crate::model::with_legacy_neo_irq_timing(project);
        let project = migrated.as_ref();
        let mut source = Vec::new();
        let mut applied = Vec::new();
        let mut parameters = json!({});
        let library = match library::Library::open(&self.library_root) {
            Ok(library) => library,
            Err(error) => {
                let problem = issue("library", &error, "library");
                return json!({"supported":false,"sourceReady":false,"sourceIssues":[problem],"integrationIssues":[],"issues":[problem],"unsupported":[error],"applied":[],"parameters":{},"template":"abd-modular-v1","notes":[]});
            }
        };
        for module in array(&catalog()["modules"]) {
            let id = text(&module["id"]);
            if enabled(project, id)
                && !array(&library.manifest["modules"])
                    .iter()
                    .any(|module| module["id"] == id)
            {
                source.push(issue("library-module", "代码库清单未提供已启用模块", id));
            }
        }
        if project["build"]["encryptFirmware"] == true {
            source.push(issue(
                "encryption-unsupported",
                "尚未接入服务器签名加密服务与设备 Bootloader, 不能生成明文固件冒充加密包",
                "build.encryptFirmware",
            ));
        }
        for mut error in crate::model_validation::validate_project(project)
            .into_iter()
            .filter(|error| error["level"] == "error")
        {
            error["code"] = "validation".into();
            if error.get("path").is_none() {
                error["path"] = error
                    .get("moduleId")
                    .or(error.get("paramKey"))
                    .cloned()
                    .unwrap_or_else(|| json!("project"));
            }
            source.push(error);
        }
        for module in array(&library.manifest["modules"]) {
            let id = text(&module["id"]);
            if !enabled(project, id) {
                continue;
            }
            if module["implemented"] != true {
                source.push(issue(
                    "implementation",
                    &format!("{}尚无新的模块实现", text(&module["title"])),
                    id,
                ));
                continue;
            }
            if let Err(error) = contracts::check_layout_against(project, module) {
                source.push(issue(
                    "contracts",
                    &error,
                    &format!("design.moduleContracts.{id}"),
                ));
            }
            if id == "hw-drivers"
                && let Err(error) = drivers::descriptors(project)
            {
                source.push(issue("driver-config", &error, id));
            }
            match modules::config(project, id).and_then(|_| modules::values(project, id)) {
                Ok(values) => {
                    for (key, value) in values.as_object().unwrap() {
                        parameters[format!("{id}.{key}")] = value.clone();
                    }
                }
                Err(error) => source.push(issue("implementation", &error, id)),
            }
            applied.push(json!({"path":id,"target":format!("firmware/{}/{}",layer(module),text(&module["name"])),"value":"独立模块源码与数据结构"}));
        }
        let levels = ["O0", "Og", "O1", "O2", "O3", "Os", "Oz"];
        if !levels.contains(&text(&project["build"]["optimization"])) {
            source.push(issue(
                "optimization",
                "请选择全局优化等级",
                "build.optimization",
            ));
        }
        if let Some(values) = project["build"]["moduleOptimizations"].as_object() {
            for (id, value) in values {
                if !array(&catalog()["modules"])
                    .iter()
                    .any(|module| module["id"] == *id && !module["name"].is_null())
                    || !levels.contains(&text(value))
                {
                    source.push(issue(
                        "module-optimization",
                        "模块优化等级无效",
                        &format!("build.moduleOptimizations.{id}"),
                    ));
                }
            }
        }
        let mut integration = if neo::is_target(project) {
            neo::inspect(project)
        } else {
            vec![
                issue(
                    "platform-port",
                    "MCU 启动, 时钟, 中断与 PCBA 外设适配尚未完成, 不能生成可烧录镜像",
                    "target",
                ),
                issue(
                    "runtime-assembly",
                    "模块调度, 输入输出交接及双核通信装配尚未完成",
                    "execution",
                ),
                issue(
                    "storage-port",
                    "校准, 参数, 日志存储适配尚未完成",
                    "memory",
                ),
            ]
        };
        if !neo::is_target(project) && enabled(project, "app-communication") {
            integration.push(issue(
                "transport-port",
                "总线适配与线协议尚未接入新运行结构",
                "app-communication",
            ));
        }
        let issues: Vec<_> = source.iter().chain(&integration).cloned().collect();
        json!({"supported":neo::is_target(project)&&issues.is_empty(),"sourceReady":source.is_empty(),"sourceIssues":source,"integrationIssues":integration,"issues":issues,"applied":applied,"unsupported":issues.iter().map(|issue|issue["message"].clone()).collect::<Vec<_>>(),"profile":project["name"],"template":"abd-modular-v1","codeLibrary":library.identity,"parameters":parameters,"notes":["源码由 ABD 三层 C 代码库, 工程配置和输入/输出/状态契约生成","NEO_75H_KW 使用原生双核板级装配, STM32Cube HAL 和通用 Beckhoff SSC 协议栈"]})
    }
    pub fn write_project(&self, root: &Path, project: &Value) -> Result<Vec<Value>, String> {
        if foc::is_target(project) {
            return foc::write_project(&self.firmware_root, root, project);
        }
        let migrated = crate::model::with_legacy_neo_irq_timing(project);
        let project = migrated.as_ref();
        let library = library::Library::open(&self.library_root)?;
        let mut files = Vec::new();
        let mut units = Vec::new();
        let mut contracts = Vec::new();
        for module in array(&library.manifest["modules"]) {
            let id = text(&module["id"]);
            if !enabled(project, id) {
                continue;
            }
            let name = text(&module["name"]);
            let base = text(&module["base"]);
            if name.is_empty() || module["implemented"] != true {
                return Err(format!("{id} 尚无模块实现"));
            }
            contracts::check_layout_against(project, module)?;
            let layer = layer(module);
            let folder = root.join("firmware").join(layer).join(name);
            let header_path = text(&module["headers"][0]);
            let header_source = library.read_text(header_path)?;
            let primary_source = library.module_source(module)?;
            for header in array(&module["headers"]).iter().skip(1) {
                let path = Path::new(text(header));
                write(
                    &folder.join(path.file_name().ok_or("C 库头文件路径无效")?),
                    library.read(text(header))?,
                )?;
            }
            let (mut header, source) = if id == "hw-drivers" {
                drivers::render_from_sources(project, header_source, primary_source)?
            } else {
                let mut source = primary_source;
                let config = modules::config(project, id)?;
                if module["config"].is_string() {
                    source.push_str(&format!(
                        "\nconst {base}Config {name}_config = {{{config}}};\n"
                    ));
                }
                (header_source, source)
            };
            if header.ends_with("#endif\n") {
                header.truncate(header.len() - 7);
                header.push_str(&format!(
                    "#define {}_RUNTIME_DEFAULT {}\n#endif\n",
                    name.to_uppercase(),
                    project["instances"][id]["runtimeEnabled"] == true
                ));
            }
            for (kind, content) in [("c", source), ("h", header)] {
                let path = folder.join(format!("{name}.{kind}"));
                write(&path, content)?;
                let parameter_count = array(&catalog()["modules"])
                    .iter()
                    .find(|module| module["id"] == id)
                    .map(|module| array(&module["params"]).len())
                    .unwrap_or(0);
                files.push(json!({"moduleId":id,"title":module["title"],"layer":layer,"core":project["execution"]["assignments"][id],"kind":kind,"path":path,"primary":true,"parameterCount":parameter_count,"libraryVersion":module["version"]}));
            }
            units.push(json!({"moduleId":id,"source":format!("firmware/{layer}/{name}/{name}.c"),"core":project["execution"]["assignments"][id],"optimization":project["build"]["moduleOptimizations"].get(id).unwrap_or(&project["build"]["optimization"])}));
            contracts.push(json!({"moduleId":id,"structures":contracts::structures(project,id)?}));
        }
        for header in array(&library.manifest["sharedHeaders"]) {
            let path = Path::new(text(header));
            write(
                &root
                    .join("include")
                    .join(path.file_name().ok_or("C 库公共头文件路径无效")?),
                library.read(text(header))?,
            )?;
        }
        write(
            &root.join("include/abd_sampling_config.h"),
            format!(
                "#ifndef ABD_SAMPLING_CONFIG_H\n#define ABD_SAMPLING_CONFIG_H\n#define ABD_ADC_OFFSET_SAMPLES {}u\n#endif\n",
                timing::adc_offset_samples(project)?
            ),
        )?;
        write(
            &root.join("include/abd_runtime_config.h"),
            if neo::is_target(project) {
                neo_runtime::render(project)?
            } else {
                format!(
                    "#ifndef ABD_RUNTIME_CONFIG_H\n#define ABD_RUNTIME_CONFIG_H\n#define ABD_RUNTIME_PROFILING_ENABLED {}\n#define ABD_RUNTIME_EVENT_LOG_ENABLED {}\n#define ABD_RUNTIME_EVENT_CAPACITY 64u\n#endif\n",
                    u8::from(at(project, "app-scheduler", "profilingEnabled") == true),
                    u8::from(at(project, "app-scheduler", "eventLogEnabled") == true),
                )
            },
        )?;
        write_json(
            &root.join("build/reports/code-library.json"),
            &library.identity,
        )?;
        let mapping = if text(&project["target"]["mcu"])
            .to_ascii_uppercase()
            .starts_with("STM32H745")
        {
            json!({"controller":"NVIC","priorityBits":4,"preemptionBits":4,"subpriorityBits":0,"levels":{"emergency":0,"realtime":3,"high":7,"normal":11,"background":15}})
        } else {
            Value::Null
        };
        let mut cores = json!({});
        if let Some(configs) = at(project, "hw-platform", "coreConfigs").as_object() {
            for (id, config) in configs {
                cores[id] = json!({"control":mapping["levels"][text(&config["controlIrqPriority"])],"communication":mapping["levels"][text(&config["communicationIrqPriority"])]});
            }
        }
        let scheduler=schedule::scheduler_tasks(project)?.iter().enumerate().map(|(index,task)|json!({"id":task["id"],"releaseBit":index,"periodUs":schedule::period_microseconds(task["frequencyHz"].as_f64().unwrap_or(0.0))})).collect::<Vec<_>>();
        write_json(
            &root.join("execution-plan.json"),
            &json!({"firmwareReady":false,"interruptPriorities":{"mapping":mapping,"cores":cores},"tasks":schedule::scheduled_tasks(project)?,"scheduler":{"moduleId":"app-scheduler","tasks":scheduler},"interfaces":project["design"]["layerInterfaces"]}),
        )?;
        write_json(
            &root.join("runtime-config.json"),
            &crate::model::runtime_configuration(project)?,
        )?;
        write_json(&root.join("module-contracts.json"), &json!(contracts))?;
        write_json(
            &root.join("build-manifest.json"),
            &json!({"schemaVersion":1,"artifactKind":"module-library","firmwareReady":false,"projectFingerprint":crate::model::configuration_fingerprint(project),"codeLibrary":library.identity,"mcu":project["target"]["mcu"],"modules":units,"coreConfigs":at(project,"hw-platform","coreConfigs"),"compiler":project["build"]["compiler"],"version":project["build"]["version"],"lto":project["build"]["lto"],"optimization":project["build"]["optimization"]}),
        )?;
        write(
            &root.join("README.txt"),
            "ABD-FOC 模块源码\n\n先阅读 CODE_STRUCTURE.md, 了解当前工程的模块功能与执行顺序\n由原生 Rust 生成器依据配置和模块实现生成. 各模块 .c/.h 的输入, 输出和状态对应 module-contracts.json\n请在 ABD-FOC 桌面工作台中选择已配置的 GCC 或 Arm 工具链进行编译. 编译器记录于 compile_commands.json 和 compile-result.json\n模块库不含 MCU 启动, 外设初始化及跨核交接, 不能作为可烧录固件. 完整镜像须通过平台装配检查\n",
        )?;
        files.push(documentation::legacy(root, project, &files)?);
        Ok(files)
    }
    pub fn generate(&self, output: &Path, project: &Value) -> Result<Value, String> {
        if foc::is_target(project) {
            return foc::generate(&self.firmware_root, output, project);
        }
        let migrated = crate::model::with_legacy_neo_irq_timing(project);
        let project = migrated.as_ref();
        let report = self.inspect(project);
        if report["sourceReady"] != true {
            return Err(array(&report["sourceIssues"])
                .iter()
                .map(|issue| text(&issue["message"]))
                .collect::<Vec<_>>()
                .join("\n"));
        }
        let id = Uuid::new_v4().to_string();
        let root = output.join(&id);
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let mut files = self.write_project(&root, project)?;
        let library_identity: Value = serde_json::from_slice(
            &std::fs::read(root.join("build/reports/code-library.json"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let mut manifest = json!({"id":id,"root":root,"status":"generated","createdAt":Utc::now().to_rfc3339_opts(SecondsFormat::Millis,true),"template":"abd-modular-v1","profile":project["name"],"mcu":project["target"]["mcu"],"projectFingerprint":crate::model::configuration_fingerprint(project),"artifactKind":"module-library","firmwareReady":false,"artifacts":[],"applied":report["applied"],"unsupported":array(&report["integrationIssues"]).iter().map(|issue|issue["message"].clone()).collect::<Vec<_>>(),"notes":report["notes"]});
        manifest["codeLibrary"] = library_identity;
        if neo::is_target(project) && report["supported"] == true {
            manifest["target"] = neo::prepare(
                &root,
                project,
                &self.workspace,
                &library::Library::open(&self.library_root)?,
            )?;
            for name in [
                "cm4.c",
                "ethercat_port.c",
                "ethercat_app.c",
                "ethercat_poll.h",
                "ethercat_dictionary.c",
                "ethercat_protocol.h",
                "ethercat_application.h",
                "ethercat_ssc_port.h",
            ] {
                files.push(json!({"moduleId":"app-communication","title":format!("EtherCAT {name}"),"layer":"app","core":"cm4","kind":if name.ends_with(".c"){"c"}else{"h"},"path":root.join("target").join(name),"primary":false}));
            }
        }
        manifest["generatedFiles"] = json!(files);
        write_json(&root.join("project.json"), project)?;
        write_json(&root.join("manifest.json"), &manifest)?;
        Ok(json!({"id":id,"root":root,"manifest":manifest}))
    }
}
