use super::{Workbench, jobs::Outcome};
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
                match codeforge::layer_packages::selection(&path, &layer) {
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
        self.configuration.issues = rtcore::validate(&self.configuration.project);
        self.message(
            format!(
                "已选择{}编译包 {version}",
                codeforge::layer_packages::LAYERS
                    .iter()
                    .find(|(id, _)| *id == layer)
                    .map_or("", |(_, title)| title)
            ),
            false,
        );
    }
}
