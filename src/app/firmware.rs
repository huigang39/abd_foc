use super::{BuildProgress, Workbench, jobs::Outcome};
use crate::gui;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(crate) struct BuildState {
    pub symbols: Vec<(String, PathBuf)>,
    pub firmware_hex: Option<PathBuf>,
    pub firmware_history: Vec<rtstore::firmware::FirmwareRecord>,
    pub firmware_history_error: Option<String>,
    pub flash: super::flashing::FlashSetup,
    pub firmware_digest: Option<String>,
    pub firmware_usage: Option<codeforge::FlashUsage>,
    pub toolchains: Vec<Value>,
    pub environment_scan_started: bool,
    pub toolchains_scanning: bool,
    pub environment_checks: Option<Vec<(String, bool, String)>>,
}

impl BuildState {
    pub(super) fn new() -> Self {
        Self {
            symbols: Vec::new(),
            firmware_hex: None,
            firmware_history: Vec::new(),
            firmware_history_error: None,
            flash: Default::default(),
            firmware_digest: None,
            firmware_usage: None,
            toolchains: codeforge::toolchains::cached(&rtcore::paths::workspace_root())
                .unwrap_or_default(),
            environment_scan_started: false,
            toolchains_scanning: false,
            environment_checks: None,
        }
    }
}

pub(super) fn symbol_files(hex: &Path) -> Vec<(String, PathBuf)> {
    let Some(parent) = hex.parent() else {
        return Vec::new();
    };
    for path in [
        parent.join("manifest.json"),
        parent.join("reports/manifest.json"),
    ] {
        let Some(manifest) = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        if let Some(artifacts) = manifest["artifacts"].as_array() {
            return artifacts
                .iter()
                .filter(|artifact| artifact["kind"] == "elf")
                .filter_map(|artifact| {
                    let path = PathBuf::from(artifact["path"].as_str()?);
                    path.is_file().then(|| {
                        (
                            artifact["core"].as_str().unwrap_or("ELF").to_uppercase(),
                            path,
                        )
                    })
                })
                .collect();
        }
    }
    Vec::new()
}

pub(super) fn symbol_build(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    [parent.join("manifest.json"), parent.join("reports/manifest.json")].iter().find_map(|path| {
        let manifest: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        manifest["identity"]["buildId"].as_str().map(str::to_owned)
    })
}

impl Workbench {
    pub fn check_build_environment(&mut self, ctx: &gui::Context, rescan: bool) {
        if self.busy() {
            return;
        }
        let target_document = self.configuration.project.document().clone();
        let platform = rtcore::platforms::for_project(&target_document);
        let root = rtcore::paths::workspace_root();
        self.build.environment_scan_started = true;
        self.build.toolchains_scanning = rescan || codeforge::toolchains::cached(&root).is_none();
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            "检查构建环境",
            None,
            None,
            move || {
                let library = root.join("codebase/library.json");
                let tools = match if rescan {
                    codeforge::toolchains::refresh(&root)
                } else {
                    codeforge::toolchains::discover(&root)
                } {
                    Ok(tools) => tools,
                    Err(error) => return Outcome::Failed(error),
                };
                let compilers: Vec<_> = tools
                    .iter()
                    .filter(|tool| {
                        codeforge::toolchains::firmware_ready(tool)
                            && codeforge::toolchains::matches_target(tool, &target_document)
                    })
                    .map(|tool| {
                        format!(
                            "{} {}",
                            tool["compiler"].as_str().unwrap_or(""),
                            tool["version"].as_str().unwrap_or("")
                        )
                    })
                    .collect();
                let sdk = codeforge::compiler_foc::platform_sdk(&root, &target_document);
                let jlink = rtflash::jlink_executable();
                Outcome::EnvironmentChecked(
                    vec![
                        (
                            "源码库".into(),
                            library.is_file(),
                            if library.is_file() {
                                root.display().to_string()
                            } else {
                                "请将 ABD_FOC_ROOT 指向完整项目目录。".into()
                            },
                        ),
                        (
                            "目标编译器".into(),
                            !compilers.is_empty(),
                            if compilers.is_empty() {
                                platform.map_or_else(
                                    || "当前 MCU 暂未支持，请选择已支持的型号。".into(),
                                    |p| format!("请安装 {} 编译器。", p.compiler_target),
                                )
                            } else {
                                compilers.join("；")
                            },
                        ),
                        (
                            "平台 SDK".into(),
                            sdk.is_ok(),
                            sdk.unwrap_or_else(|error| error),
                        ),
                        (
                            "平台适配".into(),
                            platform.is_some(),
                            platform.map_or_else(
                                || "当前 MCU 尚未适配。".into(),
                                |p| p.name.clone(),
                            ),
                        ),
                        (
                            "J-Link".into(),
                            jlink.is_some(),
                            jlink
                                .map(|path| path.display().to_string())
                                .unwrap_or_else(|| "请安装 SEGGER J-Link 软件。".into()),
                        ),
                    ],
                    tools,
                )
            },
        );
    }

    pub fn build_directory(&self) -> PathBuf {
        rtcore::paths::project_output(
            &self.configuration.project.name,
            self.configuration.path.as_deref(),
        )
    }

    pub fn start_firmware_build(&mut self, ctx: &gui::Context, generate_only: bool) {
        if self.busy() {
            return;
        }
        if !generate_only
            && let Some(reason) = self.configuration.project.configuration.as_ref()
                .and_then(|config| rtcore::bootloader::build_blocker(&config.0))
        {
            self.message(reason, true);
            self.goto_page(crate::navigation::ConfigPage::Build);
            return;
        }
        self.configuration.issues = rtcore::validate(&self.configuration.project);
        if self.error_count() > 0 {
            self.message("请先修正下方配置问题。", true);
            self.goto_page(crate::navigation::ConfigPage::Build);
            return;
        }
        let digest = rtstore::firmware::fingerprint(&self.configuration.project);
        let mut project = self.configuration.project.clone();
        project.ensure_configuration();
        project.sync_configuration();
        let output = self.build_directory();
        self.refresh_firmware_history();
        let progress = if generate_only {
            BuildProgress::for_generate()
        } else {
            BuildProgress::for_compile()
        };
        let title = progress.title;
        let (progress_tx, progress_rx) = mpsc::channel::<String>();
        let repaint = ctx.clone();
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            title,
            Some(progress),
            Some(progress_rx),
            move || {
                let report_progress = move |line: &str| {
                    let _ = progress_tx.send(line.to_owned());
                    repaint.request_repaint();
                };
                if generate_only {
                    match codeforge::generate_with_progress(&project, &output, &report_progress) {
                        Ok(_) => Outcome::Generated(output.join("firmware")),
                        Err(error) => Outcome::Failed(codeforge::friendly_error(&error)),
                    }
                } else {
                    match codeforge::build_with_progress(&project, &output, &report_progress) {
                        Ok(report) => complete_build(
                            &report,
                            &project,
                            digest,
                            &rtstore::firmware::directory(),
                        ),
                        Err(error) => Outcome::Failed(codeforge::friendly_error(&error)),
                    }
                }
            },
        );
    }
}

fn complete_build(
    report: &Value,
    project: &rtcore::Project,
    digest: String,
    history: &Path,
) -> Outcome {
    let manifest = &report["manifest"];
    if report["status"] != "built"
        || manifest["status"] != "built"
        || manifest["firmwareReady"] != true
    {
        return Outcome::Failed("编译结果不完整，请查看构建日志。".into());
    }
    let hex = manifest["artifacts"]
        .as_array()
        .and_then(|items| items.iter().find(|a| a["kind"] == "hex"))
        .and_then(|a| a["path"].as_str())
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    let Some(hex) = hex else {
        return Outcome::Failed("编译结束，但未找到 HEX 固件。请查看构建报告后重新编译。".into());
    };
    let usage = codeforge::flash_usage(manifest);
    let (hex, archive_error) = match rtstore::firmware::archive(history, manifest, Some(project)) {
        Ok(record) => match record.hex(history) {
            Ok(path) => (path, None),
            Err(error) => (hex, Some(error)),
        },
        Err(error) => (hex, Some(error)),
    };
    Outcome::Built {
        hex,
        digest,
        usage,
        archive_error,
    }
}


