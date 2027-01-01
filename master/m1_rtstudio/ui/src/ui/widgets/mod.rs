mod buttons;
mod cards;
mod chips;
mod contents;
mod inputs;
mod instrument;
mod synced_slider;
mod toggle;
pub use instrument::instrument_panel;
pub use synced_slider::make_synced_slider;
pub use toggle::toggle_reactive;
mod proportion;
mod search;
mod select;
mod slider;
mod tabs;

pub use buttons::*;
pub use cards::*;
pub use chips::*;
pub use contents::*;
pub use inputs::*;
pub use proportion::*;
pub use search::*;
pub use select::*;
pub use slider::*;
pub use tabs::*;

use crate::ui::{
    canvas_plot::paint_value_slider_canvas,
    format::{
        eval_math_expr, explain_raw_number_error, explain_unit_input_error, format_in_unit,
        format_range_bounds, normalize_unit_label, parse_unit_expr,
    },
    theme::{dark, icon_svg, pal},
};
use nsh_base::{
    CommandEntry, CommandGroup, CommandItem, PopoverEvent, SelectEntry, SelectEvent, SelectGroup,
    SelectItem, button, command, popover, select, tab, tabs,
};
use nsh_core::{
    element::{
        ClaimRequest, ElementRef, ResponderEvent, RevealOptions, TouchClaim, canvas, element_ref,
        input, next_frame, overlay, scroll,
    },
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub fn values_loose_eq(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::String(sa), Value::Number(nb)) => sa == &nb.to_string(),
        (Value::Number(na), Value::String(sb)) => &na.to_string() == sb,
        (Value::Number(na), Value::Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(fa), Some(fb)) => (fa - fb).abs() < 1e-9,
            _ => false,
        },
        _ => false,
    }
}
