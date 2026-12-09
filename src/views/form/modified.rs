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


