use super::*;
use std::{cell::Cell, collections::BTreeMap};

pub(super) struct ParameterRow {
    pub(super) index: Option<String>,
    pub(super) name: String,
    pub(super) field: AnyElement,
    pub(super) range: String,
    pub(super) disabled: bool,
    pub(super) span_range: bool,
}

#[derive(Clone, Copy)]
pub(super) enum ParameterColumns {
    Indexed { compact: bool },
    Stored { compact: bool },
    Plain,
}

#[derive(Clone, Copy, PartialEq)]
struct ParamTableMetrics {
    is_stored: bool,
    is_compact: bool,
    index_width: f32,
    label_width: f32,
    value_col_width: f32,
    range_width: f32,
}

#[derive(Clone)]
pub struct PageParamColumns {
    isolated: bool,
    next_id: Rc<Cell<u64>>,
    version_counter: Rc<Cell<u64>>,
    entries: Rc<RefCell<BTreeMap<u64, ParamTableMetrics>>>,
    version: Signal<u64>,
}

impl PageParamColumns {
    pub fn new() -> Self {
        Self {
            isolated: false,
            next_id: Rc::new(Cell::new(1)),
            version_counter: Rc::new(Cell::new(0)),
            entries: Rc::new(RefCell::new(BTreeMap::new())),
            version: signal(0u64),
        }
    }

    pub fn isolated() -> Self {
        Self {
            isolated: true,
            ..Self::new()
        }
    }

    fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    fn bump(&self) {
        let next = self.version_counter.get().wrapping_add(1);
        self.version_counter.set(next);
        let _ = self.version.try_set(next);
    }

    fn register(&self, id: u64, metrics: ParamTableMetrics) {
        let changed = self.entries.borrow_mut().insert(id, metrics) != Some(metrics);
        if changed {
            self.bump();
        }
    }

    fn unregister(&self, id: u64) {
        let removed = self.entries.borrow_mut().remove(&id).is_some();
        if removed {
            self.bump();
        }
    }

    fn resolve(
        &self,
        own: ParamTableMetrics,
        has_index: bool,
        max_label_width: f32,
        max_range_width: f32,
    ) -> (f32, f32, f32, f32) {
        let _ = self.version.get();
        let map = self.entries.borrow();
        let mut index_w = own.index_width;
        let mut label_w = own.label_width;
        let mut value_w = own.value_col_width;
        let mut range_w = own.range_width;
        for m in map.values() {
            if m.is_stored == own.is_stored && m.is_compact == own.is_compact {
                if has_index && m.index_width > 0.0 {
                    index_w = index_w.max(m.index_width);
                }
                label_w = label_w.max(m.label_width);
                value_w = value_w.max(m.value_col_width);
                range_w = range_w.max(m.range_width);
            }
        }
        (
            if has_index { index_w.min(120.0) } else { 0.0 },
            label_w.min(max_label_width),
            value_w,
            range_w.min(max_range_width),
        )
    }
}

pub(super) fn label_text_width(label: &str) -> f32 {
    label
        .chars()
        .map(|c| {
            if matches!(c, ' ' | '.' | ':' | ',' | ';' | '!' | '|') {
                5.0
            } else if c == '·' {
                9.5
            } else if c.is_ascii() {
                7.5
            } else {
                13.0
            }
        })
        .sum::<f32>()
        .ceil()
        + 16.0
}

fn estimate_label_width(rows: &[ParameterRow], min_width: f32, max_width: f32) -> f32 {
    let widest = rows
        .iter()
        .map(|row| label_text_width(&row.name))
        .fold(0.0_f32, f32::max);
    widest.clamp(min_width, max_width)
}

fn estimate_declared_label_width(items: &[Value], min_width: f32, max_width: f32) -> Option<f32> {
    let widest = items
        .iter()
        .filter_map(|item| item["label"].as_str())
        .filter(|s| !s.is_empty() && !s.contains("{{"))
        .map(label_text_width)
        .fold(0.0_f32, f32::max);
    (widest > min_width).then(|| widest.clamp(min_width, max_width))
}

fn range_text_width(range: &str) -> f32 {
    range
        .chars()
        .map(|c| if c.is_ascii() { 7.4 } else { 12.5 })
        .sum::<f32>()
        .ceil()
        + 12.0
}

fn estimate_range_width(rows: &[ParameterRow], max_width: f32) -> f32 {
    let compact_range = rows
        .iter()
        .all(|row| row.span_range || row.range.is_empty() || row.range == "-" || row.range == "—");
    if compact_range {
        return 44.0;
    }
    let widest = rows
        .iter()
        .filter(|row| !row.span_range)
        .map(|row| range_text_width(&row.range))
        .fold(0.0_f32, f32::max);
    widest.clamp(56.0, max_width)
}

fn estimate_declared_range_width(items: &[Value], max_width: f32) -> Option<f32> {
    let mut widest = 0.0_f32;
    let mut has_non_compact = false;
    for item in items {
        let control_kind = item["control"].as_str().unwrap_or("text");
        if matches!(control_kind, "multiselect" | "array") {
            continue;
        }
        let range = if let Some(r) = item["rangeText"].as_str().filter(|s| !s.is_empty()) {
            r.to_owned()
        } else if matches!(control_kind, "number" | "integer" | "slider_number") {
            format_range_bounds(
                item["min"].as_f64(),
                item["exclusiveMin"].as_bool().unwrap_or(false),
                item["max"].as_f64(),
            )
        } else {
            String::new()
        };
        if !range.is_empty() && range != "-" {
            has_non_compact = true;
            widest = widest.max(range_text_width(&range));
        }
    }
    has_non_compact.then(|| widest.clamp(56.0, max_width))
}

pub(super) fn parameter_table(
    rows: Vec<ParameterRow>,
    columns: ParameterColumns,
    value_heading: &'static str,
) -> AnyElement {
    parameter_table_sized(rows, columns, value_heading, None, None)
}

pub(super) fn parameter_table_sized(
    rows: Vec<ParameterRow>,
    columns: ParameterColumns,
    value_heading: &'static str,
    min_label_width: Option<f32>,
    min_range_width: Option<f32>,
) -> AnyElement {
    parameter_table_sized_with_value(
        rows,
        columns,
        value_heading,
        min_label_width,
        None,
        min_range_width,
    )
}

fn parameter_table_sized_with_value(
    mut rows: Vec<ParameterRow>,
    columns: ParameterColumns,
    value_heading: &'static str,
    min_label_width: Option<f32>,
    min_value_col_width: Option<f32>,
    min_range_width: Option<f32>,
) -> AnyElement {
    if rows.is_empty() {
        return view().into_element();
    }
    if matches!(columns, ParameterColumns::Indexed { .. }) {
        sort_rows_by_sdo_index(&mut rows);
    }
    let (base_index_width, base_label_width, max_label_width, max_range_width) = match columns {
        ParameterColumns::Indexed { compact: true } => (78., 124., 208., 210.),
        ParameterColumns::Indexed { compact: false } => (80., 156., 240., 260.),
        ParameterColumns::Stored { compact: true } => (78., 124., 224., 92.),
        ParameterColumns::Stored { compact: false } => (80., 156., 260., 136.),
        ParameterColumns::Plain => (0., 156., 240., 136.),
    };
    let has_index = base_index_width > 0.;
    let has_range = !matches!(columns, ParameterColumns::Plain)
        || rows.iter().any(|row| {
            !row.span_range && !row.range.is_empty() && row.range != "-" && row.range != "—"
        });
    let own_index_width = if has_index {
        rows.iter()
            .filter_map(|row| row.index.as_deref())
            .flat_map(str::lines)
            .map(|line| (line.chars().count() as f32 * 7.4).ceil() + 12.0)
            .fold(base_index_width, f32::max)
            .min(120.0)
    } else {
        0.
    };
    let own_label_width = estimate_label_width(&rows, base_label_width, max_label_width)
        .max(min_label_width.unwrap_or(0.0))
        .min(max_label_width);
    let own_range_width = if has_range {
        estimate_range_width(&rows, max_range_width)
            .max(min_range_width.unwrap_or(0.0))
            .min(max_range_width)
    } else {
        0.
    };
    let is_stored = matches!(columns, ParameterColumns::Stored { .. });
    let is_compact = matches!(
        columns,
        ParameterColumns::Indexed { compact: true } | ParameterColumns::Stored { compact: true }
    );
    let value_width = 144.0_f32;
    let base_value_col_width = if is_compact { 224.0_f32 } else { 252.0_f32 };
    let own_value_col_width = base_value_col_width.max(min_value_col_width.unwrap_or(0.0));
    let own_metrics = ParamTableMetrics {
        is_stored,
        is_compact,
        index_width: own_index_width,
        label_width: own_label_width,
        value_col_width: own_value_col_width,
        range_width: own_range_width,
    };
    let shared_cols = use_context::<PageParamColumns>().filter(|c| !c.isolated);
    if let Some(ref reg) = shared_cols {
        let slot_id = reg.alloc_id();
        reg.register(slot_id, own_metrics);
        let reg_clean = reg.clone();
        cleanup(move || reg_clean.unregister(slot_id));
    }
    let resolved = computed(move || match shared_cols {
        Some(ref reg) => reg.resolve(own_metrics, has_index, max_label_width, max_range_width),
        None => (
            own_index_width,
            own_label_width,
            own_value_col_width,
            own_range_width,
        ),
    });
    let hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER)
        .when(has_index, |header| {
            header.child(
                text("索引")
                    .w(move || px(resolved.get().0))
                    .flex_shrink_0()
                    .pr_2()
                    .whitespace_nowrap()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
        })
        .child(
            text("名称")
                .w(move || px(resolved.get().1))
                .min_w(move || px(resolved.get().1))
                .when(!is_stored, |t| t.flex_grow(1.0))
                .flex_shrink_0()
                .pr_3()
                .whitespace_nowrap()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(if is_stored {
            text(value_heading)
                .flex_1()
                .min_w(px(value_width))
                .when(has_range, |t| t.pr_3())
                .whitespace_nowrap()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        } else {
            text(value_heading)
                .w(move || px(resolved.get().2))
                .min_w(px(value_width))
                .flex_grow(0.0)
                .flex_shrink(1.0)
                .when(has_range, |t| t.pr_3())
                .whitespace_nowrap()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .when(has_range, |header| {
            header.child(
                text(if is_stored { "单位" } else { "范围" })
                    .w(move || px(resolved.get().3))
                    .flex_shrink_0()
                    .text_right()
                    .whitespace_nowrap()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
        });

    let has_span = rows.iter().any(|row| row.span_range);
    let total = rows.len();
    let row_padding = f32::from(crate::ui::theme::live::current().layout.row_padding);
    let mut body = view().flex().flex_col().w_full();
    for (
        idx,
        ParameterRow {
            index,
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: is_disabled,
            span_range,
        },
    ) in rows.into_iter().enumerate()
    {
        let row = view()
            .flex()
            .flex_row()
            .items_center()
            .px_3p5()
            .py(px(row_padding))
            .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
            .when(idx + 1 < total, |v| {
                v.border_b_1().border_color(pal::BORDER)
            })
            .when(is_disabled, |v| v.opacity(0.48))
            .when(has_index, |row| {
                let mut cell = view()
                    .flex()
                    .flex_col()
                    .w(move || px(resolved.get().0))
                    .flex_shrink_0()
                    .pr_2();
                if let Some(index) = index {
                    for value in index.lines() {
                        cell = cell.child(
                            text(value.to_owned())
                                .app_class("tabular-nums")
                                .whitespace_nowrap()
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY),
                        );
                    }
                }
                row.child(cell)
            })
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(move || px(resolved.get().1))
                    .min_w(move || px(resolved.get().1))
                    .when(!is_stored, |v| v.flex_grow(1.0))
                    .flex_shrink_0()
                    .pr_3()
                    .child(
                        text(lbl)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_disabled {
                                pal::TEXT_FAINT
                            } else {
                                pal::TEXT_PRIMARY
                            }),
                    ),
            );
        let row = if span_range {
            if is_stored {
                row.child(
                    view()
                        .flex_1()
                        .min_w(move || px((value_width + resolved.get().3).max(256.)))
                        .child(ctrl),
                )
            } else {
                row.child(
                    view()
                        .w(move || {
                            let (_, _, vw, rw) = resolved.get();
                            let sw = (value_width + rw).max(256.);
                            px((vw + rw).max(sw))
                        })
                        .min_w(move || px((value_width + resolved.get().3).max(256.)))
                        .flex_grow(0.0)
                        .flex_shrink(1.0)
                        .child(ctrl),
                )
            }
        } else {
            let val_cell = if is_stored {
                view()
                    .flex_1()
                    .min_w(px(value_width))
                    .when(has_range, |v| v.pr_3())
                    .child(view().w_full().min_w(px(0.0)).child(ctrl))
            } else {
                view()
                    .w(move || px(resolved.get().2))
                    .min_w(px(value_width))
                    .flex_grow(0.0)
                    .flex_shrink(1.0)
                    .when(has_range, |v| v.pr_3())
                    .child(view().w_full().min_w(px(0.0)).child(ctrl))
            };
            row.child(val_cell).when(has_range, |r| {
                r.child(
                    text(range_txt)
                        .w(move || px(resolved.get().3))
                        .flex_shrink_0()
                        .text_right()
                        .app_class("tabular-nums")
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY),
                )
            })
        };
        body = body.child(row);
    }

    let table = view()
        .flex()
        .flex_col()
        .w_full()
        .min_w(move || {
            let (iw, lw, _, rw) = resolved.get();
            let eff_rw = if has_range { rw } else { 0.0 };
            px(iw
                + lw
                + if has_span {
                    (value_width + eff_rw).max(256.)
                } else {
                    value_width + eff_rw
                }
                + 28.)
        })
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(body);
    scroll().horizontal().w_full().child(table).into_element()
}

pub(super) fn project_schema_fields<'a>(
    code: &'a Value,
    spec: &'a Value,
) -> impl Iterator<Item = &'a Value> {
    let group = spec["group"].as_str();
    spec["fieldsPath"]
        .as_str()
        .and_then(|path| path.strip_prefix("$code"))
        .and_then(|path| code.pointer(path))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |field| group.is_none_or(|name| field["group"] == name))
}

pub(super) fn render_param_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = Rc::new(block["children"].as_array().cloned().unwrap_or_default());
    let project_only = block["projectOnly"] == true;
    let columns = if block["showIndex"] == false {
        ParameterColumns::Plain
    } else {
        ParameterColumns::Indexed { compact: false }
    };
    let items_meta = Rc::clone(&items);
    let c_meta = ctx.clone();
    let rows_meta = computed(move || {
        with_tracked_data(&c_meta, false, false, |dc| {
            let mut out = Vec::new();
            for (idx, item) in items_meta.iter().enumerate() {
                if item.get("when").is_some_and(|w| !w.is_null()) && !dc.eval_when(&item["when"]) {
                    continue;
                }
                let raw_lbl = item["label"].as_str().unwrap_or("");
                let lbl = dc.interpolate(raw_lbl);
                let is_readonly = item["readonly"].as_bool() == Some(true);
                let is_disabled = item.get("disabledWhen").is_some_and(|dw| !dw.is_null())
                    && dc.eval_when(&item["disabledWhen"]);
                let index = item["valuePath"]
                    .as_str()
                    .filter(|_| !project_only && item["projectOnly"] != true)
                    .and_then(|path| dc.code["sdoFieldIndices"][path].as_str())
                    .map(str::to_owned);
                if item["requiresSdo"] == true && index.is_none() {
                    continue;
                }
                out.push((idx, lbl, is_readonly, is_disabled, index));
            }
            out
        })
    });

    let max_range_width = match columns {
        ParameterColumns::Plain => 136.,
        _ => 260.,
    };
    let declared_label_width = estimate_declared_label_width(&items, 156., 240.);
    let declared_value_width = items
        .iter()
        .any(|item| item.get("trailingAction").is_some_and(Value::is_object))
        .then_some(356.);
    let declared_range_width = estimate_declared_range_width(&items, max_range_width);
    let c = ctx.clone();
    let saved_cols = use_context::<PageParamColumns>();
    dynamic(move || {
        if let Some(ref cols) = saved_cols {
            provide_context(cols.clone());
        }
        let active_rows = rows_meta.get();
        let mut rows = Vec::with_capacity(active_rows.len());
        for (idx, lbl, is_readonly, is_disabled, index) in active_rows {
            let item = &items[idx];
            if item["kind"] == "dynamic_fields" {
                let code = c.code_state.get();
                append_schema_rows_with_mode(
                    &mut rows,
                    &c,
                    project_schema_fields(&code, item),
                    is_readonly,
                    is_disabled,
                );
                continue;
            }
            rows.push(template_parameter_row_with_mode(
                &c,
                item,
                lbl,
                index,
                is_readonly,
                is_disabled,
            ));
        }
        if matches!(columns, ParameterColumns::Indexed { .. }) {
            sort_rows_by_sdo_index(&mut rows);
        }
        parameter_table_sized_with_value(
            rows,
            columns,
            "数值",
            declared_label_width,
            declared_value_width,
            declared_range_width,
        )
    })
    .into_element()
}

pub(super) fn template_parameter_row(
    ctx: &StudioCtx,
    item: &Value,
    lbl: String,
    index: Option<String>,
    is_disabled: bool,
) -> ParameterRow {
    template_parameter_row_with_mode(ctx, item, lbl, index, false, is_disabled)
}

fn template_parameter_row_with_mode(
    ctx: &StudioCtx,
    item: &Value,
    lbl: String,
    index: Option<String>,
    is_readonly: bool,
    is_disabled: bool,
) -> ParameterRow {
    let control_kind = item["control"].as_str().unwrap_or("text");
    let range_txt = if let Some(range) = item["rangeText"].as_str().filter(|s| !s.is_empty()) {
        range.to_owned()
    } else if matches!(control_kind, "number" | "integer" | "slider_number") {
        format_range_bounds(
            item["min"].as_f64(),
            item["exclusiveMin"].as_bool().unwrap_or(false),
            item["max"].as_f64(),
        )
    } else {
        "-".into()
    };
    let mut bare = item.clone();
    bare["label"] = json!("");
    bare["bareControl"] = json!(true);
    bare["maxWidth"] = json!(0.0);
    if is_readonly || is_disabled {
        bare["readonly"] = json!(true);
    }
    let mut editor = ctx.clone();
    editor.indexed_field = index.is_some();
    let ctrl = render_field_block(&editor, &bare);
    let span_range =
        control_kind == "multiselect" && item["rangeText"].as_str().is_none_or(str::is_empty);
    ParameterRow {
        index,
        name: lbl,
        field: ctrl,
        range: range_txt,
        disabled: is_disabled,
        span_range,
    }
}

pub(super) fn sort_rows_by_sdo_index(rows: &mut Vec<ParameterRow>) {
    let mut order: Vec<(usize, u32)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let hex = row.index.as_deref()?.lines().next()?.trim();
            let raw = hex.strip_prefix("0x").or_else(|| hex.strip_prefix("0X"))?;
            Some((i, u32::from_str_radix(raw, 16).ok()?))
        })
        .collect();
    if order.len() < 2 {
        return;
    }
    let slots: Vec<usize> = order.iter().map(|(i, _)| *i).collect();
    order.sort_by_key(|(_, code)| *code);
    if order.iter().zip(&slots).all(|((src, _), &dst)| *src == dst) {
        return;
    }
    let mut source: Vec<Option<ParameterRow>> = rows.drain(..).map(Some).collect();
    let mut dest: Vec<Option<ParameterRow>> = (0..source.len()).map(|_| None).collect();
    for (&dst, (src, _)) in slots.iter().zip(order) {
        dest[dst] = source[src].take();
    }
    for (i, item) in source.into_iter().enumerate() {
        if item.is_some() {
            dest[i] = item;
        }
    }
    rows.extend(dest.into_iter().flatten());
}

pub(super) fn build_schema_param_table<'a>(
    ctx: &StudioCtx,
    fields: impl IntoIterator<Item = &'a Value>,
    readonly: bool,
) -> AnyElement {
    let fields = fields.into_iter();
    let mut rows = Vec::with_capacity(fields.size_hint().0);
    append_schema_rows(&mut rows, ctx, fields, readonly);
    sort_rows_by_sdo_index(&mut rows);
    parameter_table(rows, ParameterColumns::Indexed { compact: false }, "数值")
}

pub(super) fn append_schema_rows<'a>(
    rows: &mut Vec<ParameterRow>,
    ctx: &StudioCtx,
    fields: impl IntoIterator<Item = &'a Value>,
    readonly: bool,
) {
    append_schema_rows_with_mode(rows, ctx, fields, false, readonly);
}

fn append_schema_rows_with_mode<'a>(
    rows: &mut Vec<ParameterRow>,
    ctx: &StudioCtx,
    fields: impl IntoIterator<Item = &'a Value>,
    force_readonly: bool,
    force_disabled: bool,
) {
    for f in fields {
        let lbl = f["label"].as_str().unwrap_or("").to_owned();
        let ty = f["type"].as_str().unwrap_or("number");
        let f_disabled = !force_readonly
            && (f["disabled"].as_bool() == Some(true) || f["readonly"].as_bool() == Some(true));
        let eff_readonly = force_readonly || force_disabled || f_disabled;
        let row_disabled = force_disabled || f_disabled;
        let range_txt = if force_readonly {
            "-".into()
        } else {
            f["rangeText"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if matches!(ty, "number" | "integer") {
                        format_range_bounds(
                            f["min"].as_f64(),
                            f["exclusiveMin"].as_bool().unwrap_or(false),
                            f["max"].as_f64(),
                        )
                    } else {
                        "-".into()
                    }
                })
        };
        let mut editor = ctx.clone();
        editor.indexed_field = f["sdoIndex"].is_string();
        let ctrl = if force_readonly && ty == "select" {
            let val = &f["value"];
            let label = f["options"]
                .as_array()
                .and_then(|opts| opts.iter().find(|o| o["value"] == *val))
                .and_then(|o| o["label"].as_str())
                .or_else(|| val.as_str())
                .unwrap_or("-");
            text_input_box(label, "", true, |_| {}).into_element()
        } else {
            render_schema_descriptor_control(&editor, f, eff_readonly)
        };
        rows.push(ParameterRow {
            index: f["sdoIndex"].as_str().map(str::to_owned),
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: row_disabled,
            span_range: matches!(ty, "multiselect" | "array"),
        });
    }
}

pub(super) fn render_dynamic_fields_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let fields_path = block["fieldsPath"].as_str().unwrap_or("").to_owned();
    let c_struct = ctx.clone();
    let fp_struct = fields_path.clone();
    let skeleton = computed(move || {
        with_tracked_data(&c_struct, false, false, |dc| {
            dc.rows(&fp_struct)
                .iter()
                .map(strip_descriptor_value)
                .collect::<Vec<_>>()
        })
    });
    let c = ctx.clone();
    let saved_cols = use_context::<PageParamColumns>();
    dynamic(move || {
        if let Some(ref cols) = saved_cols {
            provide_context(cols.clone());
        }
        let fields = skeleton.get();
        build_reactive_schema_param_table(&c, &fields, &fields_path, None, false)
    })
    .into_element()
}

pub(super) fn render_dynamic_cards_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let cards_path = block["cardsPath"].as_str().unwrap_or("").to_owned();
    let c_struct = ctx.clone();
    let cp_struct = cards_path.clone();
    let skeleton = computed(move || {
        with_tracked_data(&c_struct, false, false, |dc| {
            dc.rows(&cp_struct)
                .iter()
                .map(|card| {
                    let title = card["title"].as_str().unwrap_or("").to_owned();
                    let fields = card["fields"]
                        .as_array()
                        .map(|arr| arr.iter().map(strip_descriptor_value).collect::<Vec<_>>())
                        .unwrap_or_default();
                    (title, fields)
                })
                .collect::<Vec<_>>()
        })
    });
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();
    let saved_cols = use_context::<PageParamColumns>().unwrap_or_else(PageParamColumns::new);

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        provide_context(saved_cols.clone());
        let cards = skeleton.get();
        if cards.is_empty() {
            return view().into_element();
        }
        let mut stack = Vec::new();
        for (card_idx, (title, fields)) in cards.into_iter().enumerate() {
            if fields.is_empty() {
                continue;
            }
            let count = fields.len();
            let table =
                build_reactive_schema_param_table(&c, &fields, &cards_path, Some(card_idx), false);
            stack.push((count, section_card(title, "", None, table)));
        }
        grouped_configuration_cards(stack)
    })
    .into_element()
}

fn strip_descriptor_value(field: &Value) -> Value {
    let mut out = field.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.remove("value");
    }
    out
}

fn build_reactive_schema_param_table(
    ctx: &StudioCtx,
    fields: &[Value],
    root_path: &str,
    card_idx: Option<usize>,
    readonly: bool,
) -> AnyElement {
    let mut rows = Vec::with_capacity(fields.len());
    for (field_idx, f) in fields.iter().enumerate() {
        let lbl = f["label"].as_str().unwrap_or("").to_owned();
        let ty = f["type"].as_str().unwrap_or("number");
        let f_disabled =
            f["disabled"].as_bool() == Some(true) || f["readonly"].as_bool() == Some(true);
        let eff_readonly = readonly || f_disabled;
        let range_txt = f["rangeText"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if matches!(ty, "number" | "integer") {
                    format_range_bounds(
                        f["min"].as_f64(),
                        f["exclusiveMin"].as_bool().unwrap_or(false),
                        f["max"].as_f64(),
                    )
                } else {
                    "-".into()
                }
            });
        let mut editor = ctx.clone();
        editor.indexed_field = f["sdoIndex"].is_string();
        let c_val = editor.clone();
        let rp = root_path.to_owned();
        let val_memo = computed(move || {
            with_tracked_data(&c_val, false, false, |dc| {
                let rows = dc.rows(&rp);
                match card_idx {
                    Some(ci) => rows
                        .get(ci)
                        .and_then(|card| card["fields"].as_array())
                        .and_then(|arr| arr.get(field_idx))
                        .map(|item| item["value"].clone())
                        .unwrap_or(Value::Null),
                    None => rows
                        .get(field_idx)
                        .map(|item| item["value"].clone())
                        .unwrap_or(Value::Null),
                }
            })
        });
        let ctrl = render_schema_descriptor_control_reactive(&editor, f, eff_readonly, val_memo);
        rows.push(ParameterRow {
            index: f["sdoIndex"].as_str().map(str::to_owned),
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: eff_readonly,
            span_range: matches!(ty, "multiselect" | "array"),
        });
    }
    sort_rows_by_sdo_index(&mut rows);
    parameter_table(rows, ParameterColumns::Indexed { compact: false }, "数值")
}

fn render_schema_descriptor_control_reactive(
    ctx: &StudioCtx,
    f: &Value,
    readonly: bool,
    val_memo: Memo<Value>,
) -> AnyElement {
    let ty = f["type"].as_str().unwrap_or("number");
    let key = f["key"].as_str().unwrap_or("").to_owned();
    let op = f["op"].as_str().unwrap_or("set_pointer").to_owned();
    let ptr = f["pointer"].as_str().unwrap_or("").to_owned();
    let region = f["region"].as_str().unwrap_or("").to_owned();
    let task_id = f["taskId"].as_str().unwrap_or("").to_owned();
    let fault_id = f["faultId"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    let commit = Rc::new(move |new_val: Value| {
        if readonly {
            return;
        }
        if op.starts_with("set_flash_") {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "region": region, "sector": new_val }),
                None,
            );
        } else if op == "set_schedule_task_freq" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "taskId": task_id, "frequencyHz": new_val }),
                None,
            );
        } else if op == "set_angle_delay" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "delayCycles": new_val }),
                None,
            );
        } else if matches!(
            op.as_str(),
            "set_sensorless_param" | "set_sensorless_child_param" | "set_peripheral_pin"
        ) {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "key": key, "value": new_val }),
                None,
            );
        } else if op == "set_fault_detection" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "faultId": fault_id, "key": key, "value": new_val }),
                None,
            );
        } else {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": "set_pointer", "pointer": ptr, "value": new_val }),
                None,
            );
        }
    });

    if ty == "boolean" {
        let cb = Rc::clone(&commit);
        return enable_select_reactive(
            move || val_memo.get().as_bool().unwrap_or(false),
            0.0,
            move || readonly,
            move |b| cb(json!(b)),
        );
    }
    if ty == "select" {
        let opts = f["options"].as_array().cloned().unwrap_or_default();
        let filtered = filter_selectable_options(&opts);
        if binary_choice_eligible(&filtered, 0.0) {
            let cb = Rc::clone(&commit);
            return binary_choice_select_reactive(
                move || val_memo.get(),
                &filtered,
                0.0,
                move || readonly,
                move |v| cb(v),
            );
        }
    }
    let f_owned = f.clone();
    let c_cell = ctx.clone();
    dynamic(move || {
        let mut with_val = f_owned.clone();
        with_val["value"] = val_memo.get();
        render_schema_descriptor_control(&c_cell, &with_val, readonly)
    })
    .into_element()
}

pub(super) fn render_schema_descriptor_control(
    ctx: &StudioCtx,
    f: &Value,
    readonly: bool,
) -> AnyElement {
    let ty = f["type"].as_str().unwrap_or("number");
    let unit = f["unit"].as_str().unwrap_or("");
    let min = f["min"].as_f64();
    let excl = f["exclusiveMin"].as_bool().unwrap_or(false);
    let max = f["max"].as_f64();
    let val = &f["value"];
    let key = f["key"].as_str().unwrap_or("").to_owned();
    let op = f["op"].as_str().unwrap_or("set_pointer").to_owned();
    let ptr = f["pointer"].as_str().unwrap_or("").to_owned();
    let region = f["region"].as_str().unwrap_or("").to_owned();
    let task_id = f["taskId"].as_str().unwrap_or("").to_owned();
    let fault_id = f["faultId"].as_str().unwrap_or("").to_owned();

    let c = ctx.clone();
    let commit = move |new_val: Value| {
        if readonly {
            return;
        }
        if op.starts_with("set_flash_") {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "region": region, "sector": new_val }),
                None,
            );
        } else if op == "set_schedule_task_freq" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "taskId": task_id, "frequencyHz": new_val }),
                None,
            );
        } else if op == "set_angle_delay" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "delayCycles": new_val }),
                None,
            );
        } else if matches!(
            op.as_str(),
            "set_sensorless_param" | "set_sensorless_child_param" | "set_peripheral_pin"
        ) {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "key": key, "value": new_val }),
                None,
            );
        } else if op == "set_fault_detection" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "faultId": fault_id, "key": key, "value": new_val }),
                None,
            );
        } else {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": "set_pointer", "pointer": ptr, "value": new_val }),
                None,
            );
        }
    };

    match ty {
        "boolean" => {
            let cb = commit.clone();
            enable_select(val.as_bool().unwrap_or(false), 0.0, readonly, move |b| {
                cb(json!(b))
            })
        }
        "select" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            let cb = commit.clone();
            choice_or_dropdown_select(val, &opts, "-", 0.0, readonly, cb)
        }
        "multiselect" | "array" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            let cur = val.as_array().cloned().unwrap_or_default();
            let cb = commit.clone();
            multi_chip_selector(&cur, &opts, move |next| cb(Value::Array(next)))
        }
        "string" | "text" => {
            let cb = commit.clone();
            text_input_box(val.as_str().unwrap_or(""), "", readonly, move |s| {
                cb(json!(s))
            })
            .into_element()
        }
        _ => {
            let cb = commit;
            num_input_box(val.as_f64(), unit, min, excl, max, readonly, move |n| {
                cb(json!(n))
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[test]
    fn toolchain_dropdown_opens_even_with_two_short_options() {
        use nsh_core::{EventKind, EventPayload, PressEvent};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct ToolchainProps {}

        #[component]
        fn ToolchainRow(_props: ToolchainProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(json!({}), true);
            ctx.code_state.set(Rc::new(json!({
                "effectiveToolchainId":"gcc",
                "buildEnv":{"toolchainOptions":[
                    {"value":"gcc", "label":"GCC", "note":"13.3.1"},
                    {"value":"ac6", "label":"Arm Compiler", "note":"6.22"}
                ]}
            })));
            let field = doc["workspaces"][0]["pages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "build")
                .unwrap()["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|b| b["children"].as_array().into_iter().flatten())
                .flat_map(|b| b["children"].as_array().into_iter().flatten())
                .find(|f| f["optionsPath"] == "$code/buildEnv/toolchainOptions")
                .unwrap();
            let row = template_parameter_row(&ctx, field, "编译器".into(), None, false);
            assert!(!row.span_range);
            row.field
        }

        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(440.), px(340.)));
        core.mount_root(&Root::new::<ToolchainRow>(ToolchainProps::default));
        let mount = core.commit().unwrap();
        let has_text = |items: &[MountItem], s: &str| {
            items
                .iter()
                .any(|i| matches!(i, MountItem::Text { text, .. } if text.text.as_str() == s))
        };
        assert!(has_text(&mount.items, "13.3.1"));
        assert!(has_text(&mount.items, "重新扫描"));
        assert!(!has_text(&mount.items, "Arm Compiler"));
        let trigger = mount
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.accessibility.role == AccessibilityRole::Combobox =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("toolchain dropdown");
        assert!(core.component_event(
            trigger,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let opened = core.commit().expect("open toolchain dropdown");
        assert!(has_text(&opened.items, "Arm Compiler"));
        assert!(has_text(&opened.items, "6.22"));
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct RangeAlignProps {}

    #[component]
    fn RangeAlignView(_props: RangeAlignProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let opts = [
            json!({"value": "coulomb_viscous", "label": "库仑 + 黏滞"}),
            json!({"value": "stribeck", "label": "Stribeck"}),
            json!({"value": "lugre", "label": "LuGre"}),
        ];
        parameter_table(
            vec![
                ParameterRow {
                    index: Some("0x6200".into()),
                    name: "辨识模型".into(),
                    field: choice_or_dropdown_select(
                        &json!("lugre"),
                        &opts,
                        "-",
                        360.0,
                        false,
                        |_| {},
                    ),
                    range: "-".into(),
                    disabled: false,
                    span_range: true,
                },
                ParameterRow {
                    index: Some("0x6201".into()),
                    name: "速度限幅".into(),
                    field: text("10").text_xs().into_element(),
                    range: "≥ 0.02".into(),
                    disabled: false,
                    span_range: false,
                },
            ],
            ParameterColumns::Indexed { compact: false },
            "数值",
        )
    }

    #[test]
    fn range_column_right_aligns_clear_of_wide_segmented_control() {
        for width in [560.0_f32, 620.0] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(220.0)));
            core.mount_root(&Root::new::<RangeAlignView>(RangeAlignProps::default));
            let mount = core.commit().expect("mount parameter table");
            let mut lugre_right = None;
            let mut range_hdr_bounds = None;
            let mut range_val_bounds = None;
            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                let bounds = core.measure(*id).unwrap();
                let left = bounds.page.x.0;
                let right = left + bounds.frame.size.width.0;
                match text.text.as_str() {
                    "LuGre" => lugre_right = Some(right),
                    "范围" => range_hdr_bounds = Some((left, right, text.align)),
                    "≥ 0.02" => range_val_bounds = Some((left, right, text.align)),
                    _ => {}
                }
            }
            let lugre_right = lugre_right.expect("LuGre text");
            let (hdr_left, hdr_right, hdr_align) = range_hdr_bounds.expect("范围 header");
            let (_, val_right, val_align) = range_val_bounds.expect("≥ 0.02 range");
            assert_eq!(hdr_align, nsh_core::TextAlign::Right);
            assert_eq!(val_align, nsh_core::TextAlign::Right);
            assert!(
                hdr_left > lugre_right + 16.0,
                "width={width}: range header left {hdr_left} too close to LuGre right {lugre_right}"
            );
            assert!(
                (hdr_right - val_right).abs() <= 1.0,
                "width={width}: header right {hdr_right} != value right {val_right}"
            );
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ReadonlyDerivedProps {}

    #[component]
    fn ReadonlyDerivedView(_props: ReadonlyDerivedProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let field = json!({
            "key": "effectiveMaxCurrentA",
            "faultId": "fault-phase-current",
            "label": "峰值相电流",
            "type": "number",
            "unit": "A",
            "value": 33.234,
            "disabled": true,
            "readonly": true,
            "rangeText": "min(电机峰值相电流, 驱动板峰值相电流)"
        });
        let mut rows = Vec::new();
        append_schema_rows(&mut rows, &ctx, [&field], false);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].disabled);
        assert_eq!(rows[0].range, "min(电机峰值相电流, 驱动板峰值相电流)");
        parameter_table(rows, ParameterColumns::Indexed { compact: false }, "数值")
    }

    #[test]
    fn readonly_schema_field_renders_disabled_with_range_text_and_fills_value_column() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(180.0)));
        core.mount_root(&Root::new::<ReadonlyDerivedView>(
            ReadonlyDerivedProps::default,
        ));
        let mount = core.commit().expect("mount readonly derived row");
        let mut texts = Vec::new();
        let mut unit_right = None;
        let mut range_left = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            texts.push(text.text.as_str());
            let bounds = core.measure(*id).unwrap();
            let left = bounds.page.x.0;
            let right = left + bounds.frame.size.width.0;
            if text.text.as_str() == "A" {
                unit_right = Some(right);
            } else if text.text.as_str() == "min(电机峰值相电流, 驱动板峰值相电流)" {
                range_left = Some(left);
            }
        }
        assert!(texts.contains(&"峰值相电流"), "texts={texts:?}");
        assert!(texts.contains(&"33.234"), "texts={texts:?}");
        assert!(
            texts.contains(&"min(电机峰值相电流, 驱动板峰值相电流)"),
            "texts={texts:?}"
        );
        let unit_right = unit_right.expect("unit text");
        let range_left = range_left.expect("range text");
        assert!(
            range_left - unit_right < 48.0,
            "input box did not stretch to match value column: unit_right={unit_right}, range_left={range_left}"
        );
    }

    #[test]
    fn sort_rows_orders_indexed_rows_strictly_by_sdo_index_and_keeps_unindexed_slots() {
        let make = |index: Option<&str>, name: &str| ParameterRow {
            index: index.map(str::to_owned),
            name: name.to_owned(),
            field: view().into_element(),
            range: "-".to_owned(),
            disabled: false,
            span_range: false,
        };
        let mut rows = vec![
            make(Some("0x9304"), "d 轴电流限幅"),
            make(None, "计算项"),
            make(Some("0x9302"), "速度限幅"),
            make(Some("0x9301"), "辨识模型"),
            make(Some("0x9303"), "目标温升率"),
        ];
        sort_rows_by_sdo_index(&mut rows);
        let got: Vec<(Option<&str>, &str)> = rows
            .iter()
            .map(|r| (r.index.as_deref(), r.name.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                (Some("0x9301"), "辨识模型"),
                (None, "计算项"),
                (Some("0x9302"), "速度限幅"),
                (Some("0x9303"), "目标温升率"),
                (Some("0x9304"), "d 轴电流限幅"),
            ]
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct TorqueAlignmentProps {}

    #[component]
    fn TorqueAlignmentView(_props: TorqueAlignmentProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let model_opts = [
            json!({"value": "kw", "label": "坤维"}),
            json!({"value": "ld", "label": "蓝点"}),
            json!({"value": "smh", "label": "三木禾"}),
        ];
        let comp_opts = [
            json!({"value": 0, "label": "关闭"}),
            json!({"value": 1, "label": "残余力矩记忆"}),
            json!({"value": 2, "label": "动态滞回"}),
        ];
        parameter_table(
            vec![
                ParameterRow {
                    index: Some("0x6300".into()),
                    name: "型号".into(),
                    field: choice_or_dropdown_select(
                        &json!("ld"),
                        &model_opts,
                        "-",
                        0.0,
                        false,
                        |_| {},
                    ),
                    range: "-".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0x6301".into()),
                    name: "波特率".into(),
                    field: num_input_box(
                        Some(256_000.0),
                        "bps",
                        Some(9600.0),
                        false,
                        None,
                        false,
                        |_| {},
                    ),
                    range: "≥ 9600".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0x6302".into()),
                    name: "增益系数".into(),
                    field: num_input_box(
                        Some(-1.1939),
                        "",
                        Some(-1000.0),
                        false,
                        Some(1000.0),
                        false,
                        |_| {},
                    ),
                    range: "[-1000, 1000]".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0x6303".into()),
                    name: "上报补偿".into(),
                    field: binary_choice_select_reactive(
                        || json!(0),
                        &comp_opts,
                        0.0,
                        || false,
                        |_| {},
                    ),
                    range: "-".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0x6304".into()),
                    name: "上报零点噪声带".into(),
                    field: num_input_box(
                        Some(0.0),
                        "N·m",
                        Some(0.0),
                        false,
                        Some(0.1),
                        false,
                        |_| {},
                    ),
                    range: "[0, 0.1]".into(),
                    disabled: false,
                    span_range: false,
                },
            ],
            ParameterColumns::Indexed { compact: false },
            "数值",
        )
    }

    #[test]
    fn parameter_table_segmented_and_numeric_controls_align_left_and_right() {
        use nsh_core::ViewKind;

        let drain = |core: &mut Core<ApproxTextEngine>| -> Vec<MountItem> {
            let mut items = Vec::new();
            for _ in 0..4 {
                let mut events = Vec::new();
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                if let Some(batch) = core.commit() {
                    items.extend(batch.items);
                }
            }
            items
        };

        for width in [590.0_f32, 900.0, 520.0] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(360.0)));
            core.mount_root(&Root::new::<TorqueAlignmentView>(
                TorqueAlignmentProps::default,
            ));
            let mount = core.commit().expect("mount torque alignment table");
            let updates = drain(&mut core);
            let all_items: Vec<&MountItem> = mount.items.iter().chain(updates.iter()).collect();
            let mut created_ids = Vec::new();
            for item in &all_items {
                if let MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } = item
                {
                    created_ids.push(*id);
                }
            }

            let mut value_x = None;
            let mut range_left = None;
            for item in &all_items {
                if let MountItem::Text { id, text, .. } = item
                    && let Some(b) = core.measure(*id)
                {
                    match text.text.as_str() {
                        "数值" => value_x = Some(b.page.x.0),
                        "[-1000, 1000]" => range_left = Some(b.page.x.0),
                        _ => {}
                    }
                }
            }
            let value_x = value_x.expect("value header");
            let range_left = range_left.expect("range text");

            let mut row_boxes: Vec<(f32, f32, f32)> = Vec::new();
            for id in created_ids {
                if let Some(b) = core.measure(id)
                    && (b.frame.size.height.0 - 30.0).abs() <= 0.5
                    && (b.page.x.0 - value_x).abs() <= 1.5
                    && b.frame.size.width.0 > 80.0
                {
                    let right = b.page.x.0 + b.frame.size.width.0;
                    if let Some(slot) = row_boxes
                        .iter_mut()
                        .find(|(y, _, _)| (*y - b.page.y.0).abs() < 4.0)
                    {
                        *slot = (b.page.y.0, b.page.x.0, right);
                    } else {
                        row_boxes.push((b.page.y.0, b.page.x.0, right));
                    }
                }
            }
            row_boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(
                row_boxes.len(),
                5,
                "width={width}: expected 5 control rows, got {row_boxes:?}"
            );
            let (first_left, first_right) = (row_boxes[0].1, row_boxes[0].2);
            for (y, left, right) in &row_boxes {
                assert!(
                    (left - first_left).abs() <= 1.0,
                    "width={width} y={y}: left {left} != {first_left} ({row_boxes:?})"
                );
                assert!(
                    (right - first_right).abs() <= 1.0,
                    "width={width} y={y}: right {right} != {first_right} ({row_boxes:?})"
                );
                assert!(
                    *right < range_left - 8.0,
                    "width={width} y={y}: control right {right} intrudes on range_left {range_left}"
                );
            }
            if width >= 590.0 {
                assert!(
                    !updates.iter().any(|item| matches!(
                        item,
                        MountItem::ViewProps { props, .. }
                            if props.accessibility.role == AccessibilityRole::Combobox
                    )),
                    "width={width}: segmented rows should fit without falling back to dropdown"
                );
            }
            if width >= 900.0 {
                let ctrl_w = first_right - first_left;
                assert!(
                    (ctrl_w - 240.0).abs() <= 2.0,
                    "width={width}: value controls should cap around ~240px instead of stretching, got {ctrl_w}"
                );
                assert!(
                    first_left > 420.0,
                    "width={width}: label column should expand to absorb extra space, got first_left={first_left}"
                );
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct FaultWordTableProps {
        compact: bool,
    }

    #[component]
    fn FaultWordTableView(props: FaultWordTableProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        parameter_table(
            vec![
                ParameterRow {
                    index: Some("0xF205".into()),
                    name: "故障字 · 校准 · 力矩传感器".into(),
                    field: text("无").text_xs().into_element(),
                    range: "—".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0xF235".into()),
                    name: "已解除故障 · 校准 · 力矩传感器".into(),
                    field: text("无").text_xs().into_element(),
                    range: "—".into(),
                    disabled: false,
                    span_range: false,
                },
                ParameterRow {
                    index: Some("0xF261".into()),
                    name: "故障码".into(),
                    field: text("0x0000").text_xs().into_element(),
                    range: "—".into(),
                    disabled: false,
                    span_range: false,
                },
            ],
            ParameterColumns::Stored {
                compact: props.compact,
            },
            "保存值",
        )
    }

    #[test]
    fn stored_parameter_table_widens_label_column_so_fault_word_titles_stay_single_line() {
        for (compact, width) in [(false, 840.0_f32), (true, 620.0_f32)] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(260.0)));
            core.mount_root(&Root::new::<FaultWordTableView>(move || {
                FaultWordTableProps { compact }
            }));
            let mount = core.commit().expect("mount fault word table");
            let mut heights = std::collections::HashMap::new();
            let mut rights = std::collections::HashMap::new();
            let mut value_x = None;
            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                let b = core.measure(*id).unwrap();
                match text.text.as_str() {
                    "保存值" => value_x = Some(b.page.x.0),
                    s @ ("故障码"
                    | "故障字 · 校准 · 力矩传感器"
                    | "已解除故障 · 校准 · 力矩传感器") => {
                        heights.insert(s, b.frame.size.height.0);
                        rights.insert(s, b.page.x.0 + b.frame.size.width.0);
                    }
                    _ => {}
                }
            }
            let single_h = heights["故障码"];
            let value_x = value_x.expect("保存值 header");
            for label in [
                "故障字 · 校准 · 力矩传感器",
                "已解除故障 · 校准 · 力矩传感器",
            ] {
                let h = heights[label];
                let right = rights[label];
                assert!(
                    (h - single_h).abs() <= 1.0,
                    "compact={compact}: {label:?} wrapped (height={h}, single_line={single_h})"
                );
                assert!(
                    right < value_x,
                    "compact={compact}: {label:?} right {right} overlaps value_x {value_x}"
                );
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct MultiCardAlignProps {}

    #[component]
    fn MultiCardAlignView(_props: MultiCardAlignProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        provide_context(PageParamColumns::new());
        let board_card = section_card(
            "驱动板选型",
            "",
            None,
            parameter_table(
                vec![ParameterRow {
                    index: None,
                    name: "名称".into(),
                    field: text_input_box("NEO_80E_GaN", "", false, |_| {}).into_element(),
                    range: "-".into(),
                    disabled: false,
                    span_range: false,
                }],
                ParameterColumns::Indexed { compact: false },
                "数值",
            ),
        );
        let clock_card = section_card(
            "时钟",
            "",
            None,
            parameter_table(
                vec![ParameterRow {
                    index: None,
                    name: "Cortex-M7 主频".into(),
                    field: num_input_box(
                        Some(400.0),
                        "MHz",
                        Some(1.0),
                        false,
                        Some(480.0),
                        false,
                        |_| {},
                    ),
                    range: "[1, 480M]".into(),
                    disabled: false,
                    span_range: false,
                }],
                ParameterColumns::Indexed { compact: false },
                "数值",
            ),
        );
        let current_card = section_card(
            "电流采样",
            "",
            None,
            parameter_table(
                vec![ParameterRow {
                    index: Some("0x2101".into()),
                    name: "超高精度零偏自动采集补偿校准使能".into(),
                    field: num_input_box(Some(20.0), "A", Some(0.0), true, None, false, |_| {}),
                    range: "> 0".into(),
                    disabled: false,
                    span_range: false,
                }],
                ParameterColumns::Indexed { compact: false },
                "数值",
            ),
        );
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(board_card)
            .child(clock_card)
            .child(current_card)
    }

    #[test]
    fn multiple_cards_on_same_page_align_value_controls_left_and_right() {
        use nsh_core::ViewKind;

        for width in [820.0_f32, 560.0] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(640.0)));
            core.mount_root(&Root::new::<MultiCardAlignView>(
                MultiCardAlignProps::default,
            ));
            let mount = core.commit().expect("mount multi card alignment view");

            let mut value_headers = Vec::new();
            let mut created_views = Vec::new();
            for item in &mount.items {
                match item {
                    MountItem::Text { id, text, .. } if text.text.as_str() == "数值" => {
                        if let Some(b) = core.measure(*id) {
                            value_headers.push(b.page.x.0);
                        }
                    }
                    MountItem::Create {
                        id,
                        kind: ViewKind::View,
                    } => {
                        created_views.push(*id);
                    }
                    _ => {}
                }
            }
            assert_eq!(value_headers.len(), 3, "width={width}: expected 3 headers");
            let first_hdr_x = value_headers[0];
            for hx in &value_headers {
                assert!(
                    (hx - first_hdr_x).abs() <= 1.0,
                    "width={width}: value header x {hx} != {first_hdr_x} ({value_headers:?})"
                );
            }

            let mut boxes: Vec<(f32, f32, f32)> = Vec::new();
            for id in created_views {
                if let Some(b) = core.measure(id)
                    && (b.frame.size.height.0 - 30.0).abs() <= 0.5
                    && (b.page.x.0 - first_hdr_x).abs() <= 1.5
                    && b.frame.size.width.0 > 80.0
                {
                    let right = b.page.x.0 + b.frame.size.width.0;
                    if let Some(slot) = boxes
                        .iter_mut()
                        .find(|(y, _, _)| (*y - b.page.y.0).abs() < 4.0)
                    {
                        *slot = (b.page.y.0, b.page.x.0, right);
                    } else {
                        boxes.push((b.page.y.0, b.page.x.0, right));
                    }
                }
            }
            boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(
                boxes.len(),
                3,
                "width={width}: expected 3 controls, got {boxes:?}"
            );
            let (left0, right0) = (boxes[0].1, boxes[0].2);
            for (y, left, right) in &boxes {
                assert!(
                    (left - left0).abs() <= 1.0,
                    "width={width} y={y}: left {left} != {left0} ({boxes:?})"
                );
                assert!(
                    (right - right0).abs() <= 1.0,
                    "width={width} y={y}: right {right} != {right0} ({boxes:?})"
                );
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ProbeSerialTableProps {}

    #[component]
    fn ProbeSerialTableView(
        _props: ProbeSerialTableProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let doc = crate::ui::workbench::load_repo_workbench();
        let ctx = StudioCtx::new_headless(json!({}), true);
        ctx.link_full.set(Rc::new(json!({
            "connection": {
                "debuggerProbe": "175070328",
                "probes": [
                    {"value": "609021416", "label": "J-Link PLUS · 609021416", "note": "USB"},
                    {"value": "175070328", "label": "J-Link Pro · 175070328", "note": "USB"}
                ]
            }
        })));
        let flash_table = doc["workspaces"][0]["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "build")
            .unwrap()["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["title"] == "烧录固件")
            .unwrap()["children"][0]
            .clone();
        render_param_table_block(&ctx, &flash_table)
    }

    #[test]
    fn trailing_action_table_widens_value_column_so_jlink_serial_fits_in_trigger() {
        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(820.0), px(340.0)));
        core.mount_root(&Root::new::<ProbeSerialTableView>(
            ProbeSerialTableProps::default,
        ));
        let mount = core.commit().expect("mount flash firmware table");
        let mut probe_combo_w = None;
        for item in &mount.items {
            if let MountItem::ViewProps { id, props } = item
                && props.accessibility.role == AccessibilityRole::Combobox
                && let Some(b) = core.measure(*id)
            {
                probe_combo_w = Some(b.frame.size.width.0);
            }
        }
        let combo_w = probe_combo_w.expect("debugger probe combobox");
        assert!(
            combo_w >= 250.0,
            "expected debugger probe dropdown width >= 250px so full SN fits, got {combo_w}"
        );
    }
}
