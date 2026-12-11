use super::chain::editor;
use crate::views::form;
use crate::{gui, widgets as w};
use abd_core::configuration::{self as c, Configuration, items};
use serde_json::json;

pub(super) fn view(ui: &mut gui::Ui, config: &mut Configuration) {
    let saved = form::saved(ui);
    let mut remove = false;
    if abd_core::sensorless::selection(&config.0) != "none" {
        w::removable_section(
            ui,
            "sensorless-startup",
            "无感",
            14.0,
            &mut remove,
            |ui, remove| {
                if remove {
                    return;
                }
                let before = abd_core::sensorless::selection(&config.0).to_owned();
                form::fields(
                    ui,
                    "sensorless-observer",
                    &json!([form::select_field(
                        "sensorlessObserver",
                        "观测器",
                        form::options(&[("flux", "磁链"), ("smo", "滑模")])
                    )]),
                    config.parameters_mut("algo-observer"),
                    &saved["configuration"]["instances"]["algo-observer"]["parameters"],
                );
                let kind =
                    c::string(&config.parameters("algo-observer")["sensorlessObserver"]).to_owned();
                if kind != before
                    && let Err(error) = abd_core::sensorless::select(&mut config.0, &kind) {
                        ui.label(error);
                        return;
                    }
                if !matches!(kind.as_str(), "flux" | "smo") {
                    return;
                }
                let p = config.parameters_mut("algo-observer");
                let defaults = json!({"sensorlessStartup":"forced",
            "startupCurrentA":1.2,"handoffElectricalHz":20,"startupAccelerationHzS":10,"handoffTimeMs":500,
            "hfiFrequencyHz":2000,"hfiVoltageV":1,"hfiPolarityCurrentA":0.5});
                for (key, value) in defaults.as_object().unwrap() {
                    if p[key].is_null() {
                        p[key] = value.clone();
                    }
                }
                let mut fields = vec![form::select_field(
                    "sensorlessStartup",
                    "低速启动",
                    form::options(&[("forced", "强拖"), ("hfi", "高频注入")]),
                )];
                if p["sensorlessStartup"] != "hfi" {
                    fields.push(form::number_field("startupCurrentA", "强拖电流", "A"));
                    fields.push(form::number_field(
                        "startupAccelerationHzS",
                        "启动加速度",
                        "Hz/s",
                    ));
                }
                fields.push(form::number_field(
                    "handoffElectricalHz",
                    "切换电频率",
                    "Hz",
                ));
                fields.push(form::number_field("handoffTimeMs", "切换时长", "ms"));
                form::fields(
                    ui,
                    "sensorless",
                    &json!(fields),
                    p,
                    &saved["configuration"]["instances"]["algo-observer"]["parameters"],
                );
                if p["sensorlessStartup"] == "hfi" {
                    let fields = json!([
                        form::number_field("hfiFrequencyHz", "注入频率", "Hz"),
                        form::number_field("hfiVoltageV", "注入电压", "V"),
                        form::number_field("hfiPolarityCurrentA", "极性检测电流", "A")
                    ]);
                    form::fields(
                        ui,
                        "sensorless-hfi",
                        &fields,
                        p,
                        &saved["configuration"]["instances"]["algo-observer"]["parameters"],
                    );
                }
                let Some(child) = p["children"]
                    .as_array_mut()
                    .and_then(|children| children.iter_mut().find(|child| child["type"] == kind))
                else {
                    return;
                };
                let saved_child = form::member(
                    &saved["configuration"]["instances"]["algo-observer"]["parameters"]["children"],
                    &child["id"],
                );
                let definition = c::child_definition("algo-observer", &kind);
                crate::widgets::Disclosure::new(if kind == "flux" { "磁链" } else { "滑模" })
                    .id_salt(("sensorless-parameters", &kind))
                    .body_indent(12.0)
                    .default_open(true)
                    .show(ui, |ui| {
                        form::fields(
                            ui,
                            "observer-parameters",
                            &json!(items(&definition["fields"])),
                            &mut child["parameters"],
                            &saved_child["parameters"],
                        )
                    });
            },
        );
    }
    if remove {
        let _ = abd_core::sensorless::select(&mut config.0, "none");
    }
    editor(ui, config, "algo-observer");
}
