pub(in crate::app) mod flashing;

pub(in crate::app) mod firmware {
    use crate::app::{BuildProgress, Workbench, jobs::Outcome};
    use crate::gui;
    use serde_json::Value;
    use std::{
        path::{Path, PathBuf},
        sync::mpsc,
    };

    pub(crate) struct BuildState {
        pub symbols: Vec<(String, PathBuf)>,
        pub firmware_hex: Option<PathBuf>,
        pub firmware_history: Vec<crate::store::firmware::FirmwareRecord>,
        pub firmware_history_error: Option<String>,
        pub flash: crate::app::flashing::FlashSetup,
        pub firmware_digest: Option<String>,
        pub firmware_usage: Option<rtcode::FlashUsage>,
        pub toolchains: Vec<Value>,
        pub environment_checked_mcu: Option<String>,
        pub toolchains_scanning: bool,
        pub environment_checks: Option<Vec<(String, bool, String)>>,
        pub last_error: Option<String>,
        pub deployment_error: Option<String>,
    }

    impl BuildState {
        pub(in crate::app) fn new() -> Self {
            Self {
                symbols: Vec::new(),
                firmware_hex: None,
                firmware_history: Vec::new(),
                firmware_history_error: None,
                flash: Default::default(),
                firmware_digest: None,
                firmware_usage: None,
                toolchains: rtcode::toolchains::cached(&abd_core::paths::workspace_root())
                    .unwrap_or_default(),
                environment_checked_mcu: None,
                toolchains_scanning: false,
                environment_checks: None,
                last_error: None,
                deployment_error: None,
            }
        }
    }

    pub(in crate::app) fn symbol_files(hex: &Path) -> Vec<(String, PathBuf)> {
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

    pub(in crate::app) fn symbol_build(path: &Path) -> Option<String> {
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
            let mcu = target_document["target"]["mcu"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_owned();
            let platform = abd_core::platforms::for_project(&target_document);
            let root = abd_core::paths::workspace_root();
            self.build.environment_checked_mcu = Some(mcu.clone());
            self.build.toolchains_scanning = rescan || rtcode::toolchains::cached(&root).is_none();
            self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                "检查构建环境",
                None,
                None,
                move || {
                    let codebase = abd_core::paths::resolve_codebase(&root);
                    let library = codebase.join("library.json");
                    let tools = match if rescan {
                        rtcode::toolchains::refresh(&root)
                    } else {
                        rtcode::toolchains::discover(&root)
                    } {
                        Ok(tools) => tools,
                        Err(error) => return Outcome::Failed(error),
                    };
                    let mcu_selected = !mcu.is_empty();
                    let compilers: Vec<_> = if mcu_selected {
                        tools
                            .iter()
                            .filter(|tool| {
                                rtcode::toolchains::firmware_ready(tool)
                                    && rtcode::toolchains::matches_target(tool, &target_document)
                            })
                            .map(|tool| {
                                format!(
                                    "{} {}",
                                    tool["compiler"].as_str().unwrap_or(""),
                                    tool["version"].as_str().unwrap_or("")
                                )
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let sdk = if mcu_selected {
                        rtcode::compiler_foc::platform_sdk(&root, &target_document)
                    } else {
                        Err("请先在驱动板页面选择驱动板或 MCU".into())
                    };
                    let jlink = abd_core::flash::jlink_executable();
                    Outcome::EnvironmentChecked(
                        vec![
                            (
                                "源码库".into(),
                                library.is_file(),
                                if library.is_file() {
                                    codebase.display().to_string()
                                } else {
                                    "未找到源码库, 请点击「导入源码库」选择目录".into()
                                },
                            ),
                            (
                                "目标编译器".into(),
                                mcu_selected && !compilers.is_empty(),
                                if !mcu_selected {
                                    "请先在驱动板页面选择驱动板或 MCU".into()
                                } else if compilers.is_empty() {
                                    platform.map_or_else(
                                        || "当前 MCU 暂未支持, 请选择已支持的型号".into(),
                                        |p| format!("请安装 {} 编译器", p.compiler_target),
                                    )
                                } else {
                                    compilers.join("; ")
                                },
                            ),
                            (
                                "平台 SDK".into(),
                                sdk.is_ok(),
                                sdk.unwrap_or_else(|error| {
                                    error.trim_end_matches(['.', '\u{3002}']).to_owned()
                                }),
                            ),
                            (
                                "平台适配".into(),
                                platform.is_some(),
                                if !mcu_selected {
                                    "请先在驱动板页面选择驱动板或 MCU".into()
                                } else {
                                    platform.map_or_else(
                                        || "当前 MCU 尚未适配".into(),
                                        |p| p.name.clone(),
                                    )
                                },
                            ),
                            (
                                "J-Link".into(),
                                jlink.is_some(),
                                jlink
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| "请安装 SEGGER J-Link 软件".into()),
                            ),
                        ],
                        tools,
                    )
                },
            );
        }

        pub fn import_codebase(&mut self, ctx: &gui::Context) {
            if self.busy() {
                return;
            }
            self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                "导入源码库",
                None,
                None,
                || {
                    let Some(picked) = rfd::FileDialog::new()
                        .set_title("选择固件源码库目录 (codebase)")
                        .pick_folder()
                    else {
                        return Outcome::Cancelled;
                    };
                    let normalized = match abd_core::paths::normalize_codebase_dir(&picked) {
                        Ok(dir) => dir,
                        Err(err) => return Outcome::Failed(err),
                    };
                    if let Err(err) = rtcode::generator::foc::library_identity(&normalized) {
                        return Outcome::Failed(err);
                    }
                    if let Err(err) =
                        abd_core::paths::set_configured_codebase(Some(normalized.clone()))
                    {
                        return Outcome::Failed(err);
                    }
                    Outcome::EnvironmentPathUpdated(format!(
                        "已导入源码库: {}",
                        normalized.display()
                    ))
                },
            );
        }

        pub fn import_platform_sdk(&mut self, ctx: &gui::Context) {
            if self.busy() {
                return;
            }
            let target_document = self.configuration.project.document().clone();
            let Some(platform) = abd_core::platforms::for_project(&target_document) else {
                self.message("请先在驱动板页面选择支持的 MCU", true);
                return;
            };
            let title_text = format!("选择 {} 平台 SDK 目录", platform.name);
            self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                "导入平台 SDK",
                None,
                None,
                move || {
                    let Some(picked) = rfd::FileDialog::new()
                        .set_title(&title_text)
                        .pick_folder()
                    else {
                        return Outcome::Cancelled;
                    };
                    let (platform_id, platform_name, validated) =
                        match rtcode::compiler_foc::validate_platform_sdk_dir(
                            &target_document,
                            &picked,
                        ) {
                            Ok(res) => res,
                            Err(err) => return Outcome::Failed(err),
                        };
                    if let Err(err) =
                        abd_core::paths::set_configured_sdk(&platform_id, Some(validated.clone()))
                    {
                        return Outcome::Failed(err);
                    }
                    Outcome::EnvironmentPathUpdated(format!(
                        "已导入 {platform_name} SDK: {}",
                        validated.display()
                    ))
                },
            );
        }

        pub fn reset_environment_paths(&mut self, ctx: &gui::Context) {
            if self.busy() {
                return;
            }
            match abd_core::paths::reset_configured_build_paths() {
                Ok(()) => {
                    self.message("已恢复默认源码库与平台 SDK 路径", false);
                    self.check_build_environment(ctx, true);
                }
                Err(err) => self.message(err, true),
            }
        }

        pub fn build_directory(&self) -> PathBuf {
            abd_core::paths::project_output(
                &self.configuration.project.name,
                self.configuration.path.as_deref(),
            )
        }

        pub fn start_firmware_build(&mut self, ctx: &gui::Context, generate_only: bool) {
            if self.busy() {
                return;
            }
            self.build.last_error = None;
            if !generate_only
                && let Some(reason) = self.configuration.project.configuration.as_ref()
                    .and_then(|config| abd_core::bootloader::build_blocker(&config.0))
            {
                self.message(reason, true);
                self.goto_page(crate::navigation::ConfigPage::Build);
                return;
            }
            self.configuration.issues = abd_core::validate(&self.configuration.project);
            if self.error_count() > 0 {
                self.message("请先修正下方配置问题", true);
                self.goto_page(crate::navigation::ConfigPage::Build);
                return;
            }
            let digest = crate::store::firmware::fingerprint(&self.configuration.project);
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
                        match rtcode::generate_with_progress(&project, &output, &report_progress) {
                            Ok(_) => Outcome::Generated(output.join("firmware")),
                            Err(error) => Outcome::Failed(rtcode::friendly_error(&error)),
                        }
                    } else {
                        match rtcode::build_with_progress(&project, &output, &report_progress) {
                            Ok(report) => complete_build(
                                &report,
                                &project,
                                digest,
                                &crate::store::firmware::directory(),
                            ),
                            Err(error) => Outcome::Failed(rtcode::friendly_error(&error)),
                        }
                    }
                },
            );
        }
    }

    fn complete_build(
        report: &Value,
        project: &abd_core::Project,
        digest: String,
        history: &Path,
    ) -> Outcome {
        let manifest = &report["manifest"];
        if report["status"] != "built"
            || manifest["status"] != "built"
            || manifest["firmwareReady"] != true
        {
            return Outcome::Failed("编译结果不完整, 请查看构建日志".into());
        }
        let hex = manifest["artifacts"]
            .as_array()
            .and_then(|items| items.iter().find(|a| a["kind"] == "hex"))
            .and_then(|a| a["path"].as_str())
            .map(PathBuf::from)
            .filter(|path| path.is_file());
        let Some(hex) = hex else {
            return Outcome::Failed("编译结束, 但未找到 HEX 固件. 请查看构建报告后重新编译".into());
        };
        let usage = rtcode::flash_usage(manifest);
        let (hex, archive_error) = match crate::store::firmware::archive(history, manifest, Some(project)) {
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


}

pub(in crate::app) mod firmware_history {
    use crate::app::Workbench;
    use crate::store::firmware::{self, FirmwareRecord};

    impl Workbench {
        pub(crate) fn refresh_firmware_history(&mut self) {
            let root = firmware::directory();
            let mut previous = vec![self.build_directory()];
            let workspace = abd_core::paths::workspace_root();
            for directory in [workspace.join("target/firmware"), workspace.join("project")] {
                if let Ok(entries) = std::fs::read_dir(directory) {
                    for entry in entries.flatten() {
                        if entry.path().is_dir() {
                            previous.push(entry.path());
                        }
                    }
                }
            }
            self.build.firmware_history_error = None;
            for directory in previous {
                if let Err(error) = firmware::import_previous(&root, &directory) {
                    self.build.firmware_history_error = Some(error);
                }
            }
            match firmware::scan(&root) {
                Ok(catalog) => {
                    self.build.firmware_history = catalog.records;
                    if !catalog.warnings.is_empty() {
                        self.build.firmware_history_error = Some(catalog.warnings.join("\n"));
                    }
                }
                Err(error) => self.build.firmware_history_error = Some(error),
            }
        }

        pub(crate) fn select_firmware_record(&mut self, record: &FirmwareRecord) {
            match record.verify(&firmware::directory()) {
                Ok(hex) => {
                    self.build.symbols = crate::app::firmware::symbol_files(&hex);
                    self.build.flash.file = Some(hex);
                    self.build.flash.built_digest = record.fingerprint.clone();
                    self.build.flash.history = Some(record.clone());
                    self.build.flash.address.clear();
                    self.build.flash.options.device = record
                        .mcu(&firmware::directory())
                        .ok()
                        .flatten()
                        .map(|mcu| abd_core::jlink::Target::for_mcu(&mcu).device().to_owned())
                        .unwrap_or_default();
                }
                Err(error) => self.message(error, true),
            }
        }

        pub(crate) fn restore_matching_firmware(&mut self) {
            let fingerprint = firmware::fingerprint(&self.configuration.project);
            if let Some((record, hex)) = self
                .build
                .firmware_history
                .iter()
                .filter(|r| r.fingerprint.as_deref() == Some(fingerprint.as_str()))
                .find_map(|r| {
                    r.verify(&firmware::directory())
                        .ok()
                        .map(|path| (r.clone(), path))
                })
            {
                self.build.symbols = crate::app::firmware::symbol_files(&hex);
                self.build.firmware_hex = Some(hex);
                self.build.firmware_digest = Some(fingerprint);
                self.build.firmware_usage = read_flash_usage(&record, &firmware::directory());
                if self.build.flash.file.is_none() || self.build.flash.built_digest.is_some() {
                    self.select_firmware_record(&record);
                }
            }
        }
    }

    pub(in crate::app) fn read_flash_usage(
        record: &FirmwareRecord,
        root: &std::path::Path,
    ) -> Option<rtcode::FlashUsage> {
        let path = record.folder(root).ok()?.join("manifest.json");
        let manifest = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        rtcode::flash_usage(&manifest)
    }
}

pub(in crate::app) mod layer_packages {
    use crate::app::{Workbench, jobs::Outcome};
    use crate::gui;
    use serde_json::Value;

    impl Workbench {
        pub(crate) fn select_layer_package(&mut self, layer: &str, ctx: &gui::Context) {
            let layer = layer.to_owned();
            self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                "选择分层编译包",
                None,
                None,
                move || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_title("选择分层编译包")
                        .add_filter("ABD 分层编译包", &["json"])
                        .pick_file()
                    else {
                        return Outcome::Cancelled;
                    };
                    match rtcode::layer_packages::selection(&path, &layer) {
                        Ok(package) => Outcome::LayerPackage(layer, package),
                        Err(error) => Outcome::Failed(error),
                    }
                },
            );
        }

        pub(crate) fn apply_layer_package(&mut self, layer: String, package: Value) {
            let version = package["version"].as_str().unwrap_or("").to_owned();
            self.configuration.project.ensure_configuration();
            let build = &mut self.configuration.project.configuration.as_mut().unwrap().0["build"];
            if !build["layerPackages"].is_object() {
                build["layerPackages"] = Value::Object(Default::default());
            }
            build["layerPackages"][&layer] = package;
            self.configuration.dirty = true;
            self.configuration.issues = abd_core::validate(&self.configuration.project);
            self.message(
                format!(
                    "已选择{}编译包 {version}",
                    rtcode::layer_packages::LAYERS
                        .iter()
                        .find(|(id, _)| *id == layer)
                        .map_or("", |(_, title)| title)
                ),
                false,
            );
        }
    }
}
