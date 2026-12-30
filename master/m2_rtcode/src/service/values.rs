use super::*;

pub(super) fn set_json_pointer(root: &mut Value, pointer: &str, new_val: Value) {
    let trimmed = pointer.trim_start_matches('/');
    if trimmed.is_empty() {
        return;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    let mut cur = root;
    for (idx, seg) in parts.iter().enumerate() {
        let is_last = idx + 1 == parts.len();
        if cur.is_array() {
            let Ok(i) = seg.parse::<usize>() else {
                return;
            };
            let arr = cur.as_array_mut().unwrap();
            if i >= arr.len() {
                return;
            }
            if is_last {
                arr[i] = coerce_like(&arr[i], new_val);
                return;
            }
            cur = &mut arr[i];
        } else {
            if !cur.is_object() {
                *cur = json!({});
            }
            let obj = cur.as_object_mut().unwrap();
            if is_last {
                let next = match obj.get(*seg) {
                    Some(existing) => coerce_like(existing, new_val),
                    None => coerce_like(&Value::Null, new_val),
                };
                obj.insert((*seg).to_owned(), next);
                return;
            }
            cur = obj.entry((*seg).to_owned()).or_insert_with(|| json!({}));
        }
    }
}

pub(super) fn coerce_like(existing: &Value, incoming: Value) -> Value {
    if existing.is_number()
        && let Some(s) = incoming.as_str()
    {
        let cleaned = rt_shared::strip_number_separators(s);
        if (existing.is_i64() || existing.is_u64())
            && let Ok(i) = cleaned.parse::<i64>()
        {
            return json!(i);
        }
        if let Ok(f) = cleaned.parse::<f64>() {
            if f.is_finite() && f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_991.0 {
                return json!(f as i64);
            }
            return json!(f);
        }
    }
    if incoming.is_f64()
        && let Some(f) = incoming.as_f64()
        && f.is_finite()
        && f.fract() == 0.0
        && f.abs() <= 9_007_199_254_740_991.0
    {
        return json!(f as i64);
    }
    incoming
}
