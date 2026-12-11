mod modified {
    use crate::gui;
    use serde_json::Value;
    use std::sync::Arc;

    fn baseline_id() -> gui::Id {
        gui::Id::new("configuration-save-baseline")
    }

    pub(in crate::views) fn with_saved<R>(
        ui: &mut gui::Ui,
        values: Arc<Value>,
        body: impl FnOnce(&mut gui::Ui) -> R,
    ) -> R {
        let previous = ui.data_mut(|data| {
            let previous = data.get_temp::<Arc<Value>>(baseline_id());
            data.insert_temp(baseline_id(), values);
            previous
        });
        let result = body(ui);
        ui.data_mut(|data| {
            if let Some(previous) = previous {
                data.insert_temp(baseline_id(), previous);
            } else {
                data.remove::<Arc<Value>>(baseline_id());
            }
        });
        result
    }

    pub(in crate::views) fn saved(ui: &gui::Ui) -> Arc<Value> {
        ui.data(|data| data.get_temp::<Arc<Value>>(baseline_id()))
            .unwrap_or_default()
    }

    pub(in crate::views) fn member<'a>(values: &'a Value, id: &Value) -> &'a Value {
        abd_core::configuration::items(values)
            .iter()
            .find(|value| value["id"] == *id)
            .unwrap_or(&Value::Null)
    }

    pub(in crate::views) fn identities(values: &[Value]) -> Value {
        let mut ids: Vec<_> = values
            .iter()
            .map(|value| value.get("id").unwrap_or(value).clone())
            .collect();
        ids.sort_by_key(Value::to_string);
        Value::Array(ids)
    }

    pub(in crate::views) fn equivalent(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a == b || a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equivalent(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(key, a)| b.get(key).is_some_and(|b| equivalent(a, b)))
            }
            _ => a == b,
        }
    }

    pub(in crate::views) fn mark_changed(
        ui: &mut gui::Ui,
        response: &gui::Response,
        value: &Value,
        saved: &Value,
    ) {
        if equivalent(value, saved) || !ui.data(|d| d.get_temp::<Arc<Value>>(baseline_id()).is_some()) {
            return;
        }
        let color = ui.native.theme().accent;
        let label = crate::widgets::field_label(ui).unwrap_or(response.native);
        ui.native.highlight(&label, color);
    }


}

use crate::{gui, widgets as w};
pub(super) use modified::{identities, mark_changed, member, saved, with_saved};
use abd_core::configuration::{self as c, Configuration, items, label, string};
use serde_json::{Value, json};

fn live_errors_id() -> gui::Id {
    gui::Id::new("live-form-errors")
}

pub(crate) fn clear_live_errors(ctx: &gui::Context) {
    ctx.data_mut(|d| d.remove::<Vec<String>>(live_errors_id()));
}

pub(crate) fn live_errors(ctx: &gui::Context) -> Vec<String> {
    ctx.data(|d| d.get_temp::<Vec<String>>(live_errors_id()))
        .unwrap_or_default()
}

fn record_live_error(ui: &mut gui::Ui, message: String) {
    ui.data_mut(|d| {
        let mut list = d.get_temp::<Vec<String>>(live_errors_id()).unwrap_or_default();
        if !list.contains(&message) {
            list.push(message);
        }
        d.insert_temp(live_errors_id(), list);
    });
}
pub(super) fn card<R>(ui: &mut gui::Ui, body: impl FnOnce(&mut gui::Ui) -> R) -> R {
    let t = ui.native.theme();
    ui.container(
        crate::toolkit::Style::column()
            .w_fill()
            .p(14)
            .gap(10)
            .bg(t.surface)
            .border(1, t.border)
            .rounded(8),
        false,
        body,
    )
    .inner
}
pub(super) fn section(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    title: &str,
    body: impl FnOnce(&mut gui::Ui),
) {
    section_with_actions(ui, id, title, |_| {}, body);
}
pub(super) fn section_with_actions(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    title: &str,
    actions: impl FnOnce(&mut gui::Ui),
    body: impl FnOnce(&mut gui::Ui),
) {
    let anchor = w::outline_entry(ui, &id, title);
    let t = ui.native.theme();
    let depth_key = gui::Id::new("form-section-depth");
    let depth = ui.data(|d| d.get_temp::<usize>(depth_key)).unwrap_or(0);
    let style = if depth == 0 {
        crate::toolkit::Style::column()
            .w_fill()
            .p(14)
            .gap(10)
            .bg(t.surface)
            .border(1, t.border)
            .rounded(8)
    } else {
        crate::toolkit::Style::column().w_fill().py(6).gap(8)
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
            .show_with_actions(ui, actions, |ui| w::outline_children(ui, anchor, body));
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
    &[("Hz", 1.0), ("KHz", 1e3), ("MHz", 1e6)],
    &[("ns", 1e-9), ("μs", 1e-6), ("ms", 1e-3), ("s", 1.0)],
    &[("mV", 1e-3), ("V", 1.0), ("KV", 1e3)],
    &[("mA", 1e-3), ("A", 1.0), ("KA", 1e3)],
    &[("mΩ", 1e-3), ("Ω", 1.0), ("KΩ", 1e3), ("MΩ", 1e6)],
    &[("μH", 1e-6), ("mH", 1e-3), ("H", 1.0)],
    &[("bit/s", 1.0), ("Kbit/s", 1e3), ("Mbit/s", 1e6)],
    &[("Hz/s", 1.0), ("KHz/s", 1e3), ("MHz/s", 1e6)],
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
    ("kHz", "KHz"),
    ("kΩ", "KΩ"),
    ("kOhm", "KΩ"),
    ("kbit/s", "Kbit/s"),
    ("kHz/s", "KHz/s"),
    ("kV", "KV"),
    ("kA", "KA"),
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

fn value_magnitude(value: &Value) -> Option<f64> {
    if let Some(n) = value.as_f64() {
        return n.is_finite().then_some(n.abs());
    }
    if let Some(arr) = value.as_array() {
        let mut max: Option<f64> = None;
        for item in arr {
            if let Some(n) = item.as_f64().filter(|n| n.is_finite()) {
                max = Some(max.map_or(n.abs(), |m| m.max(n.abs())));
            }
        }
        return max;
    }
    None
}

fn auto_default_unit<'a>(
    family: UnitFamily<'a>,
    default_unit: &'a str,
    base_factor: f64,
    key: &str,
    value: &Value,
    field_scale: f64,
) -> &'a str {
    let scale = if field_scale.is_finite() && field_scale > 0.0 {
        field_scale
    } else {
        1.0
    };
    if let Some(mag) = value_magnitude(value)
        && mag > 0.0
    {
        let si_mag = (mag / scale) * base_factor;
        if si_mag >= 1e6
            && let Some((name, _)) = family
                .iter()
                .find(|(name, f)| (*f - 1e6).abs() < 1e-3 && name.starts_with('M'))
        {
            return name;
        }
        if si_mag >= 1e3
            && let Some((name, _)) = family
                .iter()
                .find(|(name, f)| (*f - 1e3).abs() < 1e-3 && name.starts_with('K'))
        {
            return name;
        }
    }
    if default_unit == "Hz" && is_clock_field(key) {
        return "MHz";
    }
    default_unit
}

pub(super) fn begin_form(ui: &gui::Ui) {
    ui.data_mut(|d| d.insert_temp(gui::Id::new("form-active"), true));
}
fn field_control_width(field: &Value, values: &Value) -> f32 {
    let key = string(&field["key"]);
    let current = values.get(key).unwrap_or(&field["defaultValue"]);
    match string(&field["type"]) {
        "select" | "multiselect" => {
            let mut max_w = w::FORM_SELECT_WIDTH;
            for opt in items(&field["options"]) {
                if opt["hidden"] != true && opt["value"] != "unselected" {
                    max_w = max_w.max(w::control_text_width(label(&opt["label"])));
                }
            }
            if let Some(s) = current.as_str()
                && !s.is_empty()
                && s != "unselected"
            {
                max_w = max_w.max(w::control_text_width(s));
            }
            max_w
        }
        "text" | "readonly" => current
            .as_str()
            .map(w::control_text_width)
            .unwrap_or(w::FORM_SELECT_WIDTH)
            .max(w::FORM_SELECT_WIDTH),
        _ => w::FORM_INPUT_WIDTH,
    }
}
pub(super) fn grid(ui: &mut gui::Ui, id: impl std::hash::Hash, body: impl FnOnce(&mut gui::Ui)) {
    grid_with_min_col(ui, id, 450.0, 2, body);
}
fn grid_with_min_col(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    min_col_width: f32,
    item_count: usize,
    body: impl FnOnce(&mut gui::Ui),
) {
    let grid_key = gui::Id::new("in-form-grid");
    let nested = ui.data(|d| d.get_temp::<bool>(grid_key)).unwrap_or(false);
    ui.container(crate::toolkit::Style::column().w_fill(), false, |ui| {
        let avail = ui.available_width();
        let can_two_cols = !nested
            && item_count >= 2
            && (avail - 28.0) * 0.5 >= min_col_width.max(436.0);
        let columns = if can_two_cols { 2 } else { 1 };
        ui.data_mut(|d| d.insert_temp(grid_key, true));
        gui::Grid::new(id).num_columns(columns).show(ui, body);
        ui.data_mut(|d| d.insert_temp(grid_key, nested));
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
        let nested = ui
            .data(|d| d.get_temp::<bool>(gui::Id::new("in-form-grid")))
            .unwrap_or(false);
        let visible_defs: Vec<_> = items(definitions)
            .iter()
            .filter(|field| c::field_visible(field, values))
            .cloned()
            .collect();
        let max_ctrl_w = visible_defs
            .iter()
            .map(|f| field_control_width(f, values))
            .fold(w::FORM_INPUT_WIDTH, f32::max);
        let min_col_w = 168.0 + 12.0 + max_ctrl_w;
        let render_fields = |ui: &mut gui::Ui| {
            for field in &visible_defs {
                field_row(ui, field, values, baseline);
            }
        };
        if nested {
            let mut render_fields = render_fields;
            render_fields(ui);
        } else {
            grid_with_min_col(ui, "fields", min_col_w, visible_defs.len(), render_fields);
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
        abd_core::units::flux_wb_per_vrms_krpm(values["polePairs"].as_f64().unwrap_or(0.))
            .map(|factor| [("Wb", 1.0), ("Vrms/Krpm", factor)]);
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
    let field_scale = field["scale"].as_f64().unwrap_or(1.0);
    let project_epoch = ui
        .data(|d| d.get_temp::<u64>(gui::Id::new("project-unit-epoch")))
        .unwrap_or(0);
    let unit_id = ui.id().with(("unit", project_epoch, key));
    let draft_focused = ui
        .data(|d| d.get_temp::<Draft>(ui.id().with(key)))
        .is_some_and(|draft| draft.focused);
    let mut unit = family.map(|(f, default, base)| {
        ui.data(|d| d.get_temp::<(String, bool)>(unit_id))
            .filter(|(saved_unit, _)| f.iter().any(|(name, _)| *name == saved_unit))
            .and_then(|(saved_unit, manual)| {
                if manual || draft_focused {
                    Some(saved_unit)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                auto_default_unit(f, default, base, key, &value, field_scale).into()
            })
    });
    let scale = field_scale
        * match (family, unit.as_deref()) {
            (Some((f, _, base)), Some(unit)) => family_factor(f, unit) / base,
            _ => 1.0,
        };
    let boolean_changed = field["type"] == "boolean" && !modified::equivalent(&value, saved);
    let max_control_w = field_control_width(field, values);
    w::field_modified(ui, label(&field["label"]), boolean_changed, |ui| {
        ui.horizontal(|ui| {
            let style = crate::toolkit::Style::column()
                .w_fill()
                .min_w(40)
                .max_w(max_control_w)
                .rounded(7);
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
                            let popup_w = items(&field["options"])
                                .iter()
                                .map(|o| {
                                    let text = label(&o["label"]);
                                    let extra = if crate::toolkit::split_code_and_note(text).is_some() {
                                        28.0
                                    } else {
                                        0.0
                                    };
                                    w::unit_text_px(text) + 64.0 + extra
                                })
                                .fold(w::FORM_INPUT_WIDTH, f32::max);
                            let summary = if selected.is_empty() {
                                "—".to_owned()
                            } else {
                                format!("已选 {} 项", selected.len())
                            };
                            let r = w::combo(key)
                                .popup_width(popup_w)
                                .close_behavior(gui::PopupCloseBehavior::CloseOnClickOutside)
                                .selected_text(summary)
                                .show_ui(ui, |ui| {
                                    for option in items(&field["options"]) {
                                        let opt_label = label(&option["label"]);
                                        if !ui.combo_accepts(opt_label) {
                                            continue;
                                        }
                                        let (item_text, item_desc) =
                                            crate::toolkit::split_code_and_note(opt_label)
                                                .unwrap_or((opt_label, ""));
                                        let mut checked = selected.contains(&option["value"]);
                                        let r = ui
                                            .add_enabled_ui(
                                                checked || option["disabled"] != true,
                                                |ui| {
                                                    gui::Response::new(
                                                        ui.native
                                                            .checkbox(&mut checked, item_text)
                                                            .when(!item_desc.is_empty(), |c| {
                                                                c.description(item_desc)
                                                            })
                                                            .w_fill()
                                                            .px(6)
                                                            .h(28)
                                                            .response(),
                                                        ui.ctx(),
                                                    )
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
                    if let Some(error) = field_error(field, &value).or_else(|| {
                        matches!(string(&field["type"]), "number" | "integer")
                            .then(|| {
                                let id = ui.id().with(("number", key, scale.to_bits()));
                                ui.data(|d| d.get_temp::<Draft>(id))
                                    .filter(|d| !d.text.trim().is_empty() && value.is_null())
                                    .map(|_| {
                                        abd_core::tr!(
                                            "configuration.invalid_value",
                                            field = label(&field["label"])
                                        )
                                        .to_string()
                                    })
                            })
                            .flatten()
                    }) {
                        ui.native.mark_invalid(&response.native);
                        let danger = ui.native.theme().danger;
                        if let Some(label) = w::field_label(ui) {
                            ui.native.highlight(&label, danger);
                        }
                        record_live_error(ui, error.clone());
                        ui.tooltip(&response, error);
                    }
                });
            });
            if family.is_some() || !label(&field["unit"]).is_empty() {
                let raw_unit = label(&field["unit"]);
                let display_static_unit = abd_core::units::display_label(if matches!(raw_unit, "N·m/A" | "N.m/A") {
                    "Nm/A"
                } else {
                    raw_unit
                });
                let unit_width = family.map_or_else(
                    || (w::unit_text_px(display_static_unit) + 12.0).clamp(52.0, 132.0),
                    |(units, _, _)| w::unit_combo_width(units),
                );
                ui.container(
                    crate::toolkit::Style::column()
                        .w(unit_width)
                        .h(crate::theme::CONTROL_HEIGHT)
                        .justify_center(),
                    false,
                    |ui| {
                        if let (Some((family, _, _)), Some(unit)) = (family, unit.as_mut()) {
                            let prev_unit = unit.clone();
                            let response = w::combo(unit_id)
                                .width(unit_width)
                                .selected_text(unit.as_str())
                                .show_ui(ui, |ui| {
                                    for (name, _) in family {
                                        ui.selectable_value(unit, (*name).into(), *name);
                                    }
                                })
                                .response;
                            if key == "fluxWb" {
                                response
                                    .on_hover_text("线间反电动势有效值 / 机械转速; 按电机极对数换算");
                            }
                            if *unit != prev_unit {
                                ui.data_mut(|d| d.insert_temp(unit_id, (unit.clone(), true)));
                            } else if ui.data(|d| d.get_temp::<(String, bool)>(unit_id)).is_none() {
                                ui.data_mut(|d| d.insert_temp(unit_id, (unit.clone(), false)));
                            }
                        } else {
                            ui.container(crate::toolkit::Style::row().w_fill().px(2), false, |ui| {
                                ui.native.text(display_static_unit).text_size(12).muted();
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
fn field_error(field: &Value, value: &Value) -> Option<String> {
    let kind = string(&field["type"]);
    if matches!(kind, "readonly" | "boolean" | "range") {
        return None;
    }
    let error = abd_core::configuration_validation::check_field_error(
        field,
        value,
        field["required"] == true,
    );
    if error.is_some() {
        return error;
    }
    (kind == "select"
        && items(&field["options"])
            .iter()
            .any(|o| o["value"] == *value && o["disabled"] == true))
    .then(|| abd_core::tr!("configuration.invalid_value", field = label(&field["label"])).to_string())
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
    let focused = response.has_focus();
    if focused {
        ui.data_mut(|d| d.insert_temp(gui::Id::new(("active-numeric-field", key)), true));
    }
    ui.data_mut(|d| {
        d.insert_temp(
            id,
            Draft {
                source: value.clone(),
                text: draft,
                focused,
            },
        )
    });
    response
}

pub(in crate::views) fn take_numeric_field_focused(ui: &mut gui::Ui, key: &str) -> bool {
    let flag_id = gui::Id::new(("active-numeric-field", key));
    let active = ui.data(|d| d.get_temp::<bool>(flag_id)).unwrap_or(false);
    ui.data_mut(|d| d.insert_temp(flag_id, false));
    active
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
    let filtered: Vec<_> = items(options).iter().filter(visible).collect();
    let choices: Vec<_> = filtered
        .iter()
        .map(|o| (o["value"].clone(), label(&o["label"]).to_owned()))
        .collect();
    let disabled: Vec<bool> = filtered.iter().map(|o| o["disabled"] == true).collect();
    let fallback = filtered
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
    let response = ui.native.key(&id, |native| {
        native
            .combobox(value, &choices)
            .disabled_choices(&disabled)
            .placeholder(&fallback)
            .w_fill()
            .response()
    });
    gui::Response::new(response, ui.ctx())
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
