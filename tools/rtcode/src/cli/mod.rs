#![allow(clippy::too_many_arguments)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use crate::{
    build_review, compiler, compiler_foc, driver_integration, driver_registration, flash_usage,
    generator, model, seal, toolchains,
};

pub fn schema() -> Value {
    json!({
        "tool": "rtcode",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "FOC configuration validator, C firmware code generator, and cross-compiler CLI",
        "globalFlags": [
            {"flag": "--root <dir>", "description": "Workspace root containing codebase/ (defaults to auto-detected workspace root)"},
            {"flag": "--json", "description": "Print pretty-formatted raw JSON on stdout instead of human-readable tables"},
            {"flag": "--compact", "description": "Print single-line JSON on stdout"},
            {"flag": "--no-color", "description": "Disable ANSI terminal colors in formatted output"},
            {"flag": "--output-file <path>", "description": "Write result to UTF-8 file (JSON when path ends in .json)"},
            {"flag": "--quiet", "description": "Suppress progress logs on stderr"}
        ],
        "commands": [
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": "Return machine-readable CLI schema and usage examples"
            },
            {
                "name": "catalog",
                "args": ["[summary|platforms|mcus|boards|actuators|modules]", "[--kind <kind>]", "[--id <id>]"],
                "description": "Inspect bundled hardware definitions and configuration module schemas"
            },
            {
                "name": "toolchains",
                "args": ["[--cached]", "[--project <file>]"],
                "description": "Discover or list cached ARM/RISC-V toolchains and check target compatibility"
            },
            {
                "name": "inspect",
                "args": ["--project <file>", "[--profile <id|name>]", "[--deployment <external-collab|full-direct|full-bootloader>]", "[--drivers <file>]", "[--set <path=json>...]", "[--strict]"],
                "description": "Validate project configuration, parameters, memory policy, and board capabilities"
            },
            {
                "name": "migrate",
                "args": ["--project <file>", "[--set <path=json>...]", "[--write <file>]"],
                "description": "Normalize and migrate project configuration to current schema"
            },
            {
                "name": "generate",
                "args": ["--project <file>", "[--output <dir>]", "[--drivers <file>]", "[--set <path=json>...]"],
                "description": "Generate standalone C firmware source tree and assembly reports"
            },
            {
                "name": "build",
                "args": ["--project <file>", "[--profile <id|name>]", "[--deployment <external-collab|full-direct|full-bootloader>]", "[--output <dir>]", "[--drivers <file>]", "[--compiler <gcc|armclang>]", "[--toolchain-id <id>]", "[--set <path=json>...]"],
                "description": "Generate C source tree and compile target MCU firmware (.hex/.bin/.elf)"
            },
            {
                "name": "bootloader",
                "aliases": ["bootloader-generate"],
                "args": ["--project <file>", "--output <dir>"],
                "description": "Generate bootloader source tree for the project MCU"
            },
            {
                "name": "profile",
                "args": ["--project <file>", "[--output <dir>]"],
                "description": "Emit declarative <project>.rtlink.json (rtlink-profile/v3) & <project>.rtscope.json (rtscope-profile/v1)"
            },
            {
                "name": "serve",
                "args": ["[--project <file>]", "[--port <port>]", "[--stdio]"],
                "description": "Run interactive JSON-RPC 2.0 domain data server for rtstudio"
            },
            {
                "name": "bundle",
                "args": ["--project <file>", "[--output <dir>]", "[--set <path=json>...]"],
                "description": "Export portable configuration bundle summary and pinout files"
            },
            {
                "name": "module-source",
                "args": ["--module <module-id>"],
                "description": "Inspect codebase source composition for a specific firmware module"
            },
            {
                "name": "driver-source",
                "args": ["--descriptor <file>"],
                "description": "Generate custom driver C parser source from descriptor JSON"
            },
            {
                "name": "driver-register",
                "args": ["--input <file>", "--document <file>"],
                "description": "Validate custom driver registration package against workspace rules"
            },
            {
                "name": "review-candidates",
                "args": ["--input <file>"],
                "description": "Validate build review optimization candidates"
            }
        ],
        "examples": [
            "rtcode catalog summary",
            "rtcode catalog modules --id app-control",
            "rtcode toolchains --project projects/NEO_75H_LD/NEO_75H_LD.json",
            "rtcode inspect --project projects/NEO_75H_LD/NEO_75H_LD.json",
            "rtcode build --project projects/NEO_75H_LD/NEO_75H_LD.json",
            "rtcode inspect --project projects/NEO_75H_LD/NEO_75H_LD.json --set instances.app-control.parameters.torqueLimitNm=60"
        ]
    })
}

fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

fn required_option(args: &[String], name: &str) -> Result<String, String> {
    find_option(args, name).ok_or_else(|| format!("缺少参数 {name}, 请补充后重试"))
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|item| item == name)
}

fn collect_options(args: &[String], name: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            if let Some(value) = args.get(index + 1) {
                values.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            values.push(value.to_owned());
        }
        index += 1;
    }
    values
}

fn resolve_root(args: &[String]) -> Result<PathBuf, String> {
    let candidate = match find_option(args, "--root") {
        Some(path) => PathBuf::from(path),
        None => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| crate::workspace_root());
            if cwd.join("codebase/library.json").is_file() {
                cwd
            } else {
                crate::workspace_root()
            }
        }
    };
    candidate.canonicalize().map_err(|error| error.to_string())
}

fn parse_override_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_owned()))
}

fn apply_override(document: &mut Value, assignment: &str) -> Result<(), String> {
    let (raw_path, raw_value) = assignment
        .split_once('=')
        .ok_or_else(|| format!("无效的 --set 表达式\"{assignment}\", 格式应为 path=value"))?;
    let path = raw_path.trim();
    if path.is_empty() {
        return Err("--set 路径不能为空".into());
    }
    let segments: Vec<String> = if let Some(stripped) = path.strip_prefix('/') {
        stripped
            .split('/')
            .map(|part| part.replace("~1", "/").replace("~0", "~"))
            .collect()
    } else {
        path.split('.').map(str::to_owned).collect()
    };
    let parsed = parse_override_value(raw_value.trim());
    let mut cursor = document;
    for (index, segment) in segments.iter().enumerate() {
        let last = index + 1 == segments.len();
        if cursor.is_array() {
            let position: usize = segment
                .parse()
                .map_err(|_| format!("数组下标\"{segment}\"无效(路径 {path})"))?;
            let array = cursor.as_array_mut().unwrap();
            if position >= array.len() {
                return Err(format!("数组下标 {position} 越界(路径 {path})"));
            }
            if last {
                array[position] = parsed;
                return Ok(());
            }
            cursor = &mut array[position];
        } else {
            if !cursor.is_object() {
                *cursor = json!({});
            }
            let object = cursor.as_object_mut().unwrap();
            if last {
                object.insert(segment.clone(), parsed);
                return Ok(());
            }
            cursor = object.entry(segment.clone()).or_insert_with(|| json!({}));
        }
    }
    Ok(())
}

fn is_v3_override_path(assignment: &str) -> bool {
    let raw_path = assignment.split_once('=').map(|(p, _)| p.trim()).unwrap_or("");
    for prefix in [
        "board.",
        "actuator.",
        "firmware.",
        "/board/",
        "/actuator/",
        "/firmware/",
    ] {
        if raw_path.starts_with(prefix) {
            return true;
        }
    }
    false
}

fn load_project_configuration(
    path: &Path,
    overrides: &[String],
) -> Result<(Vec<u8>, Value, bool), String> {
    let resolved = crate::paths::resolve_project_file(path);
    let bytes = std::fs::read(&resolved).map_err(|error| format!("read-project: {error}"))?;
    let parsed: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let wrapped = parsed.get("configuration").is_some_and(Value::is_object);
    let mut configuration = if wrapped {
        parsed["configuration"].clone()
    } else {
        parsed
    };
    if crate::project_v3::is_v3(&configuration) {
        let mut remaining = Vec::new();
        for assignment in overrides {
            if is_v3_override_path(assignment) {
                apply_override(&mut configuration, assignment)?;
            } else {
                remaining.push(assignment);
            }
        }
        configuration = crate::project_v3::expand_v3_to_internal(&configuration);
        for assignment in remaining {
            apply_override(&mut configuration, assignment)?;
        }
    } else {
        for assignment in overrides {
            apply_override(&mut configuration, assignment)?;
        }
    }
    Ok((bytes, configuration, wrapped))
}

fn parse_bundled(items: &[&str]) -> Vec<Value> {
    items
        .iter()
        .filter_map(|raw| serde_json::from_str::<Value>(raw).ok())
        .collect()
}

fn run_catalog(args: &[String]) -> Result<Value, String> {
    let positional = args
        .get(1)
        .filter(|item| !item.starts_with('-'))
        .map(String::as_str);
    let kind_opt = find_option(args, "--kind");
    let kind = kind_opt.as_deref().or(positional).unwrap_or("summary");
    let filter_id = find_option(args, "--id");
    let platforms = parse_bundled(crate::platforms::bundled::PLATFORMS);
    let mcus = parse_bundled(crate::platforms::bundled::MCUS);
    let boards = crate::configuration::load_presets("boards");
    let actuators = crate::configuration::load_presets("actuators");
    let catalog = crate::configuration::catalog();
    let modules = catalog["modules"].as_array().cloned().unwrap_or_default();

    let select_by_id = |items: Vec<Value>, key: &str| -> Result<Value, String> {
        if let Some(target) = &filter_id {
            items
                .into_iter()
                .find(|item| {
                    item[key].as_str() == Some(target.as_str())
                        || item["name"].as_str() == Some(target.as_str())
                        || item["model"].as_str() == Some(target.as_str())
                })
                .ok_or_else(|| format!("未找到标识为\"{target}\"的 {kind} 定义"))
        } else {
            Ok(Value::Array(items))
        }
    };

    match kind {
        "summary" => Ok(json!({
            "platforms": platforms.iter().map(|item| json!({
                "id": item["id"],
                "name": item["name"],
                "backend": item["backend"],
                "mcuPrefixes": item["mcuPrefixes"]
            })).collect::<Vec<_>>(),
            "mcus": mcus.iter().map(|item| json!({
                "mcu": item["mcu"],
                "prefix": item["prefix"],
                "architecture": item["architecture"],
                "vendor": item["vendor"]
            })).collect::<Vec<_>>(),
            "boards": boards.iter().map(|item| json!({
                "id": item["id"],
                "name": item["name"],
                "mcu": item["driver"]["mcu"],
                "vendor": item["driver"]["vendor"]
            })).collect::<Vec<_>>(),
            "actuators": actuators.iter().map(|item| {
                let asset = if item["asset"].is_object() { &item["asset"] } else { item };
                json!({
                    "id": asset["id"],
                    "name": asset["name"],
                    "gearRatio": asset["reducer"]["ratio"],
                    "peakCurrentA": asset["motor"]["peakCurrentA"]
                })
            }).collect::<Vec<_>>(),
            "modules": modules.iter().map(|item| json!({
                "id": item["id"],
                "title": crate::configuration::label(&item["title"]),
                "layer": item["layer"]
            })).collect::<Vec<_>>()
        })),
        "platforms" => select_by_id(platforms, "id"),
        "mcus" => select_by_id(mcus, "mcu"),
        "boards" => select_by_id(boards, "id"),
        "actuators" => {
            if let Some(target) = &filter_id {
                actuators
                    .into_iter()
                    .find(|item| {
                        let asset = if item["asset"].is_object() { &item["asset"] } else { item };
                        asset["id"].as_str() == Some(target.as_str())
                            || asset["name"].as_str() == Some(target.as_str())
                    })
                    .ok_or_else(|| format!("未找到标识为\"{target}\"的 actuators 定义"))
            } else {
                Ok(Value::Array(actuators))
            }
        }
        "modules" => select_by_id(modules, "id"),
        _ => Err(format!(
            "未知 catalog 类型\"{kind}\". 可选: summary, platforms, mcus, boards, actuators, modules"
        )),
    }
}

pub fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let action = args.first().map(String::as_str).unwrap_or("");
    if matches!(action, "" | "schema" | "help" | "--help" | "-h") {
        return Ok(schema());
    }
    if action == "--version" || action == "-V" || action == "version" {
        return Ok(json!({
            "tool": "rtcode",
            "version": env!("CARGO_PKG_VERSION")
        }));
    }
    if !matches!(
        action,
        "catalog"
            | "inspect"
            | "migrate"
            | "generate"
            | "build"
            | "toolchains"
            | "bootloader"
            | "bootloader-generate"
            | "profile"
            | "serve"
            | "bundle"
            | "review-candidates"
            | "driver-source"
            | "driver-register"
            | "module-source"
    ) {
        return Err(format!(
            "无法识别命令\"{action}\". 运行 `rtcode schema` 查看所有可用命令与参数"
        ));
    }

    if action == "catalog" {
        return run_catalog(args);
    }

    let root = resolve_root(args)?;

    if action == "serve" {
        let proj = find_option(args, "--project").map(PathBuf::from);
        if let Some(port_raw) = find_option(args, "--port") {
            let port: u16 = port_raw
                .parse()
                .map_err(|_| format!("无效端口号: {port_raw}"))?;
            return crate::serve::run_tcp(root, proj.as_deref(), port);
        }
        crate::serve::run_stdio(root, proj.as_deref())?;
        return Ok(json!({"status": "stopped"}));
    }

    if action == "review-candidates" {
        let bytes =
            std::fs::read(required_option(args, "--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("构建分析候选超过上限".into());
        }
        return build_review::validate(
            &serde_json::from_slice(&bytes).map_err(|error| error.to_string())?,
        );
    }

    if action == "toolchains" {
        let list = if has_flag(args, "--cached") {
            toolchains::cached(&root).unwrap_or(toolchains::discover(&root)?)
        } else {
            toolchains::refresh(&root)?
        };
        if let Some(project_path) = find_option(args, "--project") {
            let (_, mut configuration, _) =
                load_project_configuration(Path::new(&project_path), &[])?;
            crate::firmware_policy::initialize(&mut configuration);
            let view = crate::build_view(&configuration);
            let matched: Vec<Value> = list
                .iter()
                .map(|tool| {
                    let mut entry = tool.clone();
                    entry["matchesTarget"] = json!(toolchains::matches_target(tool, &view));
                    entry["firmwareReady"] = json!(toolchains::firmware_ready(tool));
                    entry
                })
                .collect();
            return Ok(json!({
                "target": view["target"],
                "toolchains": matched
            }));
        }
        return Ok(json!(list));
    }

    if action == "driver-source" {
        let bytes = std::fs::read(required_option(args, "--descriptor")?)
            .map_err(|error| error.to_string())?;
        if bytes.len() > 65536 {
            return Err("驱动描述符超过上限".into());
        }
        let descriptor: Value =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        return driver_integration::generate_source(&descriptor, "abd_driver_parse");
    }

    if action == "driver-register" {
        let bytes =
            std::fs::read(required_option(args, "--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("驱动注册输入超过上限".into());
        }
        let input: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let document = std::fs::read(required_option(args, "--document")?)
            .map_err(|error| error.to_string())?;
        let provenance = seal::rule_provenance(&root)?;
        let rules = provenance["rulesVersion"]
            .as_str()
            .ok_or("规则版本缺失")?;
        if input["rulesVersion"] != rules {
            return Err("驱动注册请求规则版本不匹配".into());
        }
        let generator = generator::Generator::with_assets(&root, &root);
        let inspection = generator.inspect(&input["project"]);
        if inspection["sourceReady"] != true {
            return Err(serde_json::to_string(&inspection).map_err(|error| error.to_string())?);
        }
        return driver_registration::validate(
            &input["project"],
            &input["package"],
            &input["document"],
            &document,
            rules,
        );
    }

    let generator = generator::Generator::with_assets(&root, &root);
    if action == "module-source" {
        return generator.module_source(&required_option(args, "--module")?);
    }

    let project_arg = required_option(args, "--project")?;
    let project_path = PathBuf::from(&project_arg);
    let overrides = collect_options(args, "--set");
    let (raw_bytes, mut configuration, wrapped) =
        load_project_configuration(&project_path, &overrides)?;
    if let Some(profile_query) = find_option(args, "--profile") {
        let profiles = crate::deployment::profiles(&configuration);
        let matched = profiles
            .iter()
            .find(|p| p.id == profile_query || p.name == profile_query)
            .map(|p| p.id.clone())
            .ok_or_else(|| format!("未找到部署方案\"{profile_query}\""))?;
        crate::deployment::activate_profile(&mut configuration, &matched)?;
    }
    if let Some(tpl) = find_option(args, "--deployment") {
        crate::deployment::apply_template(&mut configuration, &tpl)?;
    }

    if action == "bootloader" || action == "bootloader-generate" {
        let out_dir = find_option(args, "--output")
            .or_else(|| find_option(args, "--out"))
            .ok_or_else(|| "缺少参数 --output, 请补充后重试".to_owned())?;
        return crate::bootloader::generate(
            &configuration,
            &crate::paths::resolve_codebase(&root),
            &PathBuf::from(out_dir),
        );
    }

    if action == "migrate" {
        crate::configuration::migrate_module_ids(&mut configuration);
        crate::firmware_policy::initialize(&mut configuration);
        let target_doc = if has_flag(args, "--v2") {
            configuration.clone()
        } else {
            crate::project_v3::compact_to_v3(&configuration)
        };
        let output_value = if wrapped && has_flag(args, "--v2") {
            let mut outer: Value =
                serde_json::from_slice(&raw_bytes).map_err(|error| error.to_string())?;
            outer["configuration"] = target_doc;
            outer
        } else {
            target_doc
        };
        if let Some(write_path) = find_option(args, "--write") {
            let serialized =
                serde_json::to_vec_pretty(&output_value).map_err(|error| error.to_string())?;
            std::fs::write(&write_path, serialized).map_err(|error| error.to_string())?;
        }
        return Ok(json!({
            "status": "migrated",
            "schema": output_value.get("schema").cloned().unwrap_or_else(|| json!("v2")),
            "wrapped": wrapped,
            "fingerprint": model::configuration_fingerprint(&crate::build_view(&configuration)),
            "project": output_value
        }));
    }

    if action == "profile" {
        crate::firmware_policy::initialize(&mut configuration);
        let view = crate::build_view(&configuration);
        let profile = crate::rtlink_profile::build_rtlink_profile(&view, None);
        let scope_profile = crate::rtscope_profile::build_rtscope_profile(&view);
        if let Some(out_dir) = find_option(args, "--output") {
            let out_path = Path::new(&out_dir);
            let studio_written = crate::rtlink_profile::write_rtstudio_profile(out_path, &view)?;
            let (rtlink_written, rtscope_written) =
                crate::rtlink_profile::write_companion_profiles_and_notify(out_path, &view, None)?;
            return Ok(json!({
                "status": "emitted",
                "studioPath": studio_written,
                "path": rtlink_written,
                "scopePath": rtscope_written,
                "profile": profile,
                "scopeProfile": scope_profile
            }));
        }
        return Ok(profile);
    }

    if action == "bundle" {
        let parsed = crate::configuration::Configuration::parse(configuration)?;
        let project = crate::Project::from_configuration(parsed);
        let files = crate::configuration_bundle(&project)?;
        if let Some(output_dir) = find_option(args, "--output") {
            let dir = PathBuf::from(&output_dir);
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            for file in &files {
                std::fs::write(dir.join(file.name), file.contents.as_bytes())
                    .map_err(|error| error.to_string())?;
            }
        }
        return Ok(json!({
            "status": "bundled",
            "files": files.iter().map(|file| json!({
                "name": file.name,
                "bytes": file.contents.len(),
                "contents": file.contents
            })).collect::<Vec<_>>()
        }));
    }

    crate::firmware_policy::initialize(&mut configuration);
    let mut project = crate::build_view(&configuration);
    if let Some(compiler_family) = find_option(args, "--compiler") {
        project["build"]["compiler"] = Value::String(compiler_family);
        project["build"]["toolchainId"] = Value::String(String::new());
    }
    if let Some(toolchain_id) = find_option(args, "--toolchain-id") {
        project["build"]["toolchainId"] = Value::String(toolchain_id);
    }
    if action == "build" {
        crate::pipeline::sync_toolchain(&mut project, &root)?;
    }
    if project["build"]["firmwareTarget"] != "foc-v1" {
        return Err("rtcode only accepts foc-v1.".into());
    }

    let fingerprint = model::configuration_fingerprint(&project);
    let has_cli_mut = !overrides.is_empty()
        || find_option(args, "--profile").is_some()
        || find_option(args, "--deployment").is_some()
        || find_option(args, "--compiler").is_some()
        || find_option(args, "--toolchain-id").is_some();
    let serialized_input = if !has_cli_mut && !wrapped {
        raw_bytes
    } else {
        serde_json::to_vec(&project).map_err(|error| error.to_string())?
    };

    let driver_bytes = match find_option(args, "--drivers") {
        Some(path) => std::fs::read(path).map_err(|error| error.to_string())?,
        None => b"null".to_vec(),
    };
    if driver_bytes.len() > 8 * 1024 * 1024 {
        return Err("冻结驱动输入超过上限".into());
    }
    let driver_input: Value =
        serde_json::from_slice(&driver_bytes).map_err(|error| error.to_string())?;
    let provenance = seal::rule_provenance(&root)?;

    let mut inspection = generator.inspect(&project);

    let mut modules = match driver_integration::validate_input(
        &project,
        &driver_input,
        provenance["rulesVersion"].as_str().unwrap_or(""),
        &fingerprint,
    ) {
        Ok(modules) => modules,
        Err(error) => {
            if action != "inspect" {
                return Err(error);
            }
            let issue = json!({
                "level": "error",
                "code": "DRIVER_INTEGRATION",
                "message": error,
                "moduleId": "hw-drivers",
                "paramKey": "customDrivers",
                "path": "hw-drivers.customDrivers"
            });
            for key in ["issues", "sourceIssues"] {
                if !inspection[key].is_array() {
                    inspection[key] = json!([]);
                }
                inspection[key].as_array_mut().unwrap().push(issue.clone());
            }
            inspection["supported"] = false.into();
            inspection["sourceReady"] = false.into();
            inspection["firmwareReady"] = false.into();
            if let Some(unsupported) = inspection["unsupported"].as_array_mut() {
                unsupported.push(issue["message"].clone());
            }
            return Ok(inspection);
        }
    };
    inspection["driverModules"] = json!(
        modules
            .iter()
            .map(|module| module.record.clone())
            .collect::<Vec<_>>()
    );
    inspection["fingerprint"] = json!(fingerprint);
    if action == "inspect" {
        if has_flag(args, "--strict") {
            let issue_count = inspection["issues"].as_array().map_or(0, Vec::len)
                + inspection["parameters"]["issues"]
                    .as_array()
                    .map_or(0, Vec::len)
                + inspection["policy"]["issues"]
                    .as_array()
                    .map_or(0, Vec::len);
            if issue_count > 0 || inspection["supported"] != true {
                return Err(
                    serde_json::to_string(&inspection).map_err(|error| error.to_string())?
                );
            }
        }
        return Ok(inspection);
    }

    let generate_only = action == "generate";
    if inspection[if generate_only {
        "sourceReady"
    } else {
        "supported"
    }] != true
    {
        return Err(serde_json::to_string(&inspection).map_err(|error| error.to_string())?);
    }

    let quiet = has_flag(args, "--quiet");
    if !quiet {
        eprintln!("配置校验通过, 开始生成固件源码");
    }
    fn silent(_: &str) {}
    let report: &(dyn Fn(&str) + Send + Sync) = progress.unwrap_or(&silent);
    report("[源码 1/3] 校验工程配置");
    let output = match find_option(args, "--output") {
        Some(path) => PathBuf::from(path),
        None => {
            let name = project["name"].as_str().unwrap_or("untitled");
            crate::paths::project_output(name, Some(&project_path))
        }
    };
    std::fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    let generated = generator.generate(&output, &project)?;
    report("[源码 2/3] 生成固件源码");
    let build_root = Path::new(generated["root"].as_str().ok_or("Missing generated root")?);
    let mut manifest = generated["manifest"].clone();
    driver_integration::register(
        build_root,
        &mut manifest,
        &mut modules,
        &compiler::sha256(&driver_bytes),
    )?;
    report("[源码 3/3] 生成外设驱动配置");
    std::fs::write(
        build_root.join("build/reports/manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let driver_artifact = if modules.is_empty() {
        None
    } else {
        let path = output.join("driver-input.json");
        std::fs::write(&path, &driver_bytes).map_err(|error| error.to_string())?;
        Some(json!({
            "kind": "driver-input",
            "path": path,
            "size": driver_bytes.len(),
            "sha256": compiler::sha256(&driver_bytes)
        }))
    };
    if generate_only {
        let _ = crate::rtlink_profile::write_companion_profiles_and_notify(&output, &project, None);
        report("[封存] 打包固件与构建报告");
        return seal::seal(
            &root,
            &output,
            &serialized_input,
            &fingerprint,
            true,
            json!({
                "status": "generated",
                "manifest": manifest,
                "artifacts": driver_artifact.into_iter().collect::<Vec<_>>()
            }),
        );
    }
    if !quiet {
        eprintln!("固件源码生成完成, 开始编译固件");
    }
    let mut compiled =
        compiler_foc::compile(&root, &root, build_root, &mut manifest, &project, &|line| {
            if !quiet && progress.is_none() {
                eprintln!("{line}");
            }
            report(line);
        })?;
    if let Some(artifact) = driver_artifact {
        compiled["artifacts"].as_array_mut().unwrap().push(artifact);
    }
    if let Ok((prof_path, scope_path)) =
        crate::rtlink_profile::write_companion_profiles_and_notify(&output, &project, None)
    {
        if let Ok(prof_bytes) = std::fs::read(&prof_path) {
            compiled["artifacts"].as_array_mut().unwrap().push(json!({
                "kind": "rtlink-profile",
                "path": prof_path,
                "size": prof_bytes.len(),
                "sha256": compiler::sha256(&prof_bytes)
            }));
        }
        if let Ok(scope_bytes) = std::fs::read(&scope_path) {
            compiled["artifacts"].as_array_mut().unwrap().push(json!({
                "kind": "rtscope-profile",
                "path": scope_path,
                "size": scope_bytes.len(),
                "sha256": compiler::sha256(&scope_bytes)
            }));
        }
    }
    report("[封存] 打包固件与构建报告");
    let mut sealed = seal::seal(
        &root,
        &output,
        &serialized_input,
        &fingerprint,
        false,
        compiled,
    )?;
    if let Some(usage) = flash_usage(&sealed) {
        sealed["flashUsage"] = json!({
            "usedBytes": usage.used_bytes,
            "capacityBytes": usage.capacity_bytes,
            "regions": usage.regions.iter().map(|region| json!({
                "id": region.id,
                "usedBytes": region.used_bytes,
                "capacityBytes": region.capacity_bytes
            })).collect::<Vec<_>>()
        });
    }
    Ok(sealed)
}
