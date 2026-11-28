use super::{BuildProgress, Workbench, jobs::Outcome};
use eframe::egui;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

impl Workbench {
    pub fn check_build_environment(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let target_document = self.project.document().clone();
        let hpm = codeforge::generator::hpm_board::is_target(&target_document);
        self.environment_scan_started = true;
        self.toolchains_scanning = true;
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            "检查构建环境",
            None,
            None,
            move || {
                let root = rtcore::paths::workspace_root();
                let library = root.join("codebase/library.json");
                let tools = codeforge::toolchains::discover(&root);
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
                let sdk = if hpm {
                    codeforge::compiler_foc::hpm_sdk(&root)
                } else {
                    codeforge::compiler_foc::cube_sdk()
                };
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
                            if hpm {
                                "RISC-V 编译器"
                            } else {
                                "Arm 编译器"
                            }
                            .into(),
                            !compilers.is_empty(),
                            if compilers.is_empty() {
                                if hpm {
                                    "请安装 HPM RISC-V GCC。"
                                } else {
                                    "请安装 GNU Arm Embedded 或 Arm Compiler 6.22+。"
                                }
                                .into()
                            } else {
                                compilers.join("；")
                            },
                        ),
                        (
                            if hpm { "HPM SDK" } else { "STM32CubeH7" }.into(),
                            sdk.is_ok(),
                            sdk.map(|path| path.display().to_string())
                                .unwrap_or_else(|error| error),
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
        rtcore::paths::project_output(&self.project.name, self.path.as_deref())
    }

    pub fn start_firmware_build(&mut self, ctx: &egui::Context, generate_only: bool) {
        if self.busy() {
            return;
        }
        self.issues = rtcore::validate(&self.project);
        if self.error_count() > 0 {
            self.message("请先修正下方配置问题。", true);
            self.goto_page(crate::navigation::ConfigPage::Build);
            return;
        }
        let digest = rtstore::firmware::fingerprint(&self.project);
        let mut project = self.project.clone();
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("abd-build-archive-{}-{stamp}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn sealed_build(&self, project: &rtcore::Project) -> Value {
            let output = self.0.join("build");
            fs::create_dir(&output).unwrap();
            let mut artifacts = Vec::new();
            for (name, kind, core, bytes) in [
                ("cm7.bin", "bin", "cm7", b"cm7".as_slice()),
                ("cm4.bin", "bin", "cm4", b"cm4".as_slice()),
                ("foc.hex", "hex", "", b":00000001FF\n".as_slice()),
            ] {
                let path = output.join(name);
                fs::write(&path, bytes).unwrap();
                artifacts.push(json!({"kind":kind,"core":core,"path":path,"size":bytes.len(),"sha256":codeforge::compiler::sha256(bytes)}));
            }
            let fingerprint = rtstore::firmware::fingerprint(project);
            let manifest = json!({"status":"built","firmwareReady":true,"root":output,"profile":project.name,
                "projectFingerprint":fingerprint,"identity":{"buildId":"archive-regression"},
                "compiledAt":"2026-11-27T08:03:45.982Z","artifacts":artifacts,
                "flashLayout":{"cm7":{"address":0x08000000u64,"maxBytes":131072},"cm4":{"address":0x08100000u64,"maxBytes":131072}},
                "images":[{"core":"cm7","address":0x08000000u64,"bytes":3},{"core":"cm4","address":0x08100000u64,"bytes":3}]});
            codeforge::codeforge::seal(
                &self.0,
                &output,
                b"{}",
                &fingerprint,
                false,
                json!({"status":"built","root":output,"artifacts":artifacts,"manifest":manifest}),
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let temp = std::env::temp_dir().canonicalize().unwrap();
            assert_eq!(self.0.parent(), Some(temp.as_path()));
            assert!(
                self.0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("abd-build-archive-")
            );
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn sealed_build_is_archived_with_its_manifest_and_project() {
        let fixture = Fixture::new();
        let project = rtcore::Project::reference_example();
        let report = fixture.sealed_build(&project);
        assert!(report.get("firmwareReady").is_none());
        let root = fixture.0.join("history");
        let digest = rtstore::firmware::fingerprint(&project);
        let outcome = complete_build(&report, &project, digest.clone(), &root);
        let Outcome::Built {
            hex: path,
            digest: actual_digest,
            usage,
            archive_error: error,
        } = outcome
        else {
            panic!("Successful build was rejected");
        };
        assert!(error.is_none(), "{error:?}");
        assert_eq!(actual_digest, digest);
        assert!(path.starts_with(&root));
        let records = rtstore::firmware::list(&root).unwrap();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.verify(&root).unwrap(), path);
        assert_eq!(usage.as_ref().unwrap().used_bytes, 6);
        assert_eq!(usage.as_ref().unwrap().capacity_bytes, 262144);
        assert_eq!(
            super::super::firmware_history::read_flash_usage(record, &root),
            usage
        );
        assert_eq!(record.build_id, "archive-regression");
        assert_eq!(record.compiled_at, "2026-11-27T08:03:45.982Z");
        assert_eq!(record.fingerprint.as_deref(), Some(digest.as_str()));
        let saved =
            rtstore::load_project(&record.folder(&root).unwrap().join("project.json")).unwrap();
        assert_eq!(rtstore::firmware::fingerprint(&saved), digest);
        fs::write(fixture.0.join("build/foc.hex"), b"new build").unwrap();
        assert_eq!(
            fs::read(record.verify(&root).unwrap()).unwrap(),
            b":00000001FF\n"
        );
    }

    #[test]
    fn unfinished_reports_do_not_archive_stale_firmware() {
        let fixture = Fixture::new();
        let project = rtcore::Project::reference_example();
        let report = fixture.sealed_build(&project);
        let root = fixture.0.join("history");
        for pointer in ["/status", "/manifest/status", "/manifest/firmwareReady"] {
            let mut invalid = report.clone();
            *invalid.pointer_mut(pointer).unwrap() = Value::Null;
            assert!(matches!(
                complete_build(&invalid, &project, String::new(), &root),
                Outcome::Failed(_)
            ));
        }
        assert!(!root.exists());
    }

    #[test]
    fn archive_write_failure_keeps_the_successful_build_available() {
        let fixture = Fixture::new();
        let project = rtcore::Project::reference_example();
        let report = fixture.sealed_build(&project);
        let root = fixture.0.join("blocked-history");
        fs::write(&root, b"occupied").unwrap();
        let outcome = complete_build(&report, &project, String::new(), &root);
        let Outcome::Built {
            hex: path,
            usage: Some(usage),
            archive_error: Some(_),
            ..
        } = outcome
        else {
            panic!("Archive error was not reported");
        };
        assert_eq!(usage.used_bytes, 6);
        assert_eq!(path, fixture.0.join("build/foc.hex"));
        assert!(path.is_file());
        assert_eq!(fs::read(root).unwrap(), b"occupied");
    }
}
