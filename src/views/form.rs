use crate::theme::{CONTROL_HEIGHT, FORM_MAX_WIDTH, SPACE_MD, SPACE_SM, SPACE_XL, heading_font};
use crate::widgets as w;
use eframe::egui::{self, RichText};
use rtcore::configuration::{self as c, Configuration, items, label, string};
use serde_json::{Value, json};

pub(super) fn section(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
) {
    let anchor = w::outline_entry(ui, &id, title);
    let frame = egui::Frame::new().show(ui, |ui| {
        ui.set_width(ui.available_width());
        crate::widgets::Disclosure::new(RichText::new(title).font(heading_font(14.0)).strong())
            .id_salt(id)
            .default_open(true)
            .open(w::outline_targeted(ui, anchor).then_some(true))
            .show(ui, |ui| {
                ui.add_space(SPACE_SM);
                body(ui);
            });
    });
    w::scroll_if_targeted(ui, anchor, frame.response.rect);
    ui.add_space(SPACE_XL - ui.spacing().item_spacing.y);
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

type UnitFamily = &'static [(&'static str, f64)];

const UNIT_FAMILIES: &[UnitFamily] = &[
    &[("Hz", 1.0), ("kHz", 1e3), ("MHz", 1e6)],
    &[("ns", 1e-9), ("μs", 1e-6), ("ms", 1e-3), ("s", 1.0)],
    &[("mV", 1e-3), ("V", 1.0)],
    &[("mA", 1e-3), ("A", 1.0)],
    &[("mN·m", 1e-3), ("N·m", 1.0)],
    &[("mN·m/A", 1e-3), ("N·m/A", 1.0)],
    &[("mΩ", 1e-3), ("Ω", 1.0), ("kΩ", 1e3)],
    &[("mH", 1e-3), ("H", 1.0)],
    &[("bit/s", 1.0), ("kbit/s", 1e3), ("Mbit/s", 1e6)],
    &[
        ("arcsec", 1.0 / 3600.0),
        ("arcmin", 1.0 / 60.0),
        ("deg", 1.0),
        ("rad", 57.29577951308232),
    ],
    &[("mWb", 1e-3), ("Wb", 1.0)],
    &[("RPM", 1.0), ("rad/s", 9.54929658551372)],
];

const UNIT_ALIASES: &[(&str, &str)] = &[("us", "μs"), ("N.m", "N·m"), ("Ohm", "Ω"), ("rpm", "RPM")];

fn unit_family(unit: &str) -> Option<(UnitFamily, &'static str, f64)> {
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

fn family_factor(family: UnitFamily, unit: &str) -> f64 {
    family
        .iter()
        .find(|(name, _)| *name == unit)
        .map(|(_, factor)| *factor)
        .unwrap_or(1.0)
}

fn is_clock_field(key: &str) -> bool {
    key == "oscillatorHz" || key == "clockHz" || key.ends_with("ClockHz")
}

#[derive(Clone, Copy)]
struct FormColumns {
    form_width: f32,
    control_x: f32,
    control_width: f32,
    unit_width: f32,
}

const DEFAULT_LABEL_FRACTION: f32 = 0.24;

fn label_fraction(ui: &egui::Ui, layout_id: egui::Id) -> f32 {
    ui.data(|data| {
        data.get_temp::<f32>(layout_id.with("form-split"))
            .unwrap_or(DEFAULT_LABEL_FRACTION)
    })
}

pub(super) fn begin_form(ui: &egui::Ui) {
    let width = ui.available_width().min(FORM_MAX_WIDTH);
    let layout_id = ui.layer_id().id.with("form-columns");
    let unit_width = (width * 0.2).clamp(88.0, 104.0);
    let label_max = (width - unit_width - 100.0 - 2.0 * SPACE_MD).clamp(60.0, 240.0);
    let label_width =
        (width * label_fraction(ui, layout_id)).clamp(140.0_f32.min(label_max), label_max);
    let columns = FormColumns {
        form_width: width,
        control_x: ui.available_rect_before_wrap().left() + label_width + SPACE_MD,
        control_width: (width - label_width - unit_width - 2.0 * SPACE_MD).clamp(40.0, 320.0),
        unit_width,
    };
    ui.data_mut(|data| data.insert_temp(layout_id, columns));
}

pub(super) fn fields(ui: &mut egui::Ui, id: &str, definitions: &Value, values: &mut Value) {
    ui.push_id(id, |ui| {
        egui::Grid::new(id)
            .num_columns(3)
            .spacing([SPACE_MD, SPACE_SM])
            .min_row_height(CONTROL_HEIGHT)
            .show(ui, |ui| {
                for field in items(definitions) {
                    if c::field_visible(field, values) {
                        field_row(ui, field, values);
                    }
                }
            });
    });
}

fn field_row(ui: &mut egui::Ui, field: &Value, values: &mut Value) -> egui::Rect {
    let layout_id = ui.layer_id().id.with("form-columns");
    if ui
        .data(|data| data.get_temp::<FormColumns>(layout_id))
        .is_none()
    {
        begin_form(ui);
    }
    let columns = ui
        .data(|data| data.get_temp::<FormColumns>(layout_id))
        .unwrap();
    let label_width =
        (columns.control_x - ui.available_rect_before_wrap().left() - SPACE_MD).max(36.0);
    let key = string(&field["key"]);
    let mut value = values
        .get(key)
        .cloned()
        .unwrap_or_else(|| field["defaultValue"].clone());
    let before = value.clone();
    let divider_rect = egui::Rect::from_min_size(
        egui::pos2(columns.control_x - 8.0, ui.cursor().top()),
        egui::vec2(6.0, CONTROL_HEIGHT),
    );
    let divider = ui.interact(
        divider_rect,
        ui.id().with(("form-divider", key)),
        egui::Sense::drag(),
    );
    let divider_hovered = divider.hovered();
    let divider_dragged = divider.dragged();
    if divider_hovered {
        ui.output_mut(|output| output.cursor_icon = egui::CursorIcon::ResizeEast);
    }
    if divider_dragged {
        let drag_dx = divider.drag_delta().x;
        let fraction = label_fraction(ui, layout_id);
        ui.data_mut(|data| {
            data.insert_temp(
                layout_id.with("form-split"),
                (fraction + drag_dx / columns.form_width).clamp(0.15, 0.65),
            );
        });
    }
    if divider_hovered || divider_dragged {
        ui.painter().line_segment(
            [
                egui::pos2(divider_rect.center().x, divider_rect.top()),
                egui::pos2(divider_rect.center().x, divider_rect.bottom()),
            ],
            egui::Stroke::new(1.0_f32, crate::theme::border(ui.ctx())),
        );
    }
    let numeric_unit = if matches!(string(&field["type"]), "number" | "integer" | "range") {
        unit_family(label(&field["unit"]))
    } else {
        None
    };
    let unit_id = egui::Id::new(("form-unit", ui.id(), key));
    let mut chosen_unit = numeric_unit.map(|(_, default, _)| {
        let default = if default == "Hz" && is_clock_field(key) {
            "MHz"
        } else {
            default
        };
        ui.data(|data| data.get_temp::<&'static str>(unit_id))
            .unwrap_or(default)
    });
    let display_scale = field["scale"].as_f64().unwrap_or(1.0)
        * match (numeric_unit, chosen_unit) {
            (Some((family, _, catalog_factor)), Some(chosen)) => {
                family_factor(family, chosen) / catalog_factor
            }
            _ => 1.0,
        };
    ui.allocate_ui_with_layout(
        egui::vec2(label_width, CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(label_width, CONTROL_HEIGHT));
            ui.add(
                egui::Label::new(
                    RichText::new(label(&field["label"])).color(crate::theme::muted(ui.ctx())),
                )
                .wrap(),
            );
        },
    );
    let response = ui
        .allocate_ui_with_layout(
            egui::vec2(columns.control_width, CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.push_id(key, |ui| match string(&field["type"]) {
                    "boolean" => {
                        let mut checked = value.as_bool().unwrap_or(false);
                        let response = ui.checkbox(&mut checked, "");
                        if response.changed() {
                            value = json!(checked);
                        }
                        response
                    }
                    "select" => choice(ui, key, &mut value, &field["options"]),
                    "readonly" => {
                        let text = string(&value);
                        let text = if text.is_empty() { "—" } else { text };
                        ui.add(egui::Label::new(text).truncate())
                    }
                    "multiselect" => {
                        let mut selected = items(&value).to_vec();
                        let response = w::combo(key)
                            .width(ui.available_width())
                            .truncate()
                            .selected_text(rtcore::tr!(
                                "configuration.selected_count",
                                count = selected.len()
                            ))
                            .show_ui(ui, |ui| {
                                for option in items(&field["options"]) {
                                    let mut checked = selected.contains(&option["value"]);
                                    if ui
                                        .add_enabled(
                                            checked || option["disabled"] != true,
                                            egui::Checkbox::new(
                                                &mut checked,
                                                label(&option["label"]),
                                            ),
                                        )
                                        .on_disabled_hover_text("当前固件尚未接入此模式")
                                        .changed()
                                    {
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
                        response
                    }
                    "number" | "integer" => numeric(ui, key, &mut value, field, display_scale),
                    "range" => range_input(ui, key, &mut value, display_scale),
                    _ => {
                        let mut text = string(&value).to_owned();
                        let hint = string(&field["placeholder"]);
                        let hint = if hint.is_empty() { "—" } else { hint };
                        let response = ui.add_sized(
                            [ui.available_width(), CONTROL_HEIGHT],
                            egui::TextEdit::singleline(&mut text)
                                .margin(egui::vec2(10.0, 7.0))
                                .vertical_align(egui::Align::Center)
                                .hint_text(hint),
                        );
                        if response.changed() {
                            value = json!(text);
                        }
                        response
                    }
                })
                .inner
            },
        )
        .inner;
    let rect = response.rect;
    if !string(&field["description"]).is_empty() {
        response.on_hover_text(label(&field["description"]));
    }
    ui.allocate_ui_with_layout(
        egui::vec2(columns.unit_width, CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(columns.unit_width, CONTROL_HEIGHT));
            match (numeric_unit, &mut chosen_unit) {
                (Some((family, _, _)), Some(chosen)) => {
                    let before = *chosen;
                    ui.spacing_mut().button_padding.x = 8.0;
                    ui.spacing_mut().icon_spacing = 4.0;
                    w::combo(unit_id)
                        .width(columns.unit_width)
                        .truncate()
                        .selected_text(*chosen)
                        .show_ui(ui, |ui| {
                            for (unit_label, _) in family {
                                ui.selectable_value(chosen, *unit_label, *unit_label);
                            }
                        });
                    if *chosen != before {
                        ui.data_mut(|data| data.insert_temp(unit_id, *chosen));
                    }
                }
                _ => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(label(&field["unit"]))
                                .size(crate::theme::SMALL_SIZE)
                                .color(crate::theme::muted(ui.ctx())),
                        )
                        .wrap(),
                    );
                }
            }
        },
    );
    ui.end_row();
    if value != before {
        values[key] = value;
    }
    rect
}

fn range_input(ui: &mut egui::Ui, key: &str, value: &mut Value, scale: f64) -> egui::Response {
    let id = ui.id().with(("range", key));
    let stored = value.as_str().unwrap_or_default();
    let (stored_min, stored_max) = stored.split_once('-').unwrap_or((stored, ""));
    let display = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .map(|n| {
                let n = n / scale;
                if n.fract() == 0.0 {
                    format!("{n:.0}")
                } else {
                    n.to_string()
                }
            })
            .unwrap_or_default()
    };
    let min_focus = ui.memory(|m| m.has_focus(id.with("min")));
    let max_focus = ui.memory(|m| m.has_focus(id.with("max")));
    let mut min_draft = if min_focus {
        ui.data(|d| d.get_temp::<String>(id.with("min")))
            .unwrap_or_else(|| display(stored_min))
    } else {
        display(stored_min)
    };
    let mut max_draft = if max_focus {
        ui.data(|d| d.get_temp::<String>(id.with("max")))
            .unwrap_or_else(|| display(stored_max))
    } else {
        display(stored_max)
    };
    let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - 10.0) / 2.0;
    let (min_response, max_response) = ui
        .horizontal(|ui| {
            let min_response = ui.add_sized(
                [width, CONTROL_HEIGHT],
                egui::TextEdit::singleline(&mut min_draft)
                    .id(id.with("min"))
                    .font(egui::TextStyle::Monospace)
                    .horizontal_align(egui::Align::RIGHT)
                    .vertical_align(egui::Align::Center)
                    .margin(egui::vec2(8.0, 7.0))
                    .hint_text("—"),
            );
            ui.label("-");
            let max_response = ui.add_sized(
                [width, CONTROL_HEIGHT],
                egui::TextEdit::singleline(&mut max_draft)
                    .id(id.with("max"))
                    .font(egui::TextStyle::Monospace)
                    .horizontal_align(egui::Align::RIGHT)
                    .vertical_align(egui::Align::Center)
                    .margin(egui::vec2(8.0, 7.0))
                    .hint_text("—"),
            );
            (min_response, max_response)
        })
        .inner;
    if min_response.changed() || max_response.changed() {
        let number = |text: &str| text.trim().parse::<f64>().ok().map(|n| n * scale);
        *value = match (number(&min_draft), number(&max_draft)) {
            (Some(min), Some(max)) => json!(format!("{min}-{max}")),
            (Some(min), None) => json!(format!("{min}-")),
            (None, Some(max)) => json!(format!("-{max}")),
            (None, None) => Value::Null,
        };
    }
    if min_response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id.with("min"), min_draft));
    }
    if max_response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id.with("max"), max_draft));
    }
    min_response | max_response
}

pub(super) fn choice(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    value: &mut Value,
    options: &Value,
) -> egui::Response {
    let selected = items(options)
        .iter()
        .find(|o| o["value"] == *value)
        .map(|o| label(&o["label"]).to_owned())
        .unwrap_or_else(|| {
            if value.is_null() || value == "" || value == "unselected" {
                "—".to_owned()
            } else {
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
            }
        });
    let collapsed = selected
        .split_once(" · ")
        .filter(|(short, _)| short.is_ascii() && short.chars().any(|c| c.is_ascii_alphabetic()))
        .map_or(selected.clone(), |(short, _)| short.to_owned());
    w::combo(id)
        .width(ui.available_width())
        .truncate()
        .selected_text(collapsed)
        .show_ui(ui, |ui| {
            for option in items(options) {
                if option["value"].is_null()
                    || option["value"]
                        .as_str()
                        .is_some_and(|text| text == "unselected" || text.is_empty())
                {
                    continue;
                }
                ui.add_enabled_ui(option["disabled"] != true, |ui| {
                    ui.selectable_value(value, option["value"].clone(), label(&option["label"]))
                })
                .inner
                .on_hover_text(label(&option["label"]));
            }
        })
        .response
}

fn numeric(
    ui: &mut egui::Ui,
    key: &str,
    value: &mut Value,
    field: &Value,
    scale: f64,
) -> egui::Response {
    let display = value
        .as_f64()
        .map(|value| {
            let n = value / scale;
            if n.fract() == 0.0 {
                format!("{n:.0}")
            } else {
                n.to_string()
            }
        })
        .unwrap_or_default();
    let id = ui.id().with(("number", key));
    let editing = ui.memory(|m| m.has_focus(id));
    let mut draft = if editing {
        ui.data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| display.clone())
    } else {
        display
    };
    let response = ui.add_sized(
        [ui.available_width(), CONTROL_HEIGHT],
        egui::TextEdit::singleline(&mut draft)
            .id(id)
            .font(egui::TextStyle::Monospace)
            .horizontal_align(egui::Align::RIGHT)
            .vertical_align(egui::Align::Center)
            .margin(egui::vec2(10.0, 7.0))
            .hint_text("—"),
    );
    if response.changed() {
        let parsed = if let Some(hex) = draft.trim().strip_prefix("0x") {
            u64::from_str_radix(hex, 16).ok().map(|n| n as f64)
        } else {
            draft.trim().parse::<f64>().ok()
        };
        *value = parsed
            .filter(|n| n.is_finite() && (field["type"] != "integer" || n.fract() == 0.0))
            .map(|n| json!(n * scale))
            .unwrap_or(Value::Null);
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, draft));
    }
    response
}

pub(super) fn module_fields(
    ui: &mut egui::Ui,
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
    );
}

pub(super) fn unique_id(items: &[Value], prefix: &str) -> String {
    (1..)
        .map(|index| format!("{prefix}-{index}"))
        .find(|id| !items.iter().any(|v| v["id"] == *id))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_form_divider_does_not_panic() {
        let ctx = egui::Context::default();
        let mut values = json!({"number":10.25});
        let definitions = [number_field("number", "Number", "Hz")];
        for frame in 0..12 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(350.0, 600.0),
                )),
                ..Default::default()
            };
            if frame == 1 {
                raw.events.push(egui::Event::PointerButton {
                    pos: egui::pos2(143.0, 10.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                });
            }
            if (2..8).contains(&frame) {
                raw.events.push(egui::Event::PointerMoved(egui::pos2(
                    143.0 + (frame as f32 - 1.0) * CONTROL_HEIGHT,
                    10.0,
                )));
            }
            if frame == 8 {
                raw.events.push(egui::Event::PointerButton {
                    pos: egui::pos2(275.0, 10.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                });
            }
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    begin_form(ui);
                    egui::Grid::new("grid")
                        .num_columns(3)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for field in &definitions {
                                field_row(ui, field, &mut values);
                            }
                        });
                });
            });
        }
    }

    #[test]
    fn unit_families_resolve_aliases_and_metric_factors() {
        let (family, default, factor) = unit_family("us").expect("time family");
        assert_eq!(default, "μs");
        assert!((family_factor(family, "ms") / factor - 1e3).abs() < 1e-9);
        let (family, default, _) = unit_family("N.m").expect("torque family");
        assert_eq!(default, "N·m");
        assert!((family_factor(family, "mN·m") - 1e-3).abs() < 1e-12);
        assert!(unit_family("Ohm").is_some());
        let (family, default, factor) = unit_family("rpm").expect("speed family");
        assert_eq!(default, "RPM");
        assert!((family_factor(family, "rad/s") / factor - 9.54929658551372).abs() < 1e-9);
        let (_, default, _) = unit_family("deg").expect("angle family");
        assert_eq!(default, "deg");
        let (_, default, _) = unit_family("Wb").expect("flux family");
        assert_eq!(default, "Wb");
    }

    #[test]
    fn text_numeric_and_select_controls_share_column_edges() {
        let ctx = egui::Context::default();
        let mut values = json!({"number":10.25,"text":"Value","choice":"value"});
        let definitions = [
            number_field("number", "Number", "Hz"),
            text_field("text", "Long label that wraps over several lines"),
            select_field(
                "choice",
                "Choice",
                json!([{"value":"value","label":"A long selected value that must stay inside its column"}]),
            ),
        ];
        for _ in 0..3 {
            let mut rects = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(350.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    rects.clear();
                    egui::CentralPanel::default().show(ctx, |ui| {
                        begin_form(ui);
                        egui::Grid::new("first")
                            .num_columns(3)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                rects.push(field_row(ui, &definitions[0], &mut values));
                                rects.push(field_row(ui, &definitions[1], &mut values));
                            });
                        ui.indent("nested", |ui| {
                            egui::Grid::new("second")
                                .num_columns(3)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    rects.push(field_row(ui, &definitions[2], &mut values));
                                })
                        });
                        section(ui, "collapsed-section", "Section", |ui| {
                            for (index, field) in definitions.iter().rev().enumerate() {
                                ui.push_id(index, |ui| {
                                    egui::Grid::new("section-fields")
                                        .num_columns(3)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            rects.push(field_row(ui, field, &mut values));
                                        });
                                });
                            }
                        });
                    });
                },
            );
            for rect in &rects[1..] {
                assert!((rect.left() - rects[0].left()).abs() < 1.0, "{rects:?}");
                assert!((rect.right() - rects[0].right()).abs() < 1.0, "{rects:?}");
            }
        }
    }
}
