use super::{Workbench, jobs::Outcome};
use crate::gui;
use crate::navigation::ConfigPage;
use abd_core::*;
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

#[derive(Clone)]
pub enum Action {
    New,
    Open,
    OpenRecent(PathBuf),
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
                self.message(abd_core::tr!("workbench.project_created"), false);
            }
            Action::Quit => {
                self.close_confirmed = true;
                ctx.quit();
            }
            Action::Open => self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                abd_core::tr!("project.open"),
                None,
                None,
                || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_title(abd_core::tr!("workbench.open_project_title"))
                        .add_filter(abd_core::tr!("workbench.project_file_type"), &["json"])
                        .pick_file()
                    else {
                        return Outcome::Cancelled;
                    };
                    match crate::store::load_project(&path) {
                        Ok(p) => Outcome::Loaded(path, Box::new(p)),
                        Err(e) => Outcome::Failed(e),
                    }
                },
            ),
            Action::OpenRecent(path) => self.jobs.spawn(
                crate::navigation::Mode::Configure,
                ctx,
                abd_core::tr!("project.open"),
                None,
                None,
                move || match crate::store::load_project(&path) {
                    Ok(p) => Outcome::Loaded(path, Box::new(p)),
                    Err(e) => Outcome::Failed(e),
                },
            ),
        }
    }

    pub fn replace_project(&mut self, mut project: Project, path: Option<PathBuf>, dirty: bool) {
        project.ensure_configuration();
        if !self.build.toolchains.is_empty()
            && let Some(config) = project.configuration.as_mut()
        {
            rtcode::select_toolchain(&mut config.0, &self.build.toolchains);
        }
        let mcu = project.document()["target"]["mcu"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let target = abd_core::jlink::Target::for_mcu(&mcu);
        if !self.connected() && self.runtime.jlink.target != target {
            self.runtime.jlink.target = target;
            self.select_runtime_transport();
        }
        self.build.flash.options.device = target.device().into();
        if self.smoke_seconds.is_none()
            && let Some(ref p) = path
            && let Ok(recent) = crate::store::record_recent_project(p)
        {
            self.recent_projects = recent;
        }
        self.configuration.replace(project, path, dirty);
        self.sync_motor_geometry();
        self.remember_project_on_exit = true;
        self.goto_page(ConfigPage::Overview);
        self.build.environment_checked_mcu = None;
        self.build.environment_checks = None;
        self.build.last_error = None;
        self.build.deployment_error = None;
        self.build.firmware_hex = None;
        self.build.symbols.clear();
        self.build.firmware_digest = None;
        self.build.firmware_usage = None;
        self.gui.data_mut(|d| {
            let key = gui::Id::new("project-unit-epoch");
            let next = d.get_temp::<u64>(key).unwrap_or(0).wrapping_add(1);
            d.insert_temp(key, next);
        });
        self.refresh_firmware_history();
        self.restore_matching_firmware();
    }

    pub fn save(&mut self, ctx: &gui::Context) {
        if self.after_save.is_some()
            && self.busy()
            && let Some(path) = self.configuration.path.clone()
        {
            match crate::store::save_project(&path, &self.configuration.project) {
                Ok(()) => {
                    if self.smoke_seconds.is_none()
                        && let Ok(recent) = crate::store::record_recent_project(&path)
                    {
                        self.recent_projects = recent;
                    }
                    let project = self.configuration.project.clone();
                    self.configuration.saved(path, project);
                    if let Some(action) = self.after_save.take() {
                        self.perform(action, ctx);
                    }
                }
                Err(error) => {
                    self.after_save = None;
                    self.message(error, true);
                }
            }
            return;
        }
        if self.busy() {
            return;
        }
        let project = self.configuration.project.clone();
        let path = self.configuration.path.clone();
        self.jobs.spawn(
            crate::navigation::Mode::Configure,
            ctx,
            abd_core::tr!("project.save"),
            None,
            None,
            move || {
                let path = path.or_else(|| {
                    rfd::FileDialog::new()
                        .set_title(abd_core::tr!("workbench.save_project_title"))
                        .set_file_name("project.foc.json")
                        .add_filter(abd_core::tr!("workbench.project_json"), &["json"])
                        .save_file()
                });
                let Some(path) = path else {
                    return Outcome::Cancelled;
                };
                match crate::store::save_project(&path, &project) {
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
        let files = match rtcode::configuration_bundle(&self.configuration.project) {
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
            abd_core::tr!("build.export_bundle"),
            None,
            None,
            move || {
                let Some(parent) = rfd::FileDialog::new()
                    .set_title(abd_core::tr!("workbench.choose_export_directory"))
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
                    return Outcome::Failed(abd_core::diagnostics::io_error(
                        "创建导出目录",
                        &folder,
                        &e,
                    ));
                }
                for file in files {
                    if let Err(e) =
                        crate::store::write_atomic(&folder.join(file.name), file.contents.as_bytes())
                    {
                        return Outcome::Failed(abd_core::tr!("workbench.export_failed", error = e));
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

    pub fn warning_count(&self) -> usize {
        self.configuration
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .count()
    }

    pub(super) fn project_changed(&mut self, before: &Project) {
        self.build.last_error = None;
        self.build.deployment_error = None;
        let old_mcu = before.document()["target"]["mcu"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let new_mcu = self.configuration.project.document()["target"]["mcu"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if old_mcu != new_mcu {
            self.build.environment_checked_mcu = None;
            self.build.environment_checks = None;
            if !self.build.toolchains.is_empty()
                && let Some(config) = self.configuration.project.configuration.as_mut()
            {
                rtcode::select_toolchain(&mut config.0, &self.build.toolchains);
            }
            let target = abd_core::jlink::Target::for_mcu(&new_mcu);
            if !self.connected() && self.runtime.jlink.target != target {
                self.runtime.jlink.target = target;
                self.select_runtime_transport();
            }
            self.build.flash.options.device = target.device().into();
        }
        self.configuration.changed(before);
        self.sync_motor_geometry();
        if self.build.firmware_digest.as_deref()
            != Some(crate::store::firmware::fingerprint(&self.configuration.project).as_str())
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
