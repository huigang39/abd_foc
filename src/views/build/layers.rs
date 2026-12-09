use crate::{app::Workbench, gui, widgets as w};

impl Workbench {
    pub(super) fn layer_packages(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let available = !self.busy() && !self.connected();
        let supported = abd_core::platforms::for_project(self.configuration.project.document())
            .is_some_and(|platform| platform.backend == abd_core::platforms::Backend::Stm32h745);
        if !supported {
            return;
        }
        w::Disclosure::new("分层版本").show(ui, |ui| {
            ui.add_enabled_ui(available, |ui| {
                for (layer, title) in rtcode::layer_packages::LAYERS {
                    let selected = self.configuration.project.document()["build"]["layerPackages"]
                        [layer]
                        .clone();
                    let saved =
                        crate::views::form::saved(ui)["configuration"]["build"]["layerPackages"]
                            [layer]
                            .clone();
                    w::field_modified(ui, title, selected != saved, |ui| {
                        let label = if selected.is_null() {
                            "源代码编译".to_owned()
                        } else {
                            format!("编译包 · {}", selected["version"].as_str().unwrap_or(""))
                        };
                        gui::ComboBox::from_id_salt(("layer-package", layer))
                            .selected_text(label)
                            .width(ui.available_width())
                            .show_ui(ui, |ui| {
                                if ui
                                    .native
                                    .menu_item("源代码编译")
                                    .option()
                                    .selected(selected.is_null())
                                    .response()
                                    .clicked()
                                    && let Some(packages) =
                                        self.configuration.project.configuration.as_mut().and_then(
                                            |c| c.0["build"]["layerPackages"].as_object_mut(),
                                        )
                                {
                                    packages.remove(layer);
                                }
                                if ui.native.menu_item("选择编译包…").response().clicked() {
                                    self.select_layer_package(layer, ctx);
                                }
                            })
                            .response
                            .on_hover_text(selected["path"].as_str().unwrap_or(""));
                    });
                }
            });
        });
    }
}


