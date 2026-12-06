use super::{Workbench, jobs::Outcome};
use crate::gui;
use crate::navigation::ConfigPage;
use rtcore::*;
use std::path::PathBuf;
use std::sync::Arc;



pub(crate) struct ProjectSession {
    pub project: Project,
    pub issues: Vec<Issue>,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    saved_digest: String,
    pub saved_values: Arc<serde_json::Value>,
}

impl ProjectSession {
    pub(super) fn new(mut project: Project, path: Option<PathBuf>, dirty: bool) -> Self {
        project.ensure_configuration();
        let saved_digest = if dirty {
            String::new()
        } else {
            project.digest()
        };
        Self {
            saved_values: Arc::new(serde_json::to_value(&project).unwrap()),
            dirty: project.digest() != saved_digest,
            issues: validate(&project),
            project,
            path,
            saved_digest,
        }
    }

    fn replace(&mut self, project: Project, path: Option<PathBuf>, dirty: bool) {
        *self = Self::new(project, path, dirty);
    }

    pub(super) fn saved(&mut self, path: PathBuf, project: Project) {
        self.path = Some(path);
        self.saved_digest = project.digest();
        self.saved_values = Arc::new(serde_json::to_value(project).unwrap());

        self.refresh_dirty();
    }

    pub(super) fn refresh_dirty(&mut self) {
        self.dirty = self.project.digest() != self.saved_digest;
    }

    fn changed(&mut self, before: &Project) {
        if self.project.control.mode != before.control.mode
            && let Some(config) = self.project.configuration.as_mut()
        {
            config.0["operation"]["mode"] = serde_json::json!(self.project.control.mode.key());
            config.set_parameter(
                "app-control",
                "activeMode",
                serde_json::json!(self.project.control.mode.design_mode()),
            );
        }
        self.project.sync_configuration();
        self.project.revision += 1;
        self.issues = validate(&self.project);
        self.dirty = self.project.digest() != self.saved_digest;
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    New,
    Open,
    Quit,
    InstallUpdate,
}

impl Workbench {
    pub fn request_action(&mut self, action: Action, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        if self.configuration.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    pub fn perform(&mut self, action: Action, ctx: &gui::Context) {
        match action {
            Action::InstallUpdate => self.install_app_update(ctx),
            Action::New => {
                self.replace_project(Project::reference_new(), None, true);
                self.message(rtcore::tr!("workbench.project_created"), false);
            }
            Action::Quit => {
                self.close_confirmed = true;
                ctx.quit();
            }
            Action::Open => self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                rtcore::tr!("project.open"),
                None,
                None,
                || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_title(rtcore::tr!("workbench.open_project_title"))
                        .add_filter(rtcore::tr!("workbench.project_file_type"), &["json"])
                        .pick_file()
                    else {
                        return Outcome::Cancelled;
                    };
                    match rtstore::load_project(&path) {
                        Ok(p) => Outcome::Loaded(path, Box::new(p)),
                        Err(e) => Outcome::Failed(e),
                    }
                },
            ),
        }
    }

    pub fn replace_project(&mut self, project: Project, path: Option<PathBuf>, dirty: bool) {
        self.configuration.replace(project, path, dirty);
        self.remember_project_on_exit = true;
        self.goto_page(ConfigPage::Overview);
        self.build.firmware_hex = None;
        self.build.symbols.clear();
        self.build.firmware_digest = None;
        self.build.firmware_usage = None;
        self.refresh_firmware_history();
        self.restore_matching_firmware();
    }

    pub fn save(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        let project = self.configuration.project.clone();
        let path = self.configuration.path.clone();
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            rtcore::tr!("project.save"),
            None,
            None,
            move || {
                let path = path.or_else(|| {
                    rfd::FileDialog::new()
                        .set_title(rtcore::tr!("workbench.save_project_title"))
                        .set_file_name("project.foc.json")
                        .add_filter(rtcore::tr!("workbench.project_json"), &["json"])
                        .save_file()
                });
                let Some(path) = path else {
                    return Outcome::Cancelled;
                };
                match rtstore::save_project(&path, &project) {
                    Ok(()) => Outcome::Saved(path, Box::new(project)),
                    Err(e) => Outcome::Failed(e),
                }
            },
        );
    }

    pub fn export_bundle(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        let files = match codeforge::configuration_bundle(&self.configuration.project) {
            Ok(files) => files,
            Err(e) => {
                self.message(e, true);
                return;
            }
        };
        let revision = self.configuration.project.revision;
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            rtcore::tr!("build.export_bundle"),
            None,
            None,
            move || {
                let Some(parent) = rfd::FileDialog::new()
                    .set_title(rtcore::tr!("workbench.choose_export_directory"))
                    .pick_folder()
                else {
                    return Outcome::Cancelled;
                };
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let folder = parent.join(format!("foc-config-r{revision}-{stamp}"));
                if let Err(e) = std::fs::create_dir(&folder) {
                    return Outcome::Failed(rtcore::diagnostics::io_error(
                        "创建导出目录",
                        &folder,
                        &e,
                    ));
                }
                for file in files {
                    if let Err(e) =
                        rtstore::write_atomic(&folder.join(file.name), file.contents.as_bytes())
                    {
                        return Outcome::Failed(rtcore::tr!("workbench.export_failed", error = e));
                    }
                }
                Outcome::Exported(folder)
            },
        );
    }
}

impl Workbench {
    pub fn error_count(&self) -> usize {
        self.configuration
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count()
    }

    pub(super) fn project_changed(&mut self, before: &Project) {
        self.configuration.changed(before);
        if self.build.firmware_digest.as_deref()
            != Some(rtstore::firmware::fingerprint(&self.configuration.project).as_str())
        {
            self.build.firmware_hex = None;
            self.build.firmware_digest = None;
            self.build.firmware_usage = None;
            self.build.symbols.clear();
            self.restore_matching_firmware();
        }
        self.record_context("project_changed");
    }
}
