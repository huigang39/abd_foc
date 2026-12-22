#![allow(clippy::too_many_arguments)]

mod catalog;
pub(crate) mod contracts;
use crate::terminal::{tr, tr_format};
use catalog::run_catalog;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use crate::{build_review, driver_integration, driver_registration, generator, seal, toolchains};

mod schema;
pub use schema::schema;

fn apply_compiler_options(
    build: &mut Value,
    family: Option<&str>,
    id: Option<&str>,
) -> Result<(), String> {
    if let Some(compiler) = family {
        if !matches!(compiler, "gcc" | "armclang") {
            return Err(format!("未知编译器 {compiler}"));
        }
        if build["compiler"] != compiler {
            build["version"] = json!("");
        }
        build["compiler"] = json!(compiler);
        build["toolchainId"] = json!("");
    }
    if let Some(id) = id {
        if id.trim().is_empty() {
            return Err("工具链编号不能为空".into());
        }
        build["version"] = json!("");
        build["toolchainId"] = json!(id);
    }
    Ok(())
}

#[test]
fn changing_compiler_clears_only_the_obsolete_selection() {
    let mut build = json!({"compiler":"armclang","version":"6.22","toolchainId":"arm","lto":false});
    apply_compiler_options(&mut build, Some("gcc"), None).unwrap();
    assert_eq!(
        build,
        json!({"compiler":"gcc","version":"","toolchainId":"","lto":false})
    );
    build["version"] = json!("11");
    apply_compiler_options(&mut build, None, Some("another")).unwrap();
    assert_eq!(build["version"], "");
    assert_eq!(build["toolchainId"], "another");
    assert!(apply_compiler_options(&mut build, Some("invalid"), None).is_err());
}

use rt_shared::terminal::options::{collect_options, find_option, has_flag, required_option};

fn working_catalog_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    if !cwd
        .join("master/m2_rtcode/catalog/project_options.json")
        .is_file()
        && !(cwd.join("catalog/project_options.json").is_file()
            && !cwd.join("Cargo.toml").is_file())
    {
        return None;
    }
    if cwd.join(rt_shared::updates::ROOT_FILE).is_file()
        && rt_shared::updates::installed_base().is_some()
    {
        return None;
    }
    Some(cwd)
}

pub fn resolve_root(args: &[String]) -> Result<PathBuf, String> {
    let candidate = match find_option(args, "--root") {
        Some(path) => PathBuf::from(path),
        None => working_catalog_root().unwrap_or_else(crate::workspace_root),
    };
    candidate.canonicalize().map_err(|error| error.to_string())
}

fn parse_override_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_owned()))
}

fn apply_override(document: &mut Value, assignment: &str) -> Result<(), String> {
    let (raw_path, raw_value) = assignment.split_once('=').ok_or_else(|| {
        tr_format!(
            "Invalid --set expression \"{assignment}\". Expected path=value.",
            "无效的 --set 表达式\"{assignment}\", 格式应为 path=value"
        )
    })?;
    let path = raw_path.trim();
    if path.is_empty() {
        return Err(tr("--set requires a nonempty path", "--set 路径不能为空").into());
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
            let position: usize = segment.parse().map_err(|_| {
                tr_format!(
                    "Invalid array index \"{segment}\" in {path}",
                    "数组下标\"{segment}\"无效(路径 {path})"
                )
            })?;
            let array = cursor.as_array_mut().unwrap();
            if position >= array.len() {
                return Err(tr_format!(
                    "Array index {position} is out of range in {path}",
                    "数组下标 {position} 越界(路径 {path})"
                ));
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

fn is_v1_override_path(assignment: &str) -> bool {
    let raw_path = assignment
        .split_once('=')
        .map(|(p, _)| p.trim())
        .unwrap_or("");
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
) -> Result<(Vec<u8>, Value), String> {
    let bytes = std::fs::read(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            tr_format!(
                "Project file not found: {}",
                "找不到工程文件: {}",
                path.display()
            )
        } else {
            tr_format!(
                "Could not read project {} ({error})",
                "无法读取工程文件 {} ({error})",
                path.display()
            )
        }
    })?;
    let mut configuration: Value =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if crate::project_schema::is_v1(&configuration) {
        let mut remaining = Vec::new();
        for assignment in overrides {
            if is_v1_override_path(assignment) {
                apply_override(&mut configuration, assignment)?;
            } else {
                remaining.push(assignment);
            }
        }
        configuration = crate::project_schema::expand_project(&configuration);
        for assignment in remaining {
            apply_override(&mut configuration, assignment)?;
        }
    } else {
        return Err(tr("Select an RTCode project", "请选择 .rtcode.json 工程文件").into());
    }
    Ok((bytes, configuration))
}

pub fn run_command(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    if find_option(args, "--root").is_some() {
        crate::config::catalog::set_cli_root(&resolve_root(args)?);
    } else if let Some(cwd) = working_catalog_root() {
        crate::config::catalog::set_cli_root(&cwd);
    }
    run(args, progress)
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
            | "contracts"
            | "inspect"
            | "init"
            | "generate"
            | "build"
            | "toolchains"
            | "bootloader"
            | "profile"
            | "serve"
            | "bundle"
            | "review-candidates"
            | "driver-source"
            | "driver-register"
            | "module-source"
    ) {
        return Err(tr_format!(
            "Unknown command \"{action}\". Run rtcode --help to list commands.",
            "无法识别命令\"{action}\". 运行 `rtcode schema` 查看所有可用命令与参数"
        ));
    }

    if action == "catalog" {
        return run_catalog(args);
    }

    let root = resolve_root(args)?;

    if action == "contracts" {
        let project_cfg = if let Some(project_arg) = find_option(args, "--project") {
            let project_path = crate::paths::resolve_project_file(Path::new(&project_arg));
            let overrides = collect_options(args, "--set");
            let (_, cfg) = load_project_configuration(&project_path, &overrides)?;
            Some(cfg)
        } else {
            None
        };
        return contracts::export_contracts(&root, project_cfg.as_ref());
    }

    if action == "serve" {
        let proj = find_option(args, "--project").map(PathBuf::from);
        if let Some(port_raw) = find_option(args, "--port") {
            let port: u16 = port_raw.parse().map_err(|_| {
                tr_format!("Invalid port number {port_raw}", "无效端口号: {port_raw}")
            })?;
            return crate::service::run_tcp(root, proj.as_deref(), port);
        }
        crate::service::run_stdio(root, proj.as_deref())?;
        return Ok(json!({"status": "stopped"}));
    }

    if action == "review-candidates" {
        let bytes =
            std::fs::read(required_option(args, "--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(tr(
                "Build analysis input exceeds the size limit",
                "构建分析候选超过上限",
            )
            .into());
        }
        return build_review::validate(
            &serde_json::from_slice(&bytes).map_err(|error| error.to_string())?,
        );
    }

    if action == "toolchains" {
        let list = if has_flag(args, "--cached") {
            match toolchains::cached(&root) {
                Some(list) => list,
                None => toolchains::discover(&root)?,
            }
        } else {
            toolchains::refresh(&root)?
        };
        if let Some(project_path) = find_option(args, "--project") {
            let path = crate::paths::resolve_project_file(Path::new(&project_path));
            let (_, mut configuration) = load_project_configuration(&path, &[])?;
            crate::firmware_policy::initialize(&mut configuration);
            let view = crate::build_view(&configuration);
            return Ok(toolchains::project_report(&view, list));
        }
        return Ok(json!(list));
    }

    if action == "driver-source" {
        let bytes = std::fs::read(required_option(args, "--descriptor")?)
            .map_err(|error| error.to_string())?;
        if bytes.len() > 65536 {
            return Err(tr(
                "Driver descriptor exceeds the size limit",
                "驱动描述符超过上限",
            )
            .into());
        }
        let descriptor: Value =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        return driver_integration::generate_source(&descriptor, "driver_parse");
    }

    if action == "driver-register" {
        let bytes =
            std::fs::read(required_option(args, "--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(tr(
                "Driver registration exceeds the size limit",
                "驱动注册输入超过上限",
            )
            .into());
        }
        let input: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let document = std::fs::read(required_option(args, "--document")?)
            .map_err(|error| error.to_string())?;
        let provenance = seal::rule_provenance(&root)?;
        let rules = provenance["rulesVersion"]
            .as_str()
            .ok_or(tr("Missing rules version", "规则版本缺失"))?;
        if input["rulesVersion"] != rules {
            return Err(tr(
                "Driver registration rules version mismatch",
                "驱动注册请求规则版本不匹配",
            )
            .into());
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

    if action == "module-source" {
        let generator = generator::Generator::with_assets(&root, &root);
        return generator.module_source(&required_option(args, "--module")?);
    }

    if action == "init" {
        let name = required_option(args, "--name")?;
        let out_dir = PathBuf::from(required_option(args, "--output")?);
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let base_proj = find_option(args, "--project");
        let session = crate::service::ProjectService::for_export(
            root.clone(),
            base_proj.as_deref().map(Path::new),
            find_option(args, "--board").as_deref(),
            find_option(args, "--actuator").as_deref(),
            &name,
        )?;
        let target_rtcode = out_dir.join(format!("{name}.rtcode.json"));
        session.write_project_file(&target_rtcode)?;
        let view = crate::build_view(&session.configuration);
        let profiles = crate::rtlink_profile::write_companion_profiles(&out_dir, &view)?;
        profiles.notify();
        return Ok(json!({
            "status": "emitted",
            "projectPath": target_rtcode,
            "studioPath": profiles.studio_path,
            "path": profiles.link_path,
            "scopePath": profiles.scope_path,
            "profile": profiles.link
        }));
    }

    let project_arg = required_option(args, "--project")?;
    let project_path = crate::paths::resolve_project_file(Path::new(&project_arg));
    let overrides = collect_options(args, "--set");
    let (raw_bytes, mut configuration) = load_project_configuration(&project_path, &overrides)?;
    if let Some(profile_query) = find_option(args, "--profile") {
        let profiles = crate::deployment::profiles(&configuration);
        let matched = profiles
            .iter()
            .find(|p| p.id == profile_query || p.name == profile_query)
            .map(|p| p.id.clone())
            .ok_or_else(|| {
                tr_format!(
                    "Deployment profile \"{profile_query}\" was not found",
                    "未找到部署方案\"{profile_query}\""
                )
            })?;
        crate::deployment::activate_profile(&mut configuration, &matched)?;
    }
    if let Some(tpl) = find_option(args, "--deployment") {
        crate::deployment::apply_template(&mut configuration, &tpl)?;
    }

    if action == "bootloader" {
        let out_dir = find_option(args, "--output")
            .or_else(|| find_option(args, "--out"))
            .ok_or_else(|| {
                tr(
                    "Missing required option --output",
                    "缺少参数 --output, 请补充后重试",
                )
                .to_owned()
            })?;
        return crate::bootloader::generate(
            &configuration,
            &crate::paths::resolve_codebase(&root),
            &PathBuf::from(out_dir),
        );
    }

    if action == "profile" {
        crate::firmware_policy::initialize(&mut configuration);
        let view = crate::build_view(&configuration);
        let Some(out_dir) = find_option(args, "--output") else {
            return Ok(crate::rtlink_profile::build_rtlink_profile(&view, None));
        };
        let out_path = Path::new(&out_dir);
        let profiles = crate::rtlink_profile::write_companion_profiles(out_path, &view)?;
        if let Ok(project) = project_path.canonicalize()
            && let Ok(output) = out_path.canonicalize()
            && project.parent() == Some(output.as_path())
        {
            profiles.notify();
        }
        return Ok(json!({
            "status": "emitted",
            "studioPath": profiles.studio_path,
            "path": profiles.link_path,
            "scopePath": profiles.scope_path,
            "profile": profiles.link,
            "scopeProfile": profiles.scope
        }));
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
    let family = find_option(args, "--compiler");
    let toolchain = find_option(args, "--toolchain-id");
    apply_compiler_options(
        &mut project["build"],
        family.as_deref(),
        toolchain.as_deref(),
    )?;
    let has_cli_mut = !overrides.is_empty()
        || find_option(args, "--profile").is_some()
        || find_option(args, "--deployment").is_some()
        || family.is_some()
        || toolchain.is_some();
    let driver_bytes = match find_option(args, "--drivers") {
        Some(path) => std::fs::read(path).map_err(|error| error.to_string())?,
        None => b"null".to_vec(),
    };
    let output = match find_option(args, "--output") {
        Some(path) => PathBuf::from(path),
        None => {
            let name = project["name"].as_str().unwrap_or("untitled");
            crate::paths::project_output(name, Some(&project_path))
        }
    };
    let action = match action {
        "inspect" => crate::pipeline::Action::Inspect,
        "generate" => crate::pipeline::Action::Generate,
        "build" => crate::pipeline::Action::Build,
        _ => return Err(format!("未实现的构建操作 {action}")),
    };
    crate::pipeline::Request {
        action,
        root: &root,
        output: &output,
        strict: has_flag(args, "--strict"),
        resolve_toolchain: toolchain.is_none(),
        source: (!has_cli_mut).then_some(raw_bytes),
        drivers: driver_bytes,
    }
    .execute(project, progress)
}
