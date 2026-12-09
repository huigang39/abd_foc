use super::chain::fixed_fields;
use crate::gui;
use crate::views::form::{self, fields, module_fields};
use abd_core::configuration::{self as c, Configuration, items, string};
use serde_json::json;

pub(super) fn view(ui: &mut gui::Ui, config: &mut Configuration) {
    module_fields(ui, config, "alg-current", &["bandwidthHz", "decoupling"]);
    module_fields(ui, config, "bsp-peripherals", &["currentLoopDivider"]);
    fixed_fields(ui, config, "angle_delay");

    let mut angle_source = c::firmware_field(
        &config.0,
        "alg-feedback",
        c::field("alg-feedback", "angleSource"),
    );
    let children = config.parameters("alg-observer")["children"].clone();
    let compiled = |kind: &str| {
        items(&children)
            .iter()
            .any(|child| child["type"] == kind && child["compiled"] == true)
    };
    let encoder_device = |capability: &str, prefix: &str| -> Option<String> {
        let drivers = config.parameters("bsp-drivers");
        if drivers[capability] != "present" {
            return None;
        }
        let model = string(&drivers[format!("{prefix}Model")]);
        items(&c::catalog()["devices"])
            .iter()
            .find(|device| {
                items(&device["aliases"])
                    .iter()
                    .any(|alias| c::label(alias) == model)
            })
            .map(|device| c::label(&device["title"]).to_owned())
            .or_else(|| {
                Some(if model.is_empty() {
                    "编码器".into()
                } else {
                    model.into()
                })
            })
    };
    let encoder_name = encoder_device("encoderCapability", "motorEncoder")
        .or_else(|| encoder_device("outputEncoderCapability", "outputEncoder"));
    let mut options: Vec<_> = items(&angle_source["options"])
        .iter()
        .filter(|option| match string(&option["value"]) {
            "encoder" => encoder_name.is_some(),
            "smo" => compiled("smo"),
            "flux" => compiled("flux"),
            "observer" => false,
            _ => true,
        })
        .cloned()
        .collect();
    if let Some(name) = encoder_name
        && let Some(option) = options.iter_mut().find(|o| o["value"] == "encoder")
    {
        option["label"] = json!(name);
    }
    let stored = string(&config.parameters("alg-feedback")["angleSource"]);
    if !stored.is_empty()
        && stored != "unselected"
        && !options.iter().any(|o| o["value"] == json!(stored))
    {
        let mut unavailable = items(&c::field("alg-feedback", "angleSource")["options"])
            .iter()
            .find(|option| option["value"] == stored)
            .cloned()
            .unwrap_or_else(|| json!({"value":stored,"label":stored}));
        unavailable["label"] = json!(format!("{}（未配置）", c::label(&unavailable["label"])));
        unavailable["disabled"] = json!(true);
        options.push(unavailable);
    }
    angle_source["options"] = json!(options);
    fields(
        ui,
        "alg-feedback-angle-source",
        &json!([angle_source]),
        config.parameters_mut("alg-feedback"),
        &form::saved(ui)["configuration"]["instances"]["alg-feedback"]["parameters"],
    );
}
