#![allow(clippy::too_many_arguments)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use crate::{
    build_review, codeforge, compiler, compiler_foc, driver_integration, driver_registration,
    generator, model, toolchains,
};

pub fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let action = args.first().map(String::as_str).unwrap_or("");
    if !matches!(
        action,
        "inspect"
            | "generate"
            | "build"
            | "toolchains"
            | "review-candidates"
            | "driver-source"
            | "driver-register"
            | "module-source"
    ) {
        return Err(format!(
            "无法识别命令“{action}”。可用命令：inspect、generate、build、toolchains。"
        ));
    }
    let argument = |name: &str| -> Result<String, String> {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
            .ok_or_else(|| format!("缺少参数 {name}，请补充后重试。"))
    };
    let root = PathBuf::from(argument("--root")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;

    if action == "review-candidates" {
        let bytes = std::fs::read(argument("--input")?).map_err(|error| error.to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("构建分析候选超过上限".into());
        }
        return build_review::validate(
            &serde_json::from_slice(&bytes).map_err(|error| error.to_string())?,
        );
    }
    if action == "toolchains" {
        return Ok(json!(toolchains::discover(&root)));
    }
    if action == "driver-source" {
        let bytes = std::fs::read(argument("--descriptor")?).map_err(|error| error.to_string())?;
        if bytes.len() > 65536 {
            return Err("驱动描述符超过上限。".into());
        }
        let descriptor: Value =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        return driver_integration::generate_source(&descriptor, "abd_driver_parse");
    }
    if action == "driver-register" {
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
    if action == "module-source" {
        return generator.module_source(&argument("--module")?);
    }
    let input = argument("--project")?;

    let input = std::fs::read(input).map_err(|e| format!("read-project: {e}"))?;
    let mut project: Value = serde_json::from_slice(&input).map_err(|e| e.to_string())?;
    rtcore::firmware_policy::initialize(&mut project);
    let project = crate::build_view(&project);
    if project["build"]["firmwareTarget"] != "foc-v1" {
        return Err("CodeForge only accepts foc-v1.".into());
    }

    let fingerprint = model::configuration_fingerprint(&project);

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
            let issue = json!({"level":"error","code":"DRIVER_INTEGRATION","message":error,"moduleId":"bsp-drivers","paramKey":"customDrivers","path":"bsp-drivers.customDrivers"});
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
    if action == "inspect" {
        return Ok(inspection);
    }
    let generate_only = action == "generate";
    if inspection[if generate_only {
        "sourceReady"
    } else {
        "supported"
    }] != true
    {
        return Err(serde_json::to_string(&inspection).map_err(|e| e.to_string())?);
    }
    eprintln!("配置与板级能力校验通过，开始生成 foc-v1。");
    fn silent(_: &str) {}
    let report: &(dyn Fn(&str) + Send + Sync) = progress.unwrap_or(&silent);
    report("[源码 1/3] 校验配置与板级能力");
    let output = PathBuf::from(argument("--output")?);
    let generated = generator.generate(&output, &project)?;
    report("[源码 2/3] 生成模块源码");
    let build_root = Path::new(generated["root"].as_str().ok_or("Missing generated root")?);
    let mut manifest = generated["manifest"].clone();
    driver_integration::register(
        build_root,
        &mut manifest,
        &mut modules,
        &compiler::sha256(&driver_bytes),
    )?;
    report("[源码 3/3] 登记驱动模块");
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
        report("[封存] 汇总产物与报告");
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
            eprintln!("{line}");
            report(line);
        })?;
    if let Some(artifact) = driver_artifact {
        compiled["artifacts"].as_array_mut().unwrap().push(artifact);
    }
    report("[封存] 汇总产物与报告");
    codeforge::seal(&root, &output, &input, &fingerprint, false, compiled)
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    #[test]
    fn unknown_actions_never_fall_through_to_a_build() {
        assert!(
            run(&["typo".into()], None)
                .unwrap_err()
                .contains("无法识别命令")
        );
    }

    #[test]
    fn inspect_does_not_generate_files_and_generate_does_not_compile() {
        let folder = std::env::temp_dir().join(format!("foc-dispatch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let input = folder.join("project.json");
        std::fs::write(
            &input,
            serde_json::to_vec(&crate::example_document()).unwrap(),
        )
        .unwrap();
        let output = folder.join("generated");
        let mut args = vec![
            "inspect".to_owned(),
            "--root".into(),
            crate::workspace_root().display().to_string(),
            "--project".into(),
            input.display().to_string(),
            "--output".into(),
            output.display().to_string(),
        ];
        let inspection = run(&args, None).unwrap();
        assert!(inspection["issues"].is_array());
        assert!(!output.exists(), "inspection must be read-only");
        args[0] = "generate".into();
        let generated = run(&args, None).unwrap();
        assert_eq!(generated["status"], "generated");
        assert_eq!(generated["manifest"]["firmwareReady"], false);
        assert!(output.join("firmware/application/runtime/main.c").is_file());
        assert!(!output.join("foc.hex").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
