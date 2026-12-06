mod modified;
use crate::{gui, widgets as w};
pub(super) use modified::{identities, mark_changed, member, saved, with_saved};
use rtcore::configuration::{self as c, Configuration, items, label, string};
use serde_json::{Value, json};
pub(super) fn section(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    title: &str,
    body: impl FnOnce(&mut gui::Ui),
) {
    let anchor = w::outline_entry(ui, &id, title);
    let t = ui.native.theme();
    let depth_key = gui::Id::new("form-section-depth");
    let depth = ui.data(|d| d.get_temp::<usize>(depth_key)).unwrap_or(0);
    let style = if depth == 0 {
        rtui::Style::column()
            .w_fill()
            .p(14)
            .gap(10)
            .bg(t.surface)
            .border(1, t.border)
            .rounded(8)
    } else {
        rtui::Style::column().w_fill().py(6).gap(8)
    };
    ui.container(style, false, |ui| {
        if depth > 0 {
            ui.separator();
        }
        ui.data_mut(|d| d.insert_temp(depth_key, depth + 1));
        w::Disclosure::new(title)
            .id_salt(id)
            .default_open(true)
            .open(w::outline_targeted(ui, anchor).then_some(true))
            .show(ui, |ui| w::outline_children(ui, anchor, body));
        ui.data_mut(|d| d.insert_temp(depth_key, depth));
    });
}
pub(super) fn text_field(key: &str, title: &str) -> Value {
    json!({"key":key,"label":title,"type":"text"})
}

pub(super) fn number_field(key: &str, title: &str, unit: &str) -> Value {
    json!({"key":key,"label":title,"type":"number","unit":unit})
}

pub(super) fn select_field(key: &str, title: &str, options: Value) -> Value {
    json!({"key":key,"label":title,"type":"select","options":options})
}

pub(super) fn bool_field(key: &str, title: &str) -> Value {
    json!({"key":key,"label":title,"type":"boolean"})
}

pub(super) fn options(values: &[(&str, &str)]) -> Value {
    json!(
        values
            .iter()
            .map(|(value, label)| json!({"value":value,"label":label}))
            .collect::<Vec<_>>()
    )
}

type UnitFamily<'a> = &'a [(&'static str, f64)];

const UNIT_FAMILIES: &[UnitFamily<'static>] = &[
    &[("Hz", 1.0), ("kHz", 1e3), ("MHz", 1e6)],
    &[("ns", 1e-9), ("μs", 1e-6), ("ms", 1e-3), ("s", 1.0)],
    &[("mV", 1e-3), ("V", 1.0)],
    &[("mA", 1e-3), ("A", 1.0)],
    &[("mΩ", 1e-3), ("Ω", 1.0), ("kΩ", 1e3)],
    &[("μH", 1e-6), ("mH", 1e-3), ("H", 1.0)],
    &[("bit/s", 1.0), ("kbit/s", 1e3), ("Mbit/s", 1e6)],
    &[
        ("arcsec", 1.0 / 3600.0),
        ("arcmin", 1.0 / 60.0),
        ("deg", 1.0),
        ("rad", 57.29577951308232),
        ("圈", 360.0),
    ],
    &[
        ("rpm", 1.0),
        ("rad/s", 60.0 / std::f64::consts::TAU),
        ("Hz", 60.0),
        ("deg/s", 1.0 / 6.0),
    ],
];

const UNIT_ALIASES: &[(&str, &str)] = &[
    ("us", "μs"),
    ("uH", "μH"),
    ("µH", "μH"),
    ("N.m", "N·m"),
    ("Ohm", "Ω"),
    ("RPM", "rpm"),
];

pub(super) fn unit_family(unit: &str) -> Option<(UnitFamily<'static>, &'static str, f64)> {
    for family in UNIT_FAMILIES {
        let direct = family.iter().find(|(name, _)| *name == unit);
        let aliased = UNIT_ALIASES
            .iter()
            .find(|(alias, _)| *alias == unit)
            .and_then(|(_, canonical)| family.iter().find(|(name, _)| name == canonical));
        if let Some(&(name, factor)) = direct.or(aliased) {
            return Some((*family, name, factor));
        }
    }
    None
}

fn family_factor(family: UnitFamily<'_>, unit: &str) -> f64 {
    family
        .iter()
        .find(|(name, _)| *name == unit)
        .map(|(_, factor)| *factor)
        .unwrap_or(1.0)
}

fn is_clock_field(key: &str) -> bool {
    key == "oscillatorHz" || key == "clockHz" || key.ends_with("ClockHz")
}

pub(super) fn begin_form(ui: &gui::Ui) {
    ui.data_mut(|d| d.insert_temp(gui::Id::new("form-active"), true));
}
pub(super) fn grid(ui: &mut gui::Ui, id: impl std::hash::Hash, body: impl FnOnce(&mut gui::Ui)) {
    ui.container(rtui::Style::column().w_fill().max_w(1120), false, |ui| {
        let columns = if ui.available_width() >= 920.0 { 2 } else { 1 };
        gui::Grid::new(id).num_columns(columns).show(ui, body);
    });
}
pub(super) fn fields(
    ui: &mut gui::Ui,
    id: &str,
    definitions: &Value,
    values: &mut Value,
    baseline: &Value,
) {
    ui.push_id(id, |ui| {
        let count = items(definitions).iter().filter(|field| c::field_visible(field, values)).count();
        let render_fields = |ui: &mut gui::Ui| {
            for field in items(definitions) {
                if c::field_visible(field, values) {
                    field_row(ui, field, values, baseline);
                }
            }
        };
        if count <= 1 {
            let mut render_fields = render_fields;
            render_fields(ui);
        } else {
            grid(ui, "fields", render_fields);
        }
    });
}
fn field_row(ui: &mut gui::Ui, field: &Value, values: &mut Value, baseline: &Value) {
    let key = string(&field["key"]);
    let mut value = values
        .get(key)
        .cloned()
        .unwrap_or_else(|| field["defaultValue"].clone());
    let before = value.clone();
    let saved = baseline.get(key).unwrap_or(&field["defaultValue"]);
    let flux_units =
        rtcore::units::flux_wb_per_vrms_krpm(values["polePairs"].as_f64().unwrap_or(0.))
            .map(|factor| [("Wb", 1.0), ("Vrms/krpm", factor)]);
    let family = if matches!(string(&field["type"]), "number" | "integer" | "range") {
        if key == "fluxWb" {
            flux_units
                .as_ref()
                .map(|units| (units.as_slice(), "Wb", 1.0))
        } else if field["unit"] == "ms" {
            Some((&[("ms", 1e-3), ("s", 1.0)][..], "ms", 1e-3))
        } else {
            unit_family(label(&field["unit"]))
        }
    } else {
        None
    };
    let unit_id = ui.id().with(("unit", key));
    let mut unit = family.map(|(_, default, _)| {
        ui.data(|d| d.get_temp::<String>(unit_id))
            .filter(|unit| family.is_some_and(|(f, _, _)| f.iter().any(|(name, _)| *name == unit)))
            .unwrap_or_else(|| {
                if default == "Hz" && is_clock_field(key) {
                    "MHz".into()
                } else {
                    default.into()
                }
            })
    });
    let scale = field["scale"].as_f64().unwrap_or(1.0)
        * match (family, unit.as_deref()) {
            (Some((f, _, base)), Some(unit)) => family_factor(f, unit) / base,
            _ => 1.0,
        };
    let boolean_changed = field["type"] == "boolean" && !modified::equivalent(&value, saved);
    w::field_modified(ui, label(&field["label"]), boolean_changed, |ui| {
        ui.horizontal(|ui| {
            let style = rtui::Style::column().w_fill().min_w(40).rounded(6);
            ui.container(style, false, |ui| {
                ui.push_id(key, |ui| {
                    let response = match string(&field["type"]) {
                        "boolean" => {
                            let mut v = value.as_bool().unwrap_or(false);
                            let r = gui::Response::new(
                                ui.native
                                    .toggle(&mut v, "")
                                    .aria_label(label(&field["label"]))
                                    .response(),
                                ui.ctx(),
                            );
                            if r.changed() {
                                value = json!(v);
                            }
                            r
                        }
                        "select" => choice(ui, key, &mut value, &field["options"]),
                        "readonly" => {
                            let mut text = if value.is_null() {
                                "—".into()
                            } else {
                                value
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| value.to_string())
                            };
                            let r = ui
                                .native
                                .text_input(&mut text)
                                .read_only()
                                .w_fill()
                                .response();
                            gui::Response::new(r, ui.ctx())
                        }
                        "multiselect" => {
                            let mut selected = items(&value).to_vec();
                            let r = w::combo(key)
                                .close_behavior(gui::PopupCloseBehavior::CloseOnClickOutside)
                                .selected_text(format!("选择项目 · 已选 {}", selected.len()))
                                .show_ui(ui, |ui| {
                                    for option in items(&field["options"]) {
                                        let mut checked = selected.contains(&option["value"]);
                                        let r = ui
                                            .add_enabled_ui(
                                                checked || option["disabled"] != true,
                                                |ui| {
                                                    gui::Response::new(ui.native.checkbox(&mut checked, label(&option["label"])).response(), ui.ctx())
                                                },
                                            )
                                            .inner;
                                        if r.changed() {
                                            if checked {
                                                selected.push(option["value"].clone());
                                            } else {
                                                selected.retain(|v| v != &option["value"]);
                                            }
                                        }
                                    }
                                })
                                .response;
                            if selected != items(&value) {
                                value = json!(selected);
                            }
                            r
                        }
                        "number" | "integer" => numeric(ui, key, &mut value, field, scale),
                        "range" => range_input(ui, key, &mut value, scale),
                        _ => {
                            let mut text = string(&value).to_owned();
                            let r = ui.add(
                                gui::TextEdit::singleline(&mut text)
                                    .hint_text(label(&field["placeholder"])),
                            );
                            if r.changed() {
                                value = json!(text);
                            }
                            r
                        }
                    };
                    {
                        let same_set = field["type"] == "multiselect"
                            && value
                                .as_array()
                                .zip(saved.as_array())
                                .is_some_and(|(a, b)| {
                                    a.len() == b.len() && a.iter().all(|v| b.contains(v))
                                });
                        if !same_set && field["type"] != "boolean" {
                            mark_changed(ui, &response, &value, saved);
                        }
                    }
                    let description = label(&field["description"]);
                    if !description.is_empty() {
                        ui.tooltip(&response, description);
                    }
                });
            });
            if family.is_some() || !label(&field["unit"]).is_empty() {
                let unit_width = family.map_or(76.0, |(units, _, _)| {
                    let longest = units.iter().map(|(unit, _)| unit.chars().count()).max().unwrap_or(1);
                    (longest as f32 * 8.0 + 32.0).clamp(72.0, 116.0)
                });
                ui.container(
                    rtui::Style::column().w(unit_width).h(crate::theme::CONTROL_HEIGHT).justify_center(),
                    false,
                    |ui| {
                        if let (Some((family, _, _)), Some(unit)) = (family, unit.as_mut()) {
                            let response = w::combo(unit_id)
                                .selected_text(unit.as_str())
                                .show_ui(ui, |ui| {
                                    for (name, _) in family {
                                        ui.selectable_value(unit, (*name).into(), *name);
                                    }
                                })
                                .response;
                            if key == "fluxWb" {
                                response
                                    .on_hover_text("线间反电动势有效值 / 机械转速；按电机极对数换算。");
                            }
                            ui.data_mut(|d| d.insert_temp(unit_id, unit.clone()));
                        } else {
                            let unit = label(&field["unit"]);
                            ui.container(rtui::Style::row().w_fill().px(10), false, |ui| {
                                ui.weak(if matches!(unit, "N·m/A" | "N.m/A") { "Nm/A" } else { unit });
                            });
                        }
                    },
                );
            }
        });
    });
    if value != before {
        values[key] = value;
        ui.native.request_repaint();
    }
}
#[derive(Clone)]
struct Draft {
    source: Value,
    text: String,
    focused: bool,
}
pub(super) fn display_number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if (-6..10).contains(&exponent) {
        let decimals = (9 - exponent).max(0) as usize;
        let text = format!("{value:.decimals$}");
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        }
    } else {
        format!("{value:.9e}")
    }
}

pub(super) fn numeric(
    ui: &mut gui::Ui,
    key: &str,
    value: &mut Value,
    field: &Value,
    scale: f64,
) -> gui::Response {
    let id = ui.id().with(("number", key, scale.to_bits()));
    let display = value
        .as_f64()
        .map(|v| display_number(v / scale))
        .unwrap_or_default();
    let mut draft = ui
        .data(|d| d.get_temp::<Draft>(id))
        .filter(|d| d.focused && d.source == *value)
        .map(|d| d.text)
        .unwrap_or(display);
    let response = ui.add(gui::TextEdit::singleline(&mut draft).hint_text("—"));
    if response.changed() {
        let trimmed = draft.trim();
        let number = trimmed
            .strip_prefix("0x")
            .map(|v| u64::from_str_radix(v, 16).ok().map(|v| v as f64))
            .unwrap_or_else(|| trimmed.parse::<f64>().ok());
        *value = number
            .filter(|v| v.is_finite() && (field["type"] != "integer" || v.fract() == 0.0))
            .map(|v| {
                let scaled = v * scale;
                if field["type"] == "integer" && scaled.fract() == 0.0
                    && scaled >= i64::MIN as f64 && scaled < i64::MAX as f64 {
                    json!(scaled as i64)
                } else {
                    json!(scaled)
                }
            })
            .unwrap_or(Value::Null);
    }
    ui.data_mut(|d| {
        d.insert_temp(
            id,
            Draft {
                source: value.clone(),
                text: draft,
                focused: response.has_focus(),
            },
        )
    });
    response
}
fn range_input(ui: &mut gui::Ui, key: &str, value: &mut Value, scale: f64) -> gui::Response {
    let stored = string(value);
    let (min, max) = stored.split_once('-').unwrap_or((stored, ""));
    let mut min = min
        .trim()
        .parse::<f64>()
        .ok()
        .map(|v| json!(v))
        .unwrap_or(Value::Null);
    let mut max = max
        .trim()
        .parse::<f64>()
        .ok()
        .map(|v| json!(v))
        .unwrap_or(Value::Null);
    let before = (min.clone(), max.clone());
    let response = ui
        .horizontal(|ui| {
            numeric(
                ui,
                &format!("{key}-min"),
                &mut min,
                &json!({"type":"number"}),
                scale,
            );
            ui.label("—");
            numeric(
                ui,
                &format!("{key}-max"),
                &mut max,
                &json!({"type":"number"}),
                scale,
            )
        })
        .response;
    if before != (min.clone(), max.clone()) {
        *value = json!(format!(
            "{}-{}",
            min.as_f64().map(|v| v.to_string()).unwrap_or_default(),
            max.as_f64().map(|v| v.to_string()).unwrap_or_default()
        ));
    }
    response
}
pub(super) fn choice(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    value: &mut Value,
    options: &Value,
) -> gui::Response {
    let visible = |o: &&Value| {
        o["hidden"] != true
            && !o["value"].is_null()
            && !o["value"]
                .as_str()
                .is_some_and(|s| s.is_empty() || s == "unselected")
    };
    let choices: Vec<_> = items(options).iter().filter(visible).collect();
    if choices.iter().all(|o| o["disabled"] != true) && choices.iter().any(|o| o["value"] == *value)
    {
        let choices: Vec<_> = choices
            .iter()
            .map(|o| (o["value"].clone(), label(&o["label"]).to_owned()))
            .collect();
        let response = ui.native.key(&id, |native| {
            if choices.len() >= 16 {
                native.combobox(value, &choices).w_fill().response()
            } else {
                native.select(value, &choices).w_fill().response()
            }
        });
        return gui::Response::new(response, ui.ctx());
    }
    let selected = items(options)
        .iter()
        .find(|o| o["value"] == *value)
        .map(|o| label(&o["label"]).to_owned())
        .unwrap_or_else(|| {
            if value.is_null() || value == "" || value == "unselected" {
                "—".into()
            } else {
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
            }
        });
    w::combo(id)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for option in items(options) {
                if option["hidden"] == true
                    || option["value"].is_null()
                    || option["value"]
                        .as_str()
                        .is_some_and(|s| s.is_empty() || s == "unselected")
                {
                    continue;
                }
                ui.add_enabled_ui(option["disabled"] != true, |ui| {
                    ui.selectable_value(value, option["value"].clone(), label(&option["label"]))
                });
            }
        })
        .response
}
pub(super) fn module_fields(
    ui: &mut gui::Ui,
    config: &mut Configuration,
    module_id: &str,
    keys: &[&str],
) {
    let mcu = string(&config.0["target"]["mcu"]).to_owned();
    let definitions = items(&c::module(module_id)["params"])
        .iter()
        .filter(|field| {
            if keys.is_empty() {
                field["hidden"] != true
            } else {
                keys.contains(&string(&field["key"]))
            }
        })
        .map(|field| {
            let mut field = c::firmware_field(&config.0, module_id, field);
            if !keys.is_empty() {
                field["hidden"] = json!(false);
            }
            let choices =
                &c::mcu_definition(&mcu)["moduleOptions"][module_id][string(&field["key"])];
            if choices.is_array() {
                field["type"] = json!("select");
                field["options"] = choices.clone();
            }
            field
        })
        .collect::<Vec<_>>();
    fields(
        ui,
        module_id,
        &json!(definitions),
        config.parameters_mut(module_id),
        &saved(ui)["configuration"]["instances"][module_id]["parameters"],
    );
}

pub(super) fn unique_id(items: &[Value], prefix: &str) -> String {
    (1..)
        .map(|index| format!("{prefix}-{index}"))
        .find(|id| !items.iter().any(|v| v["id"] == *id))
        .unwrap()
}
