use crate::terminal::tr;
use crate::{
    build_view, compiler, compiler_foc, flash_usage, generator, model, project_document, seal,
    workspace_root,
};
use serde_json::{Value, json};
use std::path::Path;

pub fn sync_toolchain(view: &mut Value, root: &Path) -> Result<(), String> {
    let list = match crate::toolchains::cached(root) {
        Some(items) if items.iter().any(|item| usable_toolchain(view, item)) => items,
        _ => crate::toolchains::refresh(root)?,
    };
    select_toolchain(view, &list);
    Ok(())
}

fn usable_toolchain(view: &Value, item: &Value) -> bool {
    let family = view["build"]["compiler"].as_str().unwrap_or("");
    crate::toolchains::firmware_ready(item)
        && crate::toolchains::matches_target(item, view)
        && (!matches!(family, "gcc" | "armclang") || item["compiler"] == family)
}

pub fn select_toolchain(view: &mut Value, list: &[Value]) {
    let usable: Vec<&Value> = list
        .iter()
        .filter(|item| usable_toolchain(view, item))
        .collect();
    let selected = view["build"]["toolchainId"].as_str().unwrap_or("");

    if !selected.is_empty()
        && usable
            .iter()
            .any(|item| crate::toolchains::matches_id(item, selected))
    {
        return;
    }
    let version = view["build"]["version"].as_str().unwrap_or("");
    let toolchain = usable
        .iter()
        .copied()
        .find(|item| version.is_empty() || item["version"] == version);
    let mut assign = |toolchain: &Value| {
        view["build"]["compiler"] = toolchain["compiler"].clone();
        view["build"]["version"] = toolchain["version"].clone();
        view["build"]["toolchainId"] = toolchain["id"].clone();
    };
    if let Some(toolchain) = toolchain {
        assign(toolchain);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Inspect,
    Generate,
    Build,
    Rebuild,
}

pub(crate) struct Request<'a> {
    pub action: Action,
    pub root: &'a Path,
    pub output: &'a Path,
    pub strict: bool,
    pub resolve_toolchain: bool,
    pub source: Option<Vec<u8>>,
}

impl Request<'_> {
    pub(crate) fn execute(
        self,
        mut project: Value,
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let Self {
            action,
            root,
            output,
            strict,
            resolve_toolchain,
            source,
        } = self;
        let generator = generator::Generator::with_assets(root, root);
        if matches!(action, Action::Build | Action::Rebuild) && resolve_toolchain {
            sync_toolchain(&mut project, root)?;
        }
        if project["build"]["firmwareTarget"] != "foc-v1" {
            return Err(tr(
                "RTCode only accepts foc-v1.",
                "rtcode 仅支持 foc-v1 固件目标",
            )
            .into());
        }

        let fingerprint = model::configuration_fingerprint(&project);
        let serialized_input = match source {
            Some(bytes) => bytes,
            None => serde_json::to_vec(&project).map_err(|error| error.to_string())?,
        };
        let _provenance = seal::rule_provenance(root)?;

        let mut inspection = generator.inspect(&project);
        inspection["fingerprint"] = json!(fingerprint);
        if action == Action::Inspect {
            if strict {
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

        let generate_only = action == Action::Generate;
        if inspection[if generate_only {
            "sourceReady"
        } else {
            "supported"
        }] != true
        {
            return Err(serde_json::to_string(&inspection).map_err(|error| error.to_string())?);
        }

        let report = progress.unwrap_or(&|_| {});
        report(tr(
            "[Source 1/3] Validate project configuration",
            "[源码 1/3] 校验工程配置",
        ));
        std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
        let generated = generator.generate_with_inspection(
            output,
            &project,
            Some(&inspection),
            generate_only,
        )?;
        report(tr(
            "[Source 2/3] Generate firmware sources",
            "[源码 2/3] 生成固件源码",
        ));
        let build_root = Path::new(
            generated["root"]
                .as_str()
                .ok_or_else(|| tr("Missing generated root", "缺少生成目录路径").to_owned())?,
        );
        let mut manifest = generated["manifest"].clone();
        report(tr(
            "[Source 3/3] Generate peripheral driver settings",
            "[源码 3/3] 生成外设驱动配置",
        ));
        if generate_only {
            crate::rtlink_profile::write_companion_profiles(output, &project)?.notify();
            report(tr(
                "[Package] Package firmware and build reports",
                "[封存] 打包固件与构建报告",
            ));
            return seal::seal(
                root,
                output,
                &serialized_input,
                &fingerprint,
                true,
                json!({
                    "status": "generated",
                    "manifest": manifest,
                    "artifacts": []
                }),
            );
        }
        let mut compiled = compiler_foc::compile_with_inspection(
            root,
            root,
            build_root,
            &mut manifest,
            &project,
            Some(&inspection),
            action == Action::Rebuild,
            report,
        )?;
        let profiles = crate::rtlink_profile::write_companion_profiles(output, &project)?;
        profiles.notify();
        for (kind, path) in [
            ("rtlink-profile", profiles.link_path),
            ("rtscope-profile", profiles.scope_path),
        ] {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            compiled["artifacts"].as_array_mut().unwrap().push(json!({
                "kind": kind, "path": path, "size": bytes.len(), "sha256": compiler::sha256(&bytes)
            }));
        }
        report(tr(
            "[Package] Package firmware and build reports",
            "[封存] 打包固件与构建报告",
        ));
        let mut sealed = seal::seal(
            root,
            output,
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
}

pub(crate) fn run_at(
    action: Action,
    project: &Value,
    root: &Path,
    output: &Path,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    Request {
        action,
        root,
        output,
        strict: false,
        resolve_toolchain: true,
        source: None,
    }
    .execute(build_view(project), progress)
}

fn run_project(
    action: Action,
    project: &Value,
    output: &Path,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    run_at(action, project, &workspace_root(), output, progress)
}

pub fn inspect(project: &crate::Project) -> Result<Value, String> {
    run_project(
        Action::Inspect,
        &project_document(project),
        &std::env::temp_dir(),
        None,
    )
}

pub fn generate(project: &crate::Project, output: &Path) -> Result<Value, String> {
    run_project(Action::Generate, &project_document(project), output, None)
}

pub fn generate_with_progress(
    project: &crate::Project,
    output: &Path,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<Value, String> {
    run_project(
        Action::Generate,
        &project_document(project),
        output,
        Some(progress),
    )
}

pub fn build(project: &crate::Project, output: &Path) -> Result<Value, String> {
    run_project(Action::Build, &project_document(project), output, None)
}

pub fn build_with_progress(
    project: &crate::Project,
    output: &Path,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<Value, String> {
    run_project(
        Action::Build,
        &project_document(project),
        output,
        Some(progress),
    )
}
