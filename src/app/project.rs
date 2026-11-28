use super::{Workbench, jobs::Outcome};
use crate::navigation::ConfigPage;
use eframe::egui;
use rtcore::*;
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub enum Action {
    New,
    Open,
    Quit,
}

impl Workbench {
    pub fn request_action(&mut self, action: Action, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        if self.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    pub fn perform(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::New => {
                self.replace_project(Project::reference_new(), None, true);
                self.message(rtcore::tr!("workbench.project_created"), false);
            }
            Action::Quit => {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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

    pub fn replace_project(&mut self, mut project: Project, path: Option<PathBuf>, dirty: bool) {
        project.ensure_configuration();
        self.saved_digest = if dirty {
            String::new()
        } else {
            project.digest()
        };
        self.project = project;
        self.dirty = self.project.digest() != self.saved_digest;
        self.path = path;
        self.remember_project_on_exit = true;
        self.issues = validate(&self.project);
        self.goto_page(ConfigPage::Overview);
        self.firmware_hex = None;
        self.firmware_digest = None;
        self.firmware_usage = None;
        self.refresh_firmware_history();
        self.restore_matching_firmware();
    }

    pub fn save(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let project = self.project.clone();
        let path = self.path.clone();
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
                    Ok(()) => Outcome::Saved(path, project.digest()),
                    Err(e) => Outcome::Failed(e),
                }
            },
        );
    }

    pub fn export_bundle(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let files = match codeforge::configuration_bundle(&self.project) {
            Ok(files) => files,
            Err(e) => {
                self.message(e, true);
                return;
            }
        };
        let revision = self.project.revision;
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

    pub fn export_csv(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let archive = self.history.meta();
        let range = self.scope_view.range;
        let buffer = self.visible_samples();
        let window = self
            .scope_view
            .range
            .map(|range| rtscope::window_indices(buffer, range))
            .unwrap_or(0..buffer.len());
        let samples: Vec<Sample> = buffer.range(window).cloned().collect();
        let signals = self.scope_signals.items().to_vec();
        if samples.is_empty() || signals.is_empty() {
            self.runtime_message(rtcore::tr!("workbench.no_window_samples"), true);
            return;
        }
        self.jobs.spawn(
            crate::navigation::Mode::Operate,
            ctx,
            rtcore::tr!("operation.export_csv"),
            None,
            None,
            move || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(rtcore::tr!("workbench.export_waveform_title"))
                    .set_file_name("scope-window.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                else {
                    return Outcome::Cancelled;
                };
                let result = if let Some(meta) = archive {
                    rtstore::scope_history::export_csv(
                        &meta.path,
                        &path,
                        range.unwrap_or((meta.start, meta.end)),
                        &signals,
                    )
                } else {
                    rtstore::write_atomic(
                        &path,
                        rtscope::csv_selected(&samples, &signals).as_bytes(),
                    )
                };
                match result {
                    Ok(()) => Outcome::Exported(path),
                    Err(e) => Outcome::Failed(e),
                }
            },
        );
    }
}
