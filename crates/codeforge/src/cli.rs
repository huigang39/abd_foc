#![allow(clippy::too_many_arguments)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use crate::{
    build_review, codeforge, compiler, compiler_foc, driver_integration, driver_registration,
    generator, model, toolchains,
};

pub fn run(args: &[String]) -> Result<Value, String> {
    let argument = |name: &str| -> Result<String, String> {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
            .ok_or_else(|| format!("Missing {name}"))
    };
    let root = PathBuf::from(argument("--root")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    eprintln!("STAGE args-ok root={}", root.display());
    if args.get(1).map(String::as_str) == Some("review-candidates") {
        let bytes = std::fs::read(argument("--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("构建分析候选超过上限".into());
        }
        return build_review::validate(
            &serde_json::from_slice(&bytes).map_err(|error| error.to_string())?,
        );
    }
    if args.get(1).map(String::as_str) == Some("toolchains") {
        return Ok(json!(toolchains::discover(&root)));
    }
    if args.get(1).map(String::as_str) == Some("driver-source") {
        let bytes = std::fs::read(argument("--descriptor")?).map_err(|error| error.to_string())?;
        if bytes.len() > 65536 {
            return Err("驱动描述符超过上限。".into());
        }
        let descriptor: Value =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        return driver_integration::generate_source(&descriptor, "abd_driver_parse");
    }
    if args.get(1).map(String::as_str) == Some("driver-register") {
        let bytes = std::fs::read(argument("--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("驱动注册输入超过上限。".into());
        }
        let input: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let document = std::fs::read(argument("--document")?).map_err(|error| error.to_string())?;
        let provenance = codeforge::rule_provenance(&root)?;
        let rules = provenance["rulesVersion"]
            .as_str()
            .ok_or("规则版本缺失。")?;
        if input["rulesVersion"] != rules {
            return Err("驱动注册请求规则版本不匹配。".into());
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
    if args.get(1).map(String::as_str) == Some("module-source") {
        return generator.module_source(&argument("--module")?);
    }
    let input = argument("--project")?;
    eprintln!("STAGE project-path={}", input);
    let input = std::fs::read(input).map_err(|e| format!("read-project: {e}"))?;
    let project: Value = serde_json::from_slice(&input).map_err(|e| e.to_string())?;
    if project["build"]["firmwareTarget"] != "foc-v1" {
        return Err("CodeForge only accepts foc-v1.".into());
    }
    eprintln!("STAGE before-fingerprint");
    let fingerprint = model::configuration_fingerprint(&project);
    eprintln!("STAGE fingerprint-ok");
    let driver_bytes = match argument("--drivers") {
        Ok(path) => std::fs::read(path).map_err(|error| error.to_string())?,
        Err(_) => b"null".to_vec(),
    };
    if driver_bytes.len() > 8 * 1024 * 1024 {
        return Err("冻结驱动输入超过上限。".into());
    }
    let driver_input: Value =
        serde_json::from_slice(&driver_bytes).map_err(|error| error.to_string())?;
    let provenance = codeforge::rule_provenance(&root)?;
    eprintln!("STAGE provenance-ok");
    eprintln!("STAGE before-inspect");
    let mut inspection = generator.inspect(&project);
    eprintln!("STAGE after-inspect");
    let mut modules = match driver_integration::validate_input(
        &project,
        &driver_input,
        provenance["rulesVersion"].as_str().unwrap_or(""),
        &fingerprint,
    ) {
        Ok(modules) => modules,
        Err(error) => {
            if args.get(1).map(String::as_str) != Some("inspect") {
                return Err(error);
            }
            let issue = json!({"level":"error","code":"DRIVER_INTEGRATION","message":error,"moduleId":"hw-drivers","paramKey":"customDrivers","path":"hw-drivers.customDrivers"});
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
    if args.get(1).map(String::as_str) == Some("inspect") {
        return Ok(inspection);
    }
    let generate_only = args.get(1).map(String::as_str) == Some("generate");
    if inspection[if generate_only {
        "sourceReady"
    } else {
        "supported"
    }] != true
    {
        return Err(serde_json::to_string(&inspection).map_err(|e| e.to_string())?);
    }
    eprintln!("配置与板级能力校验通过，开始生成 foc-v1。");
    let output = PathBuf::from(argument("--output")?);
    let generated = generator.generate(&output, &project)?;
    let build_root = Path::new(generated["root"].as_str().ok_or("Missing generated root")?);
    let mut manifest = generated["manifest"].clone();
    driver_integration::register(
        build_root,
        &mut manifest,
        &mut modules,
        &compiler::sha256(&driver_bytes),
    )?;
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
        Some(
            json!({"kind":"driver-input","path":path,"size":driver_bytes.len(),"sha256":compiler::sha256(&driver_bytes)}),
        )
    };
    if generate_only {
        return codeforge::seal(
            &root,
            &output,
            &input,
            &fingerprint,
            true,
            json!({"status":"generated","manifest":manifest,"artifacts":driver_artifact.into_iter().collect::<Vec<_>>()}),
        );
    }
    eprintln!("源码生成完成，使用工程绑定的工具链执行真实编译。");
    let mut compiled =
        compiler_foc::compile(&root, &root, build_root, &mut manifest, &project, &|line| {
            eprintln!("{line}")
        })?;
    if let Some(artifact) = driver_artifact {
        compiled["artifacts"].as_array_mut().unwrap().push(artifact);
    }
    codeforge::seal(&root, &output, &input, &fingerprint, false, compiled)
}
