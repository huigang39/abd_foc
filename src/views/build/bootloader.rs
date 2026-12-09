use crate::{app::Workbench, gui, views::form, widgets as w};
use abd_core::configuration::{items, label, mcu_definition, string};
use serde_json::json;

impl Workbench {
    pub(super) fn bootloader_setup(&mut self, ui: &mut gui::Ui) {
        let idle = !self.busy() && !self.connected();
        w::card(ui, "Bootloader", "", |ui| {
            ui.add_enabled_ui(idle, |ui| {
                self.configuration.project.ensure_configuration();
                let configuration = self.configuration.project.configuration.as_mut().unwrap();
                let neo = abd_core::communication::supports_neo_stack(&configuration.0);
                if neo {
                    let stack = |project: &serde_json::Value| {
                        match abd_core::communication::neo_stack(project) {
                            Some("neofsa-cm4") => "neofsa-cm4",
                            Some("generated") if project["build"]["bootloader"]["enabled"] == true => "generated",
                            _ => "unselected",
                        }
                    };
                    let before = stack(&configuration.0);
                    let mut values = json!({"stack":before});
                    let saved = json!({"stack":stack(&form::saved(ui)["configuration"])});
                    form::fields(ui, "bootloader-stack", &json!([
                        form::select_field("stack", "固件方案", form::options(&[
                            ("neofsa-cm4", "复用 neofsa"),
                            ("generated", "生成 ABD-FOC"),
                        ]))
                    ]), &mut values, &saved);
                    if values["stack"] != before {
                        if let Err(error) = abd_core::communication::select_neo_stack(
                            &mut configuration.0, string(&values["stack"]),
                        ) {
                            ui.colored_label(crate::theme::error(ui.ctx()), error);
                        }
                    }
                    let selected = stack(&configuration.0);
                    if selected == "unselected" { return; }
                    let reused = selected == "neofsa-cm4";
                    w::readonly_unit(ui, "Bootloader", if reused { "neofsa" } else { "ABD-FOC" }, "");
                    w::readonly_unit(ui, "CM4 固件", if reused { "neofsa" } else { "ABD-FOC" }, "");
                    w::readonly_unit(ui, "CM7 固件", "ABD-FOC", "");
                    if reused { return; }
                }
                let definition = mcu_definition(string(&configuration.0["target"]["mcu"]));
                let before = configuration.0["build"]["bootloader"].clone();
                let mut values = if before.is_object() {
                    before.clone()
                } else {
                    json!({"enabled":false,"core":definition["cores"][0]["id"],"regions":{}})
                };
                let saved = form::saved(ui)["configuration"]["build"]["bootloader"].clone();
                if !neo {
                    form::fields(
                        ui,
                        "bootloader-enable",
                        &json!([form::bool_field("enabled", "EtherCAT OTA")]),
                        &mut values,
                        &saved,
                    );
                }
                if values["enabled"] == true {
                    w::pill(ui, "新版 Bootloader 尚未完成", crate::theme::warn(ui.ctx()));
                    if items(&definition["cores"]).len() > 1 {
                        let options: Vec<_> = items(&definition["cores"])
                            .iter()
                            .map(|core| json!({"value":core["id"],"label":label(&core["label"])}))
                            .collect();
                        form::fields(
                            ui,
                            "bootloader-core",
                            &json!([form::select_field("core", "运行内核", json!(options))]),
                            &mut values,
                            &saved,
                        );
                    } else {
                        values["core"] = definition["cores"][0]["id"].clone();
                    }
                    for key in ["loader", "journal-a", "journal-b", "package-a", "package-b"] {
                        if !values["regions"][key].is_object() {
                            values["regions"][key] = json!({"bankId":"","sectorIds":[]});
                        }
                    }
                    super::super::selection::flash::bootloader(ui, configuration, &mut values);
                }
                if before.is_object() && before != values
                    || !before.is_object() && values["enabled"] == true
                {
                    configuration.0["build"]["bootloader"] = values;
                }
            });
        });
    }
}
